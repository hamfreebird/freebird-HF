#!/usr/bin/env python3
"""Build a virtual 2026-03-01 00Z climate slice for Aurora from a real ERA5 state.

Why this exists
---------------
The game's canonical month is 2026-03.  Real ERA5 for that month cannot be
fetched from CDS (the dataset licence is not accepted: HTTP 403), and the world
is fictional anyway -- what the world needs is a *virtual* slice that looks like
early March, not a replay of a real date.

This tool takes the real 2024-09-29 00Z ERA5 analysis batch (the only real
initial state we have) and applies a **seasonal correction** to move its
thermodynamics from late September to 1 March:

* **Solar forcing.**  Daily-mean top-of-atmosphere insolation is computed with
  Cooper's declination formula for both dates on every latitude band.  The
  difference ``dQ = Q(Mar 1) - Q(Sep 29)`` is negative in the northern
  hemisphere (less sun -> colder) and positive in the southern hemisphere.
* **Temperature.**  ``dT(lat, lsm) = k(hemisphere, land/ocean) * clip(dQ, -38, 38)``
  where ``k`` is calibrated to typical station contrasts between the two dates
  (NH land 0.42, NH ocean 0.22, SH land 0.25, SH ocean 0.16 K per W/m2).  The
  land/sea weighting uses the real ``lsm`` static field; a smooth latitudinal
  weight blends the two hemispheres across 15S-15N.  The same ``dT`` (scaled by
  a fixed level weight) is added to the 13-level temperature field.
* **Humidity.**  Specific humidity is rescaled so relative humidity is roughly
  unchanged: ``q_new = q * es(T_new) / es(T_old)`` with the Magnus formula.
* **Geopotential.**  The 13-level geopotential is rebuilt hydrostatically from
  the bottom up: ``dz(p) = (Rd/g) * mean(dT_layer) * ln(p_lower/p_upper)``.
* **Dynamics.**  10 m wind, sea-level pressure, and the static fields are kept
  from the real analysis: this is a *thermodynamically* March state with a
  real late-September circulation pattern, which is the honest compromise when
  only one real initial state is available.

The two history frames are both shifted with the same correction; only the
metadata date is relabelled to 2026-03-01 00Z.  The output is a complete
0.25 degree Aurora ``Batch`` (721x1440x13 levels, two history frames), ~335 MB,
and is **local-only** (under ``local_assets/``; never committed).

Usage
-----
    python tools/wx/make_virtual_slice.py \\
        --input local_assets/wx_runs/init_2024092900.nc \\
        --out local_assets/wx_runs/virtual_2026-03-01/init_2026030100.nc \\
        --date 2026-03-01T00
"""

from __future__ import annotations

import argparse
import json
import math
from datetime import datetime
from pathlib import Path

import numpy as np
import torch

from aurora.batch import Batch, Metadata

REPO_ROOT = Path(__file__).resolve().parents[2]

#: Hemisphere / surface-type sensitivity, K per W/m2 of daily-mean insolation
#: change.  Calibrated against typical station contrasts Sep 29 -> Mar 1:
#: e.g. Beijing ~ -16 K (land, 40N), Moscow ~ -15 K (land, 56N),
#: North Atlantic ~ -8 K (ocean, 50N), Sydney ~ +5 K (land, 34S),
#: Southern Ocean ~ +6 K (ocean, 50S), South Pole ~ +9 K.
K_NH_LAND = 0.42
K_NH_OCEAN = 0.22
K_SH_LAND = 0.25
K_SH_OCEAN = 0.16
#: Insolation change is capped so polar day/night onset does not dominate the
#: empirical temperature response.
DQ_CAP_W_M2 = 38.0

#: Fraction of the surface dT that is applied at each pressure level (hPa).
LEVEL_WEIGHT = {
    50: 0.30, 100: 0.45, 150: 0.50, 200: 0.60, 250: 0.65, 300: 0.70,
    400: 0.80, 500: 0.90, 600: 0.95, 700: 1.00, 850: 1.00, 925: 1.00, 1000: 1.00,
}

RD_OVER_G = 287.05 / 9.80665  # m/K


def solar_declination(day_of_year: int) -> float:
    """Cooper (1969) solar declination in radians."""
    return math.radians(23.45 * math.sin(math.radians(360.0 / 365.0 * (284 + day_of_year))))


def daily_insolation(lat_deg: np.ndarray, decl_rad: float) -> np.ndarray:
    """Daily-mean top-of-atmosphere insolation (W/m2) on horizontal ground."""
    phi = np.deg2rad(lat_deg)
    x = np.clip(-np.tan(phi) * math.tan(decl_rad), -1.0, 1.0)
    h0 = np.arccos(x)
    s0 = 1361.0
    return (s0 / math.pi) * (
        h0 * np.sin(phi) * math.sin(decl_rad)
        + np.cos(phi) * math.cos(decl_rad) * np.sin(h0)
    )


