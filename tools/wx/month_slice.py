#!/usr/bin/env python3
"""Slice a month-long Aurora rollout into per-place, per-day weather facts.

Reads the 6-hourly NetCDF steps written by ``tools/wx/run_aurora.py`` and
produces one JSON document with:

* **48 cities** from ``assets/world/07_cities.md`` -- bilinearly interpolated
  from the 0.45 degree grid at each city's coordinates, aggregated to UTC days;
* **11 polities** from ``assets/data/geo/world_nations.geojson`` -- area
  weighted (cos latitude) statistics over all grid cells inside the border;
* **8 climate zones** from ``assets/data/geo/world_climate.geojson`` -- same
  area-weighted statistics over the Köppen-derived climate polygons.

Sampling: four snapshots per UTC day (00/06/12/18 UTC).  The 00Z snapshot of
2026-03-01 comes from the (regridded) virtual initial state; steps 1..123 are
forecasts; step 124 (2026-04-01 00Z) is a boundary step excluded from the
monthly aggregates.

Fields the model provides: 2t (2 m temperature), 10u/10v (10 m wind), msl
(mean sea-level pressure), z500 (500 hPa geopotential), t850 (850 hPa
temperature), q850 (850 hPa specific humidity).  Fields the model does NOT
provide (precipitation, dewpoint/RH, radiation) are recorded as unavailable,
never invented.

Usage
-----
    python tools/wx/month_slice.py \\
        --run local_assets/wx_runs/aurora_virtual_2026-03 \\
        --init local_assets/wx_runs/virtual_2026-03-01/init_2026030100.nc \\
        --out assets/data/wx/weather_2026-03.json
"""

from __future__ import annotations

import argparse
import json
import math
import re
from datetime import date, datetime, timedelta
from pathlib import Path

import numpy as np
import xarray as xr

REPO_ROOT = Path(__file__).resolve().parents[2]
G0 = 9.80665

#: Impact rules that can be evaluated from Aurora's surface fields.  The same
#: thresholds as tools/wx/world_slice.py; rain / humidity / radiation rules are
#: unavailable because Aurora does not emit those channels.
IMPACT_RULES = {
    "heat_stress": ("t2m_max_degc >= 35", "人体热应激：日最高气温 ≥ 35 °C"),
    "freeze": ("t2m_min_degc <= 0", "霜冻/道路结冰：日最低气温 ≤ 0 °C"),
    "gale": ("ws10m_max_ms >= 10.8", "6 级及以上大风：10 m 风速 ≥ 10.8 m/s（蒲福 6 级下限）"),
}

UNAVAILABLE_RULES = {
    "heavy_rain": ("precip_mm_day >= 50", "暴雨：24 h 累计降水 ≥ 50 mm（Aurora 无降水通道）"),
    "humid_stress": ("rh_mean_pct >= 85", "高湿闷热：日均相对湿度 ≥ 85 %（Aurora 无露点/湿度通道）"),
    "low_insolation": ("ssr_mj_m2_day < 5", "寡照：日总太阳辐射 < 5 MJ/m²（Aurora 无辐射通道）"),
}


# --------------------------------------------------------------------------
# Parsing the world canon
# --------------------------------------------------------------------------
_COORD_RE = re.compile(r"^\s*([+-]?\d+(?:\.\d+)?)\s*([NS])\s*,\s*([+-]?\d+(?:\.\d+)?)\s*([EW])?\s*$")


def parse_latlon(text: str) -> tuple[float, float]:
    m = _COORD_RE.match(text)
    if not m:
        raise ValueError(f"cannot parse coordinates: {text!r}")
    lat = float(m.group(1)) * (1 if m.group(2) == "N" else -1)
    lon = float(m.group(3))
    if m.group(4) == "W" and lon > 0:
        lon = -lon
    elif m.group(4) == "E" and lon < 0:
        lon = -lon
    return lat, lon


