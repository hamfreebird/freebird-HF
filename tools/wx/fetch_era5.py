#!/usr/bin/env python3
"""Fetch real ERA5 analyses from Copernicus CDS and build an Aurora batch.

This is the step that makes the world genuinely real: instead of the single
2024-09-29 sample Microsoft ships, we pull the actual analyses for the game's
canonical month (2026-03) and feed them to Aurora.

Credential handling
-------------------
``cdsapi`` reads ``~/.cdsapirc`` by default. This script never accepts a key on
the command line and never reads one from the repo, so the credential cannot
end up in a commit; ``.gitignore`` also blocks a stray copy.

Prerequisite
------------
The CDS account must have accepted the ERA5 dataset licence, otherwise every
request fails with ``403 required licences not accepted``. That is a one-click
action in the browser and cannot be done from here:

    https://cds.climate.copernicus.eu/datasets/reanalysis-era5-pressure-levels?tab=download#manage-licences
    https://cds.climate.copernicus.eu/datasets/reanalysis-era5-single-levels?tab=download#manage-licences

Usage
-----
    python tools/wx/fetch_era5.py --init 2026030100 \\
        --out local_assets/era5/init_2026030100.nc
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import time
from datetime import datetime, timedelta
from pathlib import Path

import numpy as np
import torch
import xarray as xr

from aurora.batch import Batch, Metadata

REPO_ROOT = Path(__file__).resolve().parents[2]

#: Aurora's table. ERA5 names differ from Aurora's short names.
PL_LEVELS = (50, 100, 150, 200, 250, 300, 400, 500, 600, 700, 850, 925, 1000)
PL_VARS = {"z": "geopotential", "t": "temperature", "u": "u_component_of_wind",
           "v": "v_component_of_wind", "q": "specific_humidity"}
SFC_VARS = {"2t": "2m_temperature", "10u": "10m_u_component_of_wind",
            "10v": "10m_v_component_of_wind", "msl": "mean_sea_level_pressure"}


def cds_times(init: datetime) -> list[tuple[str, str, str, str]]:
    """Two consecutive 6-hourly steps ending at ``init`` (Aurora wants a history)."""
    out = []
    for step in (-1, 0):
        t = init + timedelta(hours=6 * step)
        out.append((f"{t.year}", f"{t.month:02d}", f"{t.day:02d}", f"{t.hour:02d}:00"))
    return out


def retrieve(dataset: str, request: dict, target: Path, label: str) -> Path:
    import cdsapi

    print(f"[era5] requesting {label} -> {target.name}")
    t0 = time.time()
    client = cdsapi.Client()
    client.retrieve(dataset, request, str(target))
    print(f"[era5] got {label}: {target.stat().st_size / 1e6:.1f} MB in {time.time() - t0:.0f}s")
    return target


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--init", default="2026030100", help="analysis time YYYYMMDDHH")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--work", type=Path, default=None, help="where the raw CDS files land")
    ap.add_argument("--area", default=None, help="N/W/S/E subset, default global")
    args = ap.parse_args(list(argv) if argv is not None else None)

    init = datetime.strptime(args.init, "%Y%m%d%H")
    times = cds_times(init)
    years = sorted({t[0] for t in times})
    months = sorted({t[1] for t in times})
    days = sorted({t[2] for t in times})
    hours = sorted({t[3] for t in times})

    work = args.work or Path(tempfile.gettempdir()) / "freebird-era5"
    work.mkdir(parents=True, exist_ok=True)
    common = {
        "product_type": ["reanalysis"],
        "year": years, "month": months, "day": days, "time": hours,
        "data_format": "netcdf", "download_format": "unarchived",
    }
    if args.area:
        common["area"] = [float(x) for x in args.area.split("/")]

    pl_file = work / f"era5_pl_{args.init}.nc"
    sfc_file = work / f"era5_sfc_{args.init}.nc"

    retrieve(
        "reanalysis-era5-pressure-levels",
        {**common,
         "variable": sorted(PL_VARS.values()),
         "pressure_level": [str(l) for l in PL_LEVELS]},
        pl_file, "pressure levels",
    )
    retrieve(
        "reanalysis-era5-single-levels",
        {**common, "variable": sorted(SFC_VARS.values())},
        sfc_file, "single levels",
    )

    print("[era5] building Aurora batch")
    pl = xr.open_dataset(pl_file)
    sfc = xr.open_dataset(sfc_file)

    # CDS returns (valid_time, pressure_level, latitude, longitude); normalise
    # the two coordinate names it has used across client versions.
    def norm(ds):
        ren = {}
        if "valid_time" in ds.coords or "valid_time" in ds.dims:
            ren["valid_time"] = "time"
        if "latitude" in ds.dims:
            ren["latitude"] = "lat"
        if "longitude" in ds.dims:
            ren["longitude"] = "lon"
        return ds.rename(ren) if ren else ds

    pl, sfc = norm(pl), norm(sfc)

    lat = pl["lat"].values
    lon = pl["lon"].values
    if lat[0] < lat[-1]:
        lat = lat[::-1]
        pl = pl.isel(lat=slice(None, None, -1))
        sfc = sfc.isel(lat=slice(None, None, -1))
    if lon.min() < 0:  # Aurora wants 0..360
        lon = np.mod(lon, 360.0)
        order = np.argsort(lon)
        lon = lon[order]
        pl = pl.isel(lon=order)
        sfc = sfc.isel(lon=order)

    ds_times = list(pl["time"].values)
    if len(ds_times) != 2:
        raise SystemExit(f"expected 2 times, CDS returned {len(ds_times)}")

    surf_vars = {}
    for short, era5_name in SFC_VARS.items():
        da = sfc[era5_name].transpose("time", "lat", "lon")
        arr = da.values.astype(np.float32)
        surf_vars[short] = torch.from_numpy(arr[None])  # (1, 2, H, W)

    atmos_vars = {}
    for short, era5_name in PL_VARS.items():
        da = pl[era5_name].sel(pressure_level=list(PL_LEVELS)).transpose(
            "time", "pressure_level", "lat", "lon"
        )
        arr = da.values.astype(np.float32)
        if short == "q":
            arr = np.clip(arr, 0.0, None)
        atmos_vars[short] = torch.from_numpy(arr[None])  # (1, 2, 13, H, W)

    # Static fields are not in these two datasets; they come from Aurora's own
    # published static file so the batch is complete.
    static_path = REPO_ROOT / "local_assets" / "models" / "aurora" / "aurora-0.25-static.pickle"
    if not static_path.exists():
        raise SystemExit(f"missing {static_path}; fetch it with tools/wx/fetch_models.py")
    with open(static_path, "rb") as fh:
        st = pickle.load(fh)
    static_vars = {k: torch.as_tensor(np.asarray(st[k], dtype=np.float32))
                   for k in ("z", "lsm", "slt")}
    if tuple(static_vars["z"].shape) != (len(lat), len(lon)):
        raise SystemExit(
            f"static field {tuple(static_vars['z'].shape)} does not match ERA5 grid "
            f"{(len(lat), len(lon))}; the static file is 0.25 deg global, so request the "
            f"full globe (drop --area)"
        )

    batch = Batch(
        surf_vars=surf_vars,
        static_vars=static_vars,
        atmos_vars=atmos_vars,
        metadata=Metadata(
            lat=torch.as_tensor(np.asarray(lat, dtype=np.float32)),
            lon=torch.as_tensor(np.asarray(lon, dtype=np.float32)),
            time=(init,),
            atmos_levels=PL_LEVELS,
        ),
    )

    checks = {
        "2t_K": (float(batch.surf_vars["2t"].min()), float(batch.surf_vars["2t"].max())),
        "msl_Pa": (float(batch.surf_vars["msl"].min()), float(batch.surf_vars["msl"].max())),
        "q850_kgkg": (float(batch.atmos_vars["q"][0, -1, PL_LEVELS.index(850)].min()),
                      float(batch.atmos_vars["q"][0, -1, PL_LEVELS.index(850)].max())),
    }
    for k, (lo, hi) in checks.items():
        print(f"  {k:<10} {lo:12.3f} .. {hi:12.3f}")
    if not (150.0 < checks["2t_K"][0] and checks["2t_K"][1] < 350.0):
        raise SystemExit(f"2t out of physical range: {checks['2t_K']}")
    if not (0.0 <= checks["q850_kgkg"][0] and checks["q850_kgkg"][1] < 0.05):
        raise SystemExit(f"q850 out of physical range (unit bug?): {checks['q850_kgkg']}")

    args.out.parent.mkdir(parents=True, exist_ok=True)
    batch.to_netcdf(args.out)
    print(f"[era5] wrote {args.out} ({args.out.stat().st_size / 1e6:.0f} MB) init={init}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
