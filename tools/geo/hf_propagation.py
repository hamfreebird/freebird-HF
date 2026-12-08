#!/usr/bin/env python3
"""Compute HF circuit availability for the world's broadcast network.

This is the "propagation" half of the world's geographic data: for every
registered station, every destination polity and every UTC hour of the canonical
month, how well does that circuit actually work, and on which frequency.

The physics is not invented here. It comes from ``dvoacap``, a Python port of
VOACAP, which implements ITU-R P.533 (HF circuit performance) on top of the
ITU-R P.372 noise model and CCIR ionospheric maps. What this script adds is the
world's own inputs -- station power from ``11_stations.md``, frequencies from the
station registry, destinations from ``07_cities.md``, and the canonical March
solar flux (SFI 142) from ``01_geography.md``.

Two outputs, matching :mod:`tools.geo.build_vectors`:

* committed GeoJSON / JSON in ``assets/data/geo/`` -- what the game reads;
* layers appended to the local ``local_assets/geo/world.gpkg``.

    python tools/geo/hf_propagation.py [--hours 24] [--no-gpkg]
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import geopandas as gpd
import numpy as np
from pyproj import Geod
from shapely.geometry import LineString

from gazetteer import NATION_CAPITAL, load_cities, load_stations

REPO_ROOT = Path(__file__).resolve().parents[2]
OUT_SLIM = REPO_ROOT / "assets" / "data" / "geo"
OUT_FULL = REPO_ROOT / "local_assets" / "geo"

#: Canonical month and solar flux from ``01_geography.md`` §5.4: March SFI
#: averages 142, i.e. a sunspot number near 142 for the P.533 maps.
MONTH = 3
SSN = 142.0

#: A broadcast listener needs roughly 20 dB SNR in a 9 kHz AM channel to call
#: the signal usable; this is the threshold the service probability references.
REQUIRED_SNR_DB = 20.0
BANDWIDTH_HZ = 9000.0

DEG = np.pi / 180.0
GEOD = Geod(ellps="WGS84")


def log(msg: str) -> None:
    print(f"[hf] {msg}")


def great_circle(lat1: float, lon1: float, lat2: float, lon2: float, npts: int = 64) -> LineString:
    """Geodesic between two points, densified so it renders as an arc."""
    pts = GEOD.npts(lon1, lat1, lon2, lat2, npts)   # list of (lon, lat)
    return LineString([(lon1, lat1), *pts, (lon2, lat2)])


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--hours", type=int, default=24)
    ap.add_argument("--no-gpkg", action="store_true")
    ap.add_argument("--out-prefix", default="hf")
    args = ap.parse_args(argv)

    from dvoacap.prediction_engine import PredictionEngine
    from dvoacap.path_geometry import GeoPoint

    cities = load_cities()
    stations = load_stations()
    city_xy = {c.name: (c.lat, c.lon) for c in cities}

    # Destinations: one representative (the capital) per polity that has one.
    dests = []
    for nation, capital in NATION_CAPITAL.items():
        if capital in city_xy:
            lat, lon = city_xy[capital]
            dests.append({"nation": nation, "city": capital, "lat": lat, "lon": lon})
    dests.sort(key=lambda d: d["nation"])
    log(f"destinations: {len(dests)} capitals")

    engine = PredictionEngine()
    engine.params.ssn = SSN
    engine.params.month = MONTH
    engine.params.required_snr = REQUIRED_SNR_DB
    engine.params.bandwidth_hz = BANDWIDTH_HZ

    hours = [h for h in range(args.hours)]
    path_rows: list[dict] = []
    station_rows: list[dict] = []

    for si, st in enumerate(stations):
        host = next((c for c in st.cities if c in city_xy), None) or NATION_CAPITAL.get(st.nation)
        if host is None or host not in city_xy:
            log(f"skip {st.callsign}: no locatable city")
            continue
        tx_lat, tx_lon = city_xy[host]
        freqs_mhz = [f / 1000.0 for f in st.freqs_khz]
        if not freqs_mhz:
            continue

        engine.params.tx_location = GeoPoint(lat=tx_lat * DEG, lon=tx_lon * DEG)
        engine.params.tx_power = st.power_kw * 1000.0

        per_hour = []
        for h in hours:
            utc = h / 24.0
            row = {"hour": h, "dest": []}
            for d in dests:
                rx = GeoPoint(lat=d["lat"] * DEG, lon=d["lon"] * DEG)
                engine.predict(rx, utc_time=utc, frequencies=freqs_mhz)
                best = None
                for f, p in zip(engine.frequencies, engine.predictions):
                    snr = float(p.signal.snr_db)
                    prob = float(p.service_prob) * 100.0
                    if best is None or prob > best[2] or (prob == best[2] and snr > best[1]):
                        best = (f, snr, prob, int(p.hop_count))
                row["dest"].append({
                    "n": d["nation"], "f": round(best[0] * 1000.0),
                    "snr": round(best[1], 1), "p": round(best[2], 1), "h": best[3],
                })
            per_hour.append(row)

        # Best overall hour per destination -> the path layer's attributes.
        for di, d in enumerate(dests):
            best_h = max(per_hour, key=lambda r: r["dest"][di]["p"])
            b = best_h["dest"][di]
            dist = GEOD.inv(tx_lon, tx_lat, d["lon"], d["lat"])[2] / 1000.0
            bearing = GEOD.inv(tx_lon, tx_lat, d["lon"], d["lat"])[0] % 360.0
            path_rows.append({
                "callsign": st.callsign, "station": st.name, "tx_city": host,
                "power_kw": st.power_kw, "dest_nation": d["nation"], "dest_city": d["city"],
                "distance_km": round(dist, 1), "bearing_deg": round(bearing, 1),
                "best_utc": best_h["hour"], "best_khz": b["f"],
                "best_snr_db": b["snr"], "best_prob_pct": b["p"], "hops": b["h"],
                "geometry": great_circle(tx_lat, tx_lon, d["lat"], d["lon"]),
            })

        station_rows.append({
            "callsign": st.callsign, "name": st.name, "nation": st.nation,
            "tx_city": host, "lat": round(tx_lat, 3), "lon": round(tx_lon, 3),
            "power_kw": st.power_kw, "freqs_khz": [int(f) for f in st.freqs_khz],
            "hours": per_hour,
        })
        if (si + 1) % 8 == 0:
            log(f"  {si + 1}/{len(stations)} stations done")

    paths = gpd.GeoDataFrame(path_rows, crs=4326)
    log(f"paths: {len(paths)} circuits")

    usable = paths[paths["best_prob_pct"] >= 50.0]
    log(f"circuits with >=50% service probability at their best hour: {len(usable)}")
    by_dist = paths.assign(bucket=(paths["distance_km"] // 2000) * 2000)
    for bucket, grp in by_dist.groupby("bucket"):
        log(f"  {int(bucket):>6d}-{int(bucket) + 2000:<6d} km: n={len(grp):4d} "
            f"median best prob {grp['best_prob_pct'].median():5.1f}%")

    doc = {
        "schema": "freebird-hf-availability/1",
        "model": {
            "engine": "dvoacap (VOACAP port, ITU-R P.533 + P.372)",
            "month": MONTH, "ssn": SSN,
            "required_snr_db": REQUIRED_SNR_DB, "bandwidth_hz": BANDWIDTH_HZ,
            "note": "prob is the modelled probability of exceeding required_snr_db; "
                    "freq is the station's own frequency that maximises it",
        },
        "destinations": dests,
        "stations": station_rows,
    }
    OUT_SLIM.mkdir(parents=True, exist_ok=True)
    av_path = OUT_SLIM / f"{args.out_prefix}_availability.json"
    av_path.write_text(json.dumps(doc, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    log(f"wrote {av_path.name}: {av_path.stat().st_size / 1e6:.2f} MB")

    geo_path = OUT_SLIM / f"{args.out_prefix}_paths.geojson"
    paths.to_file(geo_path, driver="GeoJSON")
    log(f"wrote {geo_path.name}: {len(paths)} features, {geo_path.stat().st_size / 1e6:.2f} MB")

    if not args.no_gpkg:
        gpkg = OUT_FULL / "world.gpkg"
        if gpkg.exists():
            paths.to_file(gpkg, layer="hf_paths", driver="GPKG")
            log("  appended gpkg layer hf_paths")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
