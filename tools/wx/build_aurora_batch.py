#!/usr/bin/env python3
"""Build an Aurora ``Batch`` from a real ERA5-derived initial state.

Neither model repository ships an initial state the *other* can use, so the
only way to run both on the same real atmosphere is to translate.  This script
does that one direction that is safe:

    FuXi-2.1 input.nc (normalised, real ERA5, 2 frames, 85 channels, 0.25 deg)
        + de-normalisation by mean.nc / std.nc
        + Aurora static fields (orography / land-sea mask / soil type, 0.25 deg)
        = aurora.Batch (unnormalised, physical units)

Why this is legitimate rather than invented data
------------------------------------------------
Both models resolve the same ERA5 grid (721x1440, 0.25 deg, lat 90..-90, lon
0..359.75) and the same 13 pressure levels (50..1000 hPa), so no interpolation
or regridding is involved: every number is the same physical field FuXi was
given, just in Aurora's container and units.

Unit traps handled explicitly (both are silent bugs otherwise):
  * FuXi stores specific humidity scaled x1000 (g/kg); ERA5/Aurora use kg/kg.
  * Aurora's ``q`` is clipped at 0.
  * FuXi's ``tp`` is log1p-normalised and is *not* carried across -- Aurora
    consumes precipitation as an output, not an input.

Usage
-----
    python tools/wx/build_aurora_batch.py \\
        --fuxi-dir local_assets/models/fuxi-2.1 \\
        --static  local_assets/models/aurora/aurora-0.25-static.pickle \\
        --init 2024092900 \\
        --out local_assets/wx_runs/init_2024092900.nc
"""

from __future__ import annotations

import argparse
import pickle
import sys
from datetime import datetime, timedelta
from pathlib import Path

import numpy as np
import torch
import xarray as xr

from aurora.batch import Batch, Metadata

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_FUXI = REPO_ROOT / "local_assets" / "models" / "fuxi-2.1"
DEFAULT_STATIC = REPO_ROOT / "local_assets" / "models" / "aurora" / "aurora-0.25-static.pickle"

#: Aurora surface variables and the FuXi channel each one comes from.
SURF_FROM_FUXI = {"2t": "t2m", "10u": "u10m", "10v": "v10m", "msl": "msl"}
#: Aurora pressure-level variables (``q`` needs the g/kg -> kg/kg fix).
ATMOS_FROM_FUXI = {"z": "z", "t": "t", "u": "u", "v": "v", "q": "q"}
AURORA_LEVELS = (50, 100, 150, 200, 250, 300, 400, 500, 600, 700, 850, 925, 1000)
#: FuXi's C85 table uses the same 13 levels as Aurora; if this ever diverges,
#: the translation below would need an interpolator and must fail loudly.
FUXI_LEVELS = (50, 100, 150, 200, 250, 300, 400, 500, 600, 700, 850, 925, 1000)
assert AURORA_LEVELS == FUXI_LEVELS, "level sets diverged; interpolation would be required"


def load_fuxi_field(nc: Path, stats_dir: Path) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """De-normalise FuXi's input back to physical units."""
    ds = xr.open_dataset(nc)
    da = ds["input"]
    mean = xr.open_dataarray(stats_dir / "mean.nc").values
    std = xr.open_dataarray(stats_dir / "std.nc").values

    if da.shape[1] != mean.shape[0]:
        raise SystemExit(f"channel mismatch: {da.shape[1]} vs {mean.shape[0]}")

    raw = da.values.astype(np.float32)
    # z-score inverse for every channel: x = raw * std + mean.
    phys = raw * std.reshape(1, -1, 1, 1) + mean.reshape(1, -1, 1, 1)
    return phys, da.coords["lat"].values, da.coords["lon"].values