def load_cities(path: Path) -> list[dict]:
    cities = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) < 7 or not cells[0].isdigit():
            continue
        idx = int(cells[0])
        lat, lon = parse_latlon(cells[3])
        cities.append({
            "id": f"c{idx:02d}",
            "index": idx,
            "name": cells[1],
            "nation": cells[2],
            "lat": lat,
            "lon": lon,
            "tz": cells[4],
            "pop_wan": cells[5].replace(",", ""),
        })
    if len(cities) != 48:
        raise SystemExit(f"expected 48 cities in {path}, got {len(cities)}")
    return cities


def bilinear_weights(lat: np.ndarray, lon: np.ndarray, clat: float, clon: float) -> list[tuple[int, int, float]]:
    """Weights of the four surrounding grid cells for a point (lat, lon)."""
    # lat is descending: 90 ... -89.55
    i = int(np.searchsorted(-lat, -clat, side="right") - 1)
    i = max(0, min(i, len(lat) - 2))
    fy = (lat[i] - clat) / (lat[i] - lat[i + 1])
    fy = float(np.clip(fy, 0.0, 1.0))

    target = clon % 360.0
    j = int(np.searchsorted(lon, target, side="right") - 1)
    if j < 0:
        j = len(lon) - 1  # wrap between lon[-1] and lon[0] + 360
        j2 = 0
        span = lon[0] + 360.0 - lon[j]
        fx = (target - lon[j]) / span if target >= lon[j] else (target + 360.0 - lon[j]) / span
    else:
        j2 = (j + 1) % len(lon)
        span = lon[j2] - lon[j] if j2 != 0 else lon[0] + 360.0 - lon[j]
        fx = (target - lon[j]) / span
    fx = float(np.clip(fx, 0.0, 1.0))
    return [
        (i, j, (1 - fy) * (1 - fx)),
        (i, j2, (1 - fy) * fx),
        (i + 1, j, fy * (1 - fx)),
        (i + 1, j2, fy * fx),
    ]


# --------------------------------------------------------------------------
# Loading the rollout
# --------------------------------------------------------------------------
def open_step(run_dir: Path, step: int) -> dict:
    path = run_dir / f"{step:03d}.nc"
    if not path.exists():
        raise SystemExit(f"missing step file {path}")
    ds = xr.open_dataset(path)
    out = {
        "valid_time": str(ds.attrs.get("valid_time", "")),
        "lat": ds["lat"].values.astype(np.float64),
        "lon": ds["lon"].values.astype(np.float64),
        "t2m": ds["2t"].values.astype(np.float32),
        "u10": ds["10u"].values.astype(np.float32),
        "v10": ds["10v"].values.astype(np.float32),
        "msl": ds["msl"].values.astype(np.float32),
        "z500": ds["z500"].values.astype(np.float32),
        "t850": ds["t850"].values.astype(np.float32),
        "q850": ds["q850"].values.astype(np.float32),
    }
    ds.close()
    return out


def load_init_on_grid(init_path: Path, lat: np.ndarray, lon: np.ndarray) -> dict:
    """Regrid the 0.25 degree virtual initial Batch to the 0.45 degree step grid."""
    from aurora.batch import Batch

    batch = Batch.from_netcdf(init_path).regrid(0.45).crop(4)
    glat = batch.metadata.lat.numpy().astype(np.float64)
    glon = batch.metadata.lon.numpy().astype(np.float64)
    if glat.shape != lat.shape or not np.allclose(glat, lat) or not np.allclose(glon, lon):
        raise SystemExit(
            f"init grid does not match step grid: init {glat.shape}/{glon.shape} vs step {lat.shape}/{lon.shape}"
        )
    levels = [int(l) for l in batch.metadata.atmos_levels]

    def vec(da):
        return da[0, -1].float().numpy().astype(np.float32)

    return {
        "valid_time": "2026-03-01 00:00:00",
        "lat": lat,
        "lon": lon,
        "t2m": vec(batch.surf_vars["2t"]),
        "u10": vec(batch.surf_vars["10u"]),
        "v10": vec(batch.surf_vars["10v"]),
        "msl": vec(batch.surf_vars["msl"]),
        "z500": vec(batch.atmos_vars["z"][0, -1, levels.index(500)].unsqueeze(0).unsqueeze(0)),
        "t850": vec(batch.atmos_vars["t"][0, -1, levels.index(850)].unsqueeze(0).unsqueeze(0)),
        "q850": vec(batch.atmos_vars["q"][0, -1, levels.index(850)].unsqueeze(0).unsqueeze(0)),
    }


