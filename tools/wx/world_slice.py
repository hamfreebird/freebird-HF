#!/usr/bin/env python3
"""Turn raw forecast grids into per-place, per-day weather facts.

This is the piece that makes the two foundation models useful to the game.  A
NetCDF of 721x1440 fields is not something a broadcast writer, a schedule or a
"does the ferry run today" rule can consume; what those need is: *where*, *which
day*, *how hot, how windy, how wet, and is that unusual*.

The output is a flat JSON document, one record per site per day, with the raw
aggregates kept alongside a small set of impact flags so that downstream code
can either read a number or read a judgement, and can see the threshold that
produced it (``impacts`` carries the rule that fired, never a bare boolean).

Units are converted to the ones a person would say out loud: degC, m/s, mm,
percent, MJ/m2.  No silent unit mixing: every field name carries its unit.

Usage
-----
    python tools/wx/world_slice.py \\
        --run local_assets/wx_runs/aurora_1p3b \\
        --sites tools/wx/sites.json \\
        --out local_assets/wx_runs/weather_facts.json
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from datetime import datetime
from pathlib import Path

import numpy as np
import xarray as xr

REPO_ROOT = Path(__file__).resolve().parents[2]

#: Aurora's short names plus the common ERA5 aliases, so the same aggregation
#: code can read a forecast dump, a raw ERA5 file, or anything else we add.
NAME_MAP = {
    "2t": "t2m", "10u": "u10m", "10v": "v10m",
    "t2m": "t2m", "u10m": "u10m", "v10m": "v10m",
    "msl": "msl", "d2m": "d2m", "tp": "tp", "ws10m": "ws10m",
    "tcw": "tcw", "ssr": "ssr", "z500": "z500", "t850": "t850", "q700": "q700",
}

#: Impact rules.  Each threshold is stated with the reasoning, because a game
#: rule that cannot be argued with is a rule that will silently rot.
IMPACT_RULES = {
    "heat_stress": ("t2m_max_degc >= 35", "人体热应激：日最高气温 ≥ 35 °C"),
    "freeze": ("t2m_min_degc <= 0", "霜冻/道路结冰：日最低气温 ≤ 0 °C"),
    "gale": ("ws10m_max_ms >= 10.8", "6 级及以上大风：10 m 风速 ≥ 10.8 m/s（蒲福 6 级下限）"),
    "heavy_rain": ("precip_mm_day >= 50", "暴雨：24 h 累计降水 ≥ 50 mm（中国气象局暴雨量级）"),
    "humid_stress": ("rh_mean_pct >= 85", "高湿闷热：日均相对湿度 ≥ 85 %"),
    "low_insolation": ("ssr_mj_m2_day < 5", "寡照：日总太阳辐射 < 5 MJ/m²"),
}


def dewpoint_to_rh(t2m_k: np.ndarray, d2m_k: np.ndarray) -> np.ndarray:
    """Relative humidity (%) from 2 m temperature and dewpoint (Magnus)."""
    def es(t_c: np.ndarray) -> np.ndarray:
        return 6.112 * np.exp(17.67 * t_c / (t_c + 243.5))

    t_c = t2m_k - 273.15
    d_c = d2m_k - 273.15
    return np.clip(100.0 * es(d_c) / es(t_c), 0.0, 100.0)


def nearest_index(coord: np.ndarray, value: float, descending: bool) -> int:
    if descending:
        return int(np.abs(coord - value).argmin())
    return int(np.abs(coord - value).argmin())


def load_run(run_dir: Path) -> tuple[list[dict], dict]:
    """Read every step file in ``run_dir`` into memory-light per-site records."""
    files = sorted(p for p in run_dir.glob("*.nc") if p.name[:3].isdigit())
    if not files:
        raise SystemExit(f"no step files in {run_dir}")
    steps = []
    grid_meta: dict = {}
    for f in files:
        ds = xr.open_dataset(f)
        names = {NAME_MAP.get(k, k): k for k in ds.data_vars if k in NAME_MAP}
        step = {
            "file": f.name,
            "valid_time": str(ds.attrs.get("valid_time", "")),
            "init_time": str(ds.attrs.get("init_time", "")),
            "source": str(ds.attrs.get("source", "")),
            "lat": ds["lat"].values,
            "lon": ds["lon"].values,
            "vars": {canon: ds[src].values.astype(np.float64) for canon, src in names.items()},
        }
        steps.append(step)
        grid_meta = {
            "nlat": len(step["lat"]),
            "nlon": len(step["lon"]),
            "lat_first": float(step["lat"][0]),
            "lat_last": float(step["lat"][-1]),
            "lon_first": float(step["lon"][0]),
            "lon_last": float(step["lon"][-1]),
        }
    return steps, grid_meta


def parse_time(value: str) -> datetime | None:
    for fmt in ("%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M", "%Y-%m-%d"):
        try:
            return datetime.strptime(value.strip(), fmt)
        except ValueError:
            continue
    try:
        return datetime.fromisoformat(value.strip())
    except ValueError:
        return None


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--run", type=Path, required=True, help="directory of per-step NetCDF files")
    ap.add_argument("--sites", type=Path, default=REPO_ROOT / "tools" / "wx" / "sites.json")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--step-hours", type=float, default=6.0)
    args = ap.parse_args(list(argv) if argv is not None else None)

    sites = json.loads(args.sites.read_text(encoding="utf-8"))["sites"]
    steps, grid = load_run(args.run)
    lat = steps[0]["lat"]
    lon = steps[0]["lon"]
    descending = lat[0] > lat[-1]

    # Collect per-site, per-step samples.
    samples: dict[str, list[dict]] = {s["id"]: [] for s in sites}
    for st in steps:
        t = parse_time(st["valid_time"])
        for site in sites:
            iy = nearest_index(lat, site["lat"], descending)
            # Longitudes may be 0..360 or -180..180.
            target = site["lon"] % 360.0
            ix = nearest_index(lon, target, False)
            rec = {
                "valid_time": st["valid_time"],
                "date": t.date().isoformat() if t else None,
                "grid": [float(lat[iy]), float(lon[ix])],
            }
            v = st["vars"]
            if "t2m" in v:
                rec["t2m_degc"] = round(float(v["t2m"][iy, ix]) - 273.15, 3)
            if "d2m" in v and "t2m" in v:
                rh = dewpoint_to_rh(
                    np.array([v["t2m"][iy, ix]]), np.array([v["d2m"][iy, ix]])
                )
                rec["rh_pct"] = round(float(rh[0]), 2)
            if "u10m" in v and "v10m" in v:
                rec["ws10m_ms"] = round(
                    float(math.hypot(v["u10m"][iy, ix], v["v10m"][iy, ix])), 3
                )
            elif "ws10m" in v:
                rec["ws10m_ms"] = round(float(v["ws10m"][iy, ix]), 3)
            if "msl" in v:
                rec["msl_hpa"] = round(float(v["msl"][iy, ix]) / 100.0, 2)
            if "tp" in v:
                # tp arrives as a 6-hour accumulation in metres.
                rec["precip_mm"] = round(float(v["tp"][iy, ix]) * 1000.0, 3)
            if "ssr" in v:
                rec["ssr_mj_m2"] = round(float(v["ssr"][iy, ix]) / 1e6, 3)
            if "tcw" in v:
                rec["tcw_kg_m2"] = round(float(v["tcw"][iy, ix]), 2)
            samples[site["id"]].append(rec)

    # Aggregate per day.
    out_sites = []
    for site in sites:
        by_day: dict[str, list[dict]] = {}
        for rec in samples[site["id"]]:
            by_day.setdefault(rec["date"] or "unknown", []).append(rec)
        days = []
        for day, recs in sorted(by_day.items()):
            t2m = [r["t2m_degc"] for r in recs if "t2m_degc" in r]
            ws = [r["ws10m_ms"] for r in recs if "ws10m_ms" in r]
            rh = [r["rh_pct"] for r in recs if "rh_pct" in r]
            pr = [r["precip_mm"] for r in recs if "precip_mm" in r]
            ssr = [r["ssr_mj_m2"] for r in recs if "ssr_mj_m2" in r]
            agg = {
                "date": day,
                "steps": len(recs),
                "t2m_max_degc": round(max(t2m), 2) if t2m else None,
                "t2m_min_degc": round(min(t2m), 2) if t2m else None,
                "t2m_mean_degc": round(sum(t2m) / len(t2m), 2) if t2m else None,
                "ws10m_max_ms": round(max(ws), 2) if ws else None,
                "ws10m_mean_ms": round(sum(ws) / len(ws), 2) if ws else None,
                "rh_mean_pct": round(sum(rh) / len(rh), 1) if rh else None,
                "precip_mm_day": round(sum(pr), 2) if pr else None,
                # Radiation is a per-6h accumulation, so the daily figure is a
                # sum, not a mean (same trap as precipitation).
                "ssr_mj_m2_day": round(sum(ssr), 2) if ssr else None,
            }
            fired = []
            if agg["t2m_max_degc"] is not None and agg["t2m_max_degc"] >= 35:
                fired.append({"id": "heat_stress", "rule": IMPACT_RULES["heat_stress"][0]})
            if agg["t2m_min_degc"] is not None and agg["t2m_min_degc"] <= 0:
                fired.append({"id": "freeze", "rule": IMPACT_RULES["freeze"][0]})
            if agg["ws10m_max_ms"] is not None and agg["ws10m_max_ms"] >= 10.8:
                fired.append({"id": "gale", "rule": IMPACT_RULES["gale"][0]})
            if agg["precip_mm_day"] is not None and agg["precip_mm_day"] >= 50:
                fired.append({"id": "heavy_rain", "rule": IMPACT_RULES["heavy_rain"][0]})
            if agg["rh_mean_pct"] is not None and agg["rh_mean_pct"] >= 85:
                fired.append({"id": "humid_stress", "rule": IMPACT_RULES["humid_stress"][0]})
            if agg["ssr_mj_m2_day"] is not None and agg["ssr_mj_m2_day"] < 5:
                fired.append({"id": "low_insolation", "rule": IMPACT_RULES["low_insolation"][0]})
            agg["impacts"] = fired
            days.append(agg)
        out_sites.append({
            "id": site["id"],
            "name": site.get("name", site["id"]),
            "country": site.get("country", ""),
            "lat": site["lat"],
            "lon": site["lon"],
            "days": days,
        })

    doc = {
        "schema": "freebird-weather-facts/1",
        "generated_from": str(args.run).replace(str(REPO_ROOT), "<repo>"),
        "source_model": steps[0]["source"],
        "init_time": steps[0]["init_time"],
        "step_hours": args.step_hours,
        "grid": grid,
        "units": {
            "t2m": "degC", "ws10m": "m/s", "precip": "mm/6h summed per day",
            "rh": "percent", "ssr": "MJ/m2 summed per day", "msl": "hPa",
        },
        "impact_rules": {k: {"rule": v[0], "why": v[1]} for k, v in IMPACT_RULES.items()},
        "sites": out_sites,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(doc, indent=2, ensure_ascii=False), encoding="utf-8")

    print(f"[slice] {len(out_sites)} sites x {len(steps)} steps -> {args.out}")
    for s in out_sites[:3]:
        for d in s["days"][:1]:
            print(f"  {s['name']:<12} {d['date']}  t2m {d['t2m_min_degc']}..{d['t2m_max_degc']} C  "
                  f"ws {d['ws10m_max_ms']} m/s  precip {d['precip_mm_day']} mm  "
                  f"impacts={[i['id'] for i in d['impacts']]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