def channel_index(channels: list[str], name: str) -> int:
    try:
        return channels.index(name)
    except ValueError:
        raise SystemExit(f"channel {name!r} not present in input.nc") from None


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fuxi-dir", type=Path, default=DEFAULT_FUXI)
    ap.add_argument("--input", type=Path, default=None, help="defaults to <fuxi-dir>/input.nc")
    ap.add_argument("--static", type=Path, default=DEFAULT_STATIC)
    ap.add_argument("--init", default="2024092900", help="initial time YYYYMMDDHH")
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args(list(argv) if argv is not None else None)

    inp = args.input or (args.fuxi_dir / "input.nc")
    if not inp.exists():
        raise SystemExit(f"missing {inp}\nfetch it with tools/wx/fetch_models.py")

    ds = xr.open_dataset(inp)
    channels = [str(c) for c in ds["input"].coords["channel"].values]
    phys, lat, lon = load_fuxi_field(inp, args.fuxi_dir)
    print(f"[batch] {inp.name}: {phys.shape} -> physical units")

    if phys.shape[-2:] != (721, 1440):
        raise SystemExit(f"unexpected grid {phys.shape[-2:]}, expected (721, 1440)")

    # Aurora's ``Metadata.time`` is documented as "for every batch element, the
    # time" -- one entry per batch item, i.e. the analysis time of the most
    # recent frame.  The two history frames live in the tensors, not here; two
    # entries make the decoder index past the end of the lead-time tensor.
    init = datetime.strptime(args.init, "%Y%m%d%H")
    times = (init,)

    surf_vars = {}
    for aurora_name, fuxi_name in SURF_FROM_FUXI.items():
        i = channel_index(channels, fuxi_name)
        surf_vars[aurora_name] = torch.from_numpy(phys[:, i][None])  # (1, 2, H, W)

    atmos_vars = {}
    for aurora_name, fuxi_name in ATMOS_FROM_FUXI.items():
        idx = [channel_index(channels, f"{fuxi_name}{lev}") for lev in AURORA_LEVELS]
        block = np.stack([phys[:, i] for i in idx], axis=1)  # (2, 13, H, W)
        if fuxi_name == "q":
            block = np.clip(block / 1000.0, 0.0, None)  # g/kg -> kg/kg
        atmos_vars[aurora_name] = torch.from_numpy(block[None])  # (1, 2, 13, H, W)

    static = pickle.load(open(args.static, "rb"))
    static_vars = {k: torch.as_tensor(np.asarray(static[k], dtype=np.float32)) for k in ("z", "lsm", "slt")}

    batch = Batch(
        surf_vars=surf_vars,
        static_vars=static_vars,
        atmos_vars=atmos_vars,
        metadata=Metadata(
            lat=torch.as_tensor(np.asarray(lat, dtype=np.float32)),
            lon=torch.as_tensor(np.asarray(lon, dtype=np.float32)),
            time=times,
            atmos_levels=AURORA_LEVELS,
        ),
    )

    # Sanity print: these are the numbers a human should look at before
    # trusting the run -- physical ranges, not "it did not crash".
    checks = {
        "2t_K": (float(batch.surf_vars["2t"].min()), float(batch.surf_vars["2t"].max())),
        "msl_Pa": (float(batch.surf_vars["msl"].min()), float(batch.surf_vars["msl"].max())),
        "t850_K": (float(batch.atmos_vars["t"][0, -1, AURORA_LEVELS.index(850)].min()),
                   float(batch.atmos_vars["t"][0, -1, AURORA_LEVELS.index(850)].max())),
        "q850_kgkg": (float(batch.atmos_vars["q"][0, -1, AURORA_LEVELS.index(850)].min()),
                      float(batch.atmos_vars["q"][0, -1, AURORA_LEVELS.index(850)].max())),
        "z500_m2s2": (float(batch.atmos_vars["z"][0, -1, AURORA_LEVELS.index(500)].min()),
                      float(batch.atmos_vars["z"][0, -1, AURORA_LEVELS.index(500)].max())),
    }
    for k, (lo, hi) in checks.items():
        print(f"  {k:<12} {lo:12.3f} .. {hi:12.3f}")

    # Fail loudly on unit mistakes rather than producing a plausible-looking
    # forecast from a 1000x-off humidity field.
    if not (150.0 < checks["2t_K"][0] and checks["2t_K"][1] < 350.0):
        raise SystemExit(f"2t out of physical range: {checks['2t_K']}")
    if not (90000.0 < checks["msl_Pa"][0] and checks["msl_Pa"][1] < 110000.0):
        raise SystemExit(f"msl out of physical range: {checks['msl_Pa']}")
    if not (0.0 <= checks["q850_kgkg"][0] and checks["q850_kgkg"][1] < 0.05):
        raise SystemExit(f"q850 out of physical range (unit bug?): {checks['q850_kgkg']}")

    args.out.parent.mkdir(parents=True, exist_ok=True)
    batch.to_netcdf(args.out)
    size_mb = args.out.stat().st_size / 1e6
    print(f"[batch] wrote {args.out} ({size_mb:.0f} MB) frames={times}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