def sample_points(grid: dict, cities: list[dict]) -> dict[str, dict[str, float]]:
    """Bilinearly sample every city from one snapshot."""
    t2 = grid["t2m"]; u = grid["u10"]; v = grid["v10"]
    ws = np.hypot(u, v)
    msl = grid["msl"]; t850 = grid["t850"]; z500 = grid["z500"]; q850 = grid["q850"]
    out = {}
    for c in cities:
        vals = {"t2m": 0.0, "ws": 0.0, "msl": 0.0, "t850": 0.0, "z500": 0.0, "q850": 0.0}
        for i, j, w in bilinear_weights(grid["lat"], grid["lon"], c["lat"], c["lon"]):
            vals["t2m"] += w * float(t2[i, j])
            vals["ws"] += w * float(ws[i, j])
            vals["msl"] += w * float(msl[i, j])
            vals["t850"] += w * float(t850[i, j])
            vals["z500"] += w * float(z500[i, j])
            vals["q850"] += w * float(q850[i, j])
        out[c["id"]] = vals
    return out


# --------------------------------------------------------------------------
# Region masks
# --------------------------------------------------------------------------
def build_masks(lat: np.ndarray, lon: np.ndarray) -> tuple[list[dict], list[dict]]:
    """Return nation and climate-zone descriptors with flat cell indices and weights."""
    import shapely
    from shapely.geometry import shape
    from shapely.ops import unary_union

    lon2d, lat2d = np.meshgrid(lon, lat)
    lon180 = ((lon2d + 180.0) % 360.0) - 180.0
    cosw = np.cos(np.deg2rad(lat2d)).astype(np.float64)

    # --- nations ---
    gj = json.loads((REPO_ROOT / "assets" / "data" / "geo" / "world_nations.geojson").read_text(encoding="utf-8"))
    nations = []
    for f in gj["features"]:
        props = f["properties"]
        geom = shape(f["geometry"])
        mask = shapely.contains_xy(geom, lon180, lat2d)
        idx = np.flatnonzero(mask.ravel())
        w = (cosw.ravel()[idx]).astype(np.float64)
        w /= w.sum()
        nations.append({
            "nation_id": props["nation_id"], "name": props["name"], "short": props["short"],
            "cells": int(idx.size), "idx": idx, "w": w,
        })
        if idx.size == 0:
            raise SystemExit(f"nation {props['name']} has no grid cells")

    # --- climate zones (2787 polygons dissolved by zone) ---
    gjc = json.loads((REPO_ROOT / "assets" / "data" / "geo" / "world_climate.geojson").read_text(encoding="utf-8"))
    groups: dict[str, dict] = {}
    for f in gjc["features"]:
        p = f["properties"]
        zone = p["zone"]
        g = groups.setdefault(zone, {"zone": zone, "name": p["name"], "geoms": []})
        g["geoms"].append(shape(f["geometry"]))
    zones = []
    for zone, g in sorted(groups.items(), key=lambda kv: kv[1]["name"]):
        geom = unary_union(g["geoms"])
        mask = shapely.contains_xy(geom, lon180, lat2d)
        idx = np.flatnonzero(mask.ravel())
        w = (cosw.ravel()[idx]).astype(np.float64)
        w /= w.sum()
        zones.append({"zone": zone, "name": g["name"], "cells": int(idx.size), "idx": idx, "w": w})
        if idx.size == 0:
            raise SystemExit(f"climate zone {g['name']} has no grid cells")

    print("[month] region cell counts:")
    print("  nations:", ", ".join(f"{n['short']}={n['cells']}" for n in nations))
    print("  climate:", ", ".join(f"{z['name']}={z['cells']}" for z in zones))
    return nations, zones