def saturation_vapour_pressure(t_k: np.ndarray) -> np.ndarray:
    """Magnus saturation vapour pressure (hPa); T in kelvin."""
    t_c = np.clip(t_k - 273.15, -100.0, 60.0)
    return 6.112 * np.exp(17.67 * t_c / (t_c + 243.5))


def surface_delta_t(lat_deg: np.ndarray, lsm: np.ndarray, dq: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Return (dT on the latitude-longitude grid, latitudes in degrees)."""
    # Blend the hemisphere coefficients smoothly across 15S-15N.
    w_nh = np.clip((lat_deg + 15.0) / 30.0, 0.0, 1.0)[:, None]  # (nlat, 1)
    k_land = K_SH_LAND + (K_NH_LAND - K_SH_LAND) * w_nh
    k_ocean = K_SH_OCEAN + (K_NH_OCEAN - K_SH_OCEAN) * w_nh
    land_frac = np.clip(lsm, 0.0, 1.0)
    k = k_ocean * (1.0 - land_frac) + k_land * land_frac  # (nlat, nlon)
    return k * np.clip(dq, -DQ_CAP_W_M2, DQ_CAP_W_M2)[:, None], lat_deg


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--input", type=Path, default=REPO_ROOT / "local_assets" / "wx_runs" / "init_2024092900.nc")
    ap.add_argument("--out", type=Path, default=REPO_ROOT / "local_assets" / "wx_runs" / "virtual_2026-03-01" / "init_2026030100.nc")
    ap.add_argument("--date", default="2026-03-01T00", help="virtual init time (UTC)")
    ap.add_argument("--dry-run", action="store_true", help="print statistics only; do not write NetCDF")
    args = ap.parse_args(list(argv) if argv is not None else None)

    target = datetime.fromisoformat(args.date)
    batch = Batch.from_netcdf(args.input)
    base_time = batch.metadata.time[0]
    if isinstance(base_time, str):
        base_time = datetime.fromisoformat(base_time)
    base_time = base_time.replace(tzinfo=None) if getattr(base_time, "tzinfo", None) else base_time

    lat = batch.metadata.lat.numpy().astype(np.float64)
    lsm = batch.static_vars["lsm"].numpy().astype(np.float64)
    levels = [int(l) for l in batch.metadata.atmos_levels]

    base_doy = int(base_time.timetuple().tm_yday)
    target_doy = int(target.timetuple().tm_yday)
    q_base = daily_insolation(lat, solar_declination(base_doy))
    q_target = daily_insolation(lat, solar_declination(target_doy))
    dq = q_target - q_base
    dt_surf_2d, _ = surface_delta_t(lat, lsm, dq)  # (nlat, nlon)
    dt_surf = dt_surf_2d.astype(np.float32)
    print(f"[virtual] base {base_time:%Y-%m-%d %HZ} doy={base_doy} -> target {target:%Y-%m-%d %HZ} doy={target_doy}")
    print(f"[virtual] declination base {math.degrees(solar_declination(base_doy)):.2f} deg, "
          f"target {math.degrees(solar_declination(target_doy)):.2f} deg")
    for la in (80, 60, 40, 20, 0, -20, -40, -60):
        i = int(np.abs(lat - la).argmin())
        print(f"[virtual]   lat {la:+3d}: dQ={dq[i]:+6.1f} W/m2  mean dT={float(dt_surf[i].mean()):+5.1f} K  "
              f"(land {float(dt_surf[i][lsm[i] > 0.5].mean()) if (lsm[i] > 0.5).any() else float('nan'):+5.1f}, "
              f"ocean {float(dt_surf[i][lsm[i] <= 0.5].mean()) if (lsm[i] <= 0.5).any() else float('nan'):+5.1f})")

    # Work on float32 copies for all history frames.
    def apply_dt(arr: torch.Tensor, dt: np.ndarray) -> torch.Tensor:
        """arr is (1, history, ..., nlat, nlon); add dt to the last two dims."""
        out = arr.clone().float()
        out += torch.from_numpy(dt).to(out.dtype)
        return out

    surf = {k: v.clone() for k, v in batch.surf_vars.items()}
    atmos = {k: v.clone() for k, v in batch.atmos_vars.items()}

    before_mean = float(surf["2t"].mean())
    surf["2t"] = apply_dt(surf["2t"], dt_surf)

    # Atmospheric temperature: same surface dT scaled per level.
    dt_level = np.stack([dt_surf * LEVEL_WEIGHT.get(l, 1.0) for l in levels], axis=0)  # (nlev, nlat, nlon)
    dt_level_t = torch.from_numpy(dt_level.astype(np.float32))
    t_old = atmos["t"].float()
    t_new = t_old + dt_level_t[None, None]  # broadcast over batch & history
    atmos["t"] = t_new

    # Humidity: keep relative humidity roughly unchanged.
    q_old = atmos["q"].float()
    ratio = saturation_vapour_pressure(t_new.numpy()) / np.maximum(
        saturation_vapour_pressure(t_old.numpy()), 1e-6
    )
    ratio_t = torch.from_numpy(ratio.astype(np.float32))
    atmos["q"] = torch.clamp(q_old * ratio_t, min=0.0, max=0.06)

    # Geopotential: integrate hydrostatically upward from 1000 hPa.
    # Levels are ascending (50 -> 1000 hPa); index -1 is 1000 hPa.
    z_old = atmos["z"].float()
    dz = torch.zeros_like(z_old)  # (1, history, nlev, nlat, nlon)
    env = torch.from_numpy(dt_level.astype(np.float32))
    for k in range(len(levels) - 2, -1, -1):
        p_upper, p_lower = levels[k], levels[k + 1]
        mean_dt = 0.5 * (env[k] + env[k + 1])
        dz[:, :, k] = dz[:, :, k + 1] + (RD_OVER_G * math.log(p_lower / p_upper)) * mean_dt
    atmos["z"] = z_old + dz

    # Physical-range assertions.
    stats = {
        "2t_before_mean_K": round(before_mean, 3),
        "2t_after_mean_K": round(float(surf["2t"].mean()), 3),
        "2t_after_min_K": round(float(surf["2t"].min()), 2),
        "2t_after_max_K": round(float(surf["2t"].max()), 2),
        "t_min_K": round(float(atmos["t"].min()), 2),
        "t_max_K": round(float(atmos["t"].max()), 2),
        "q_min": float(atmos["q"].min()),
        "q_max": float(atmos["q"].max()),
        "z500_min": round(float(atmos["z"][:, :, levels.index(500)].min()), 1),
        "z500_max": round(float(atmos["z"][:, :, levels.index(500)].max()), 1),
    }
    print("[virtual] stats:", json.dumps(stats, ensure_ascii=False))
    if not (170.0 < stats["2t_after_min_K"] and stats["2t_after_max_K"] < 345.0):
        raise SystemExit(f"2t out of physical range after correction: {stats}")
    if not (0.0 <= stats["q_min"] and stats["q_max"] < 0.05):
        raise SystemExit(f"q out of physical range after correction: {stats}")
    if not (40000.0 < stats["z500_min"] and stats["z500_max"] < 62000.0):
        raise SystemExit(f"z500 out of physical range after correction: {stats}")

    out_batch = Batch(
        surf_vars=surf,
        static_vars={k: v.clone() for k, v in batch.static_vars.items()},
        atmos_vars=atmos,
        metadata=Metadata(
            lat=batch.metadata.lat.clone(),
            lon=batch.metadata.lon.clone(),
            time=(target,),
            atmos_levels=batch.metadata.atmos_levels,
            rollout_step=0,
        ),
    )

    meta = {
        "schema": "freebird-virtual-climate-slice/1",
        "note": "Virtual 2026-03-01 00Z initial state: real ERA5 2024-09-29 analysis with a documented seasonal correction; not a real 2026 analysis.",
        "source_analysis": str(args.input).replace(str(REPO_ROOT), "<repo>"),
        "source_time": base_time.isoformat(),
        "target_time": target.isoformat(),
        "method": {
            "insolation": "Cooper declination + daily-mean TOA insolation; dQ = Q(target) - Q(source)",
            "temperature": "dT = k(hemisphere, land/ocean) * clip(dQ, -38, 38) K; k = NH land 0.42 / NH ocean 0.22 / SH land 0.25 / SH ocean 0.16 K per W/m2; smooth 15S-15N blend",
            "humidity": "q_new = q_old * es(T_new) / es(T_old), Magnus; clipped to 0..0.06 kg/kg",
            "geopotential": "hydrostatic adjustment from 1000 hPa: dz = (Rd/g) * mean(dT_layer) * ln(p_lower/p_upper)",
            "level_weight": {str(k): v for k, v in LEVEL_WEIGHT.items()},
            "unchanged": ["10u", "10v", "msl", "static z/lsm/slt"],
        },
        "stats": stats,
    }
    if args.dry_run:
        print("[virtual] dry run only; nothing written")
        return 0

    args.out.parent.mkdir(parents=True, exist_ok=True)
    out_batch.to_netcdf(args.out)
    (args.out.parent / "virtual_slice.json").write_text(json.dumps(meta, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"[virtual] wrote {args.out} ({args.out.stat().st_size / 1e6:.0f} MB)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())