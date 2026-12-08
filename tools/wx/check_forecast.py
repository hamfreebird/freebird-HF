"""Sanity-check an Aurora forecast step against its own initial state.

A 6-hour forecast must stay close to the analysis it started from: if t2m moves
by tens of kelvin, the normalisation or the variable ordering is wrong. This
prints the bias, the spatial correlation and the largest local change, which is
what "the model ran" should mean before anyone cites a number from it.
"""

import sys
from pathlib import Path

import numpy as np
import xarray as xr

run = Path(sys.argv[1] if len(sys.argv) > 1 else "local_assets/wx_runs/aurora_small")
init_path = Path(sys.argv[2] if len(sys.argv) > 2 else "local_assets/wx_runs/init_2024092900.nc")

fc = xr.open_dataset(run / "001.nc")
an = xr.open_dataset(init_path)

# Forecast grid is 0.45 deg (401x800 before the model trims one row); the
# analysis is 0.25 deg, so compare on the forecast grid by nearest sampling.
lat_f, lon_f = fc["lat"].values, fc["lon"].values
lat_a, lon_a = an["latitude"].values, an["longitude"].values


def sample(da, lat, lon):
    # Drop singleton dimensions (batch/history/level) before sampling so the
    # array is plain (lat, lon).
    da = da.squeeze(drop=True)
    if da.ndim != 2:
        raise SystemExit(f"expected a 2-D field after squeeze, got {da.dims}")
    iy = np.abs(lat_a[None, :] - lat[:, None]).argmin(axis=1)
    ix = np.abs(lon_a[None, :] - lon[:, None]).argmin(axis=1)
    return da.values[np.ix_(iy, ix)]


print(f"forecast {run/'001.nc'}  grid={fc['2t'].shape}  valid={fc.attrs.get('valid_time')}")
print(f"analysis {init_path}  time={an['time'].values[-1]}")

for var, akind, aname in (("2t", "surf", "surf_2t"), ("msl", "surf", "surf_msl")):
    f = fc[var].values
    a2 = an[aname].isel(history=-1)
    a = sample(a2, lat_f, lon_f)
    d = f - a
    # Correlation over the whole field.
    corr = float(np.corrcoef(f.ravel(), a.ravel())[0, 1])
    # Tolerance per field: 8 K is generous for 6 h at 2 m, 800 Pa (8 hPa) allows
    # a deepening low to move, which is the dominant signal at 6 h lead. The
    # correlation floor is looser for pressure because a moving cyclone
    # decorrelates the field faster than temperature does.
    tol = 8.0 if var == "2t" else 800.0
    corr_min = 0.98 if var == "2t" else 0.95
    rms = float(np.sqrt(np.mean(d ** 2)))
    ok = rms < tol and corr > corr_min
    print(f"\n{var}: analysis [{a.min():.2f}, {a.max():.2f}] -> forecast [{f.min():.2f}, {f.max():.2f}]")
    print(f"     bias {d.mean():+.3f}  rmse {rms:.3f}  max|d| {np.abs(d).max():.3f}  corr {corr:.5f}")
    print(f"     verdict: {'OK' if ok else 'SUSPECT'}")

for var in ("z500", "t850"):
    if var in fc and f"atmos_{var[0]}" in an:
        lev = int(var[1:])
        f = fc[var].values
        a2 = an[f"atmos_{var[0]}"].sel(level=lev).isel(history=-1)
        a = sample(a2, lat_f, lon_f)
        d = f - a
        corr = float(np.corrcoef(f.ravel(), a.ravel())[0, 1])
        print(f"\n{var}: bias {d.mean():+.3f}  max|d| {np.abs(d).max():.3f}  corr {corr:.5f}")