# --------------------------------------------------------------------------
# Daily aggregation
# --------------------------------------------------------------------------
def agg_city_day(samples: list[dict]) -> dict:
    t = [s["t2m"] - 273.15 for s in samples]
    ws = [s["ws"] for s in samples]
    msl = [s["msl"] / 100.0 for s in samples]
    t850 = [s["t850"] - 273.15 for s in samples]
    z500 = [s["z500"] / G0 for s in samples]
    q850 = [s["q850"] * 1000.0 for s in samples]
    d = {
        "t2m_max_degc": round(max(t), 1),
        "t2m_min_degc": round(min(t), 1),
        "t2m_mean_degc": round(sum(t) / len(t), 1),
        "ws10m_max_ms": round(max(ws), 1),
        "ws10m_mean_ms": round(sum(ws) / len(ws), 1),
        "msl_mean_hpa": round(sum(msl) / len(msl), 1),
        "t850_mean_degc": round(sum(t850) / len(t850), 1),
        "z500_gpm_mean": round(sum(z500) / len(z500)),
        "q850_mean_gkg": round(max(0.0, sum(q850) / len(q850)), 2),
    }
    impacts = []
    if d["t2m_max_degc"] >= 35:
        impacts.append({"id": "heat_stress", "rule": IMPACT_RULES["heat_stress"][0]})
    if d["t2m_min_degc"] <= 0:
        impacts.append({"id": "freeze", "rule": IMPACT_RULES["freeze"][0]})
    if d["ws10m_max_ms"] >= 10.8:
        impacts.append({"id": "gale", "rule": IMPACT_RULES["gale"][0]})
    d["impacts"] = impacts
    return d


def agg_region_day(cell_stats: dict, region: dict) -> dict:
    idx = region["idx"]; w = region["w"]
    def wmean(field: np.ndarray) -> float:
        return float(np.dot(w, np.asarray(field).ravel()[idx]))

    d = {
        "t2m_max_degc": round(float(cell_stats["t2m_max"].ravel()[idx].max()), 1),
        "t2m_min_degc": round(float(cell_stats["t2m_min"].ravel()[idx].min()), 1),
        "t2m_mean_degc": round(wmean(cell_stats["t2m_mean"]), 1),
        "ws10m_max_ms": round(float(cell_stats["ws_max"].ravel()[idx].max()), 1),
        "ws10m_mean_ms": round(wmean(cell_stats["ws_mean"]), 1),
        "msl_mean_hpa": round(wmean(cell_stats["msl_mean"]), 1),
        "t850_mean_degc": round(wmean(cell_stats["t850_mean"]), 1),
        "z500_gpm_mean": round(wmean(cell_stats["z500_mean"])),
        "q850_mean_gkg": round(max(0.0, wmean(cell_stats["q850_mean"])), 2),
    }
    impacts = []
    if d["t2m_max_degc"] >= 35:
        impacts.append({"id": "heat_stress", "rule": IMPACT_RULES["heat_stress"][0]})
    if d["t2m_min_degc"] <= 0:
        impacts.append({"id": "freeze", "rule": IMPACT_RULES["freeze"][0]})
    if d["ws10m_max_ms"] >= 10.8:
        impacts.append({"id": "gale", "rule": IMPACT_RULES["gale"][0]})
    d["impacts"] = impacts
    return d


def day_cell_stats(grids: list[dict]) -> dict:
    """Aggregate four snapshots into per-cell daily statistics."""
    t = np.stack([g["t2m"] - 273.15 for g in grids]).astype(np.float32)
    ws = np.stack([np.hypot(g["u10"], g["v10"]) for g in grids]).astype(np.float32)
    msl = np.stack([g["msl"] / 100.0 for g in grids]) / 1.0
    t850 = np.stack([g["t850"] - 273.15 for g in grids]).astype(np.float32)
    z500 = np.stack([g["z500"] / G0 for g in grids]).astype(np.float32)
    q850 = np.stack([g["q850"] * 1000.0 for g in grids]).astype(np.float32)
    return {
        "t2m_max": t.max(axis=0), "t2m_min": t.min(axis=0), "t2m_mean": t.mean(axis=0),
        "ws_max": ws.max(axis=0), "ws_mean": ws.mean(axis=0),
        "msl_mean": msl.mean(axis=0),
        "t850_mean": t850.mean(axis=0),
        "z500_mean": z500.mean(axis=0),
        "q850_mean": q850.mean(axis=0),
    }


def month_summary(days: list[dict]) -> dict:
    tmean = [d["t2m_mean_degc"] for d in days]
    return {
        "t2m_mean_degc": round(sum(tmean) / len(tmean), 1),
        "t2m_max_degc": round(max(d["t2m_max_degc"] for d in days), 1),
        "t2m_min_degc": round(min(d["t2m_min_degc"] for d in days), 1),
        "ws10m_mean_ms": round(sum(d["ws10m_mean_ms"] for d in days) / len(days), 1),
        "ws10m_max_ms": round(max(d["ws10m_max_ms"] for d in days), 1),
        "msl_mean_hpa": round(sum(d["msl_mean_hpa"] for d in days) / len(days), 1),
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--run", type=Path, default=REPO_ROOT / "local_assets" / "wx_runs" / "aurora_virtual_2026-03")
    ap.add_argument("--init", type=Path, default=REPO_ROOT / "local_assets" / "wx_runs" / "virtual_2026-03-01" / "init_2026030100.nc")
    ap.add_argument("--out", type=Path, default=REPO_ROOT / "assets" / "data" / "wx" / "weather_2026-03.json")
    ap.add_argument("--days", type=int, default=31, help="number of March days to aggregate (for testing)")
    ap.add_argument("--check-geo", action="store_true", help="only build region masks and exit (no rollout files needed)")
    args = ap.parse_args(list(argv) if argv is not None else None)

    cities = load_cities(REPO_ROOT / "assets" / "world" / "07_cities.md")

    # Grid coordinates from the first step (or the smoke step if present).
    if args.check_geo:
        lat = np.linspace(90.0, -89.55, 400)
        lon = np.arange(0.0, 360.0, 0.45)
        build_masks(lat, lon)
        print("[month] geometry check ok")
        return 0

    s1 = open_step(args.run, 1)
    lat, lon = s1["lat"], s1["lon"]
    nlat, nlon = len(lat), len(lon)
    print(f"[month] grid {nlat}x{nlon}  lat {lat[0]:.2f}..{lat[-1]:.2f}  lon {lon[0]:.2f}..{lon[-1]:.2f}")

    nations, zones = build_masks(lat, lon)

    print("[month] regridding virtual initial state to 0.45 deg ...")
    init = load_init_on_grid(args.init, lat, lon)

    city_days: dict[str, list[dict]] = {c["id"]: [] for c in cities}
    nation_days: dict[str, list[dict]] = {n["nation_id"]: [] for n in nations}
    zone_days: dict[str, list[dict]] = {z["zone"]: [] for z in zones}

    for day_i in range(args.days):
        d = date(2026, 3, 1) + timedelta(days=day_i)
        grids = []
        for k in range(4):
            step = 4 * day_i + k
            if step == 0:
                grids.append(init)
            else:
                if not (args.run / f"{step:03d}.nc").exists():
                    raise SystemExit(f"missing step file {args.run / f'{step:03d}.nc'}")
                g = open_step(args.run, step)
                vt = g["valid_time"]
                if not vt.startswith(d.isoformat()):
                    raise SystemExit(f"step {step} valid_time {vt} != expected date {d}")
                grids.append(g)

        # cities
        per_step = [sample_points(g, cities) for g in grids]
        for c in cities:
            ss = [ps[c["id"]] for ps in per_step]
            rec = {"date": d.isoformat()}
            rec.update(agg_city_day(ss))
            city_days[c["id"]].append(rec)

        # regions
        cs = day_cell_stats(grids)
        for n in nations:
            rec = {"date": d.isoformat()}
            rec.update(agg_region_day(cs, n))
            nation_days[n["nation_id"]].append(rec)
        for z in zones:
            rec = {"date": d.isoformat()}
            rec.update(agg_region_day(cs, z))
            zone_days[z["zone"]].append(rec)

        print(f"[month] {d} done  (grid mean t2m {float(cs['t2m_mean'].mean()):.1f} C)", flush=True)

    # assemble
    out_cities = []
    for c in cities:
        days = city_days[c["id"]]
        out_cities.append({
            "id": c["id"], "index": c["index"], "name": c["name"], "nation": c["nation"],
            "tz": c["tz"], "pop_wan": c["pop_wan"], "lat": c["lat"], "lon": c["lon"],
            "month_summary": month_summary(days), "days": days,
        })
    out_nations = []
    for n in nations:
        days = nation_days[n["nation_id"]]
        out_nations.append({
            "nation_id": n["nation_id"], "name": n["name"], "short": n["short"],
            "cells": n["cells"], "month_summary": month_summary(days), "days": days,
        })
    out_zones = []
    for z in zones:
        days = zone_days[z["zone"]]
        out_zones.append({
            "zone": z["zone"], "name": z["name"], "cells": z["cells"],
            "month_summary": month_summary(days), "days": days,
        })

    doc = {
        "schema": "freebird-weather-facts/2",
        "world": "寰陆星 · 2026-03",
        "dates": [(date(2026, 3, 1) + timedelta(days=i)).isoformat() for i in range(args.days)],
        "provenance": {
            "model": "microsoft/aurora aurora-0.25-finetuned.ckpt (1.3B + LoRA)",
            "device": "cpu",
            "grid_deg": 0.45,
            "grid_shape": [nlat, nlon],
            "init_time": "2026-03-01T00:00:00",
            "init_source": "virtual slice: real ERA5 2024-09-29 00Z analysis + seasonal correction (docs/WX_MODELS.md)",
            "steps_simulated": 124,
            "steps_used_in_daily": "0 (init) + 1..123; step 124 = 2026-04-01 00Z boundary, excluded",
            "step_hours": 6,
            "sampling": "four snapshots per UTC day at 00/06/12/18 UTC; 2026-03-01 00Z is the regridded initial state",
            "source_run": str(args.run).replace(str(REPO_ROOT), "<repo>"),
            "precedence": "10_month_2026-03.md / 01_geography.md anchors win on conflict; see assets/world/14_weather_2026-03.md",
        },
        "units": {
            "t2m": "degC (K - 273.15)", "ws10m": "m/s (hypot of 10u, 10v)", "msl": "hPa (Pa / 100)",
            "t850": "degC", "z500": "geopotential metres (m2/s2 / 9.80665)", "q850": "g/kg (kg/kg * 1000)",
        },
        "availability": {
            "provided": ["t2m_max_degc", "t2m_min_degc", "t2m_mean_degc", "ws10m_max_ms", "ws10m_mean_ms",
                         "msl_mean_hpa", "t850_mean_degc", "z500_gpm_mean", "q850_mean_gkg"],
            "unavailable": {
                "precip_mm_day": "Aurora surface output has no precipitation",
                "rh_mean_pct": "Aurora surface output has no dewpoint/humidity",
                "ssr_mj_m2_day": "Aurora surface output has no radiation",
                "visibility_km": "not modelled",
            },
        },
        "impact_rules": {k: {"rule": v[0], "why": v[1]} for k, v in IMPACT_RULES.items()},
        "unavailable_impact_rules": {k: {"rule": v[0], "why": v[1]} for k, v in UNAVAILABLE_RULES.items()},
        "cities": out_cities,
        "nations": out_nations,
        "climate_zones": out_zones,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(doc, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"[month] wrote {args.out} ({args.out.stat().st_size / 1024:.0f} KB)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())