#!/usr/bin/env python3
"""Build the world's geographic vector data from Natural Earth + the world bible.

Two outputs, deliberately different:

* ``local_assets/geo/world.gpkg`` -- the full GeoPackage, every layer, full
  1:50m geometry. Local only: the repo guard caps tracked files at 2 MB.
* ``assets/data/geo/*.geojson`` -- committed, simplified per-topic slices small
  enough to track, which is what the game and CI actually read.

Geometry is real Earth because the world bible's own coordinates are real
(津渡 31.2N/121.5E is Shanghai); only the names are the world's. Every name and
figure comes from ``assets/world/`` through :mod:`tools.geo.gazetteer`.

    python tools/geo/build_vectors.py [--tolerance 0.02] [--no-slim]
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import geopandas as gpd
import pandas as pd
from shapely.geometry import Point

from gazetteer import (CHOKEPOINTS, LAKE_MAP, NATION_BY_ID, NATION_CAPITAL,
                       NATIONS, PEAKS, RIVER_MAP, load_cities, load_stations,
                       nation_for)

REPO_ROOT = Path(__file__).resolve().parents[2]
NE = REPO_ROOT / "local_assets" / "ne"
OUT_FULL = REPO_ROOT / "local_assets" / "geo"
OUT_SLIM = REPO_ROOT / "assets" / "data" / "geo"

SHP = {
    "land": NE / "ne_50m_land" / "ne_50m_land.shp",
    "coastline": NE / "ne_50m_coastline" / "ne_50m_coastline.shp",
    "rivers": NE / "ne_50m_rivers" / "ne_50m_rivers_lake_centerlines.shp",
    "lakes": NE / "ne_50m_lakes" / "ne_50m_lakes.shp",
    "admin0": NE / "ne_50m_admin0" / "ne_50m_admin_0_countries.shp",
}


def log(msg: str) -> None:
    print(f"[geo] {msg}")


def load_natural_earth() -> dict[str, gpd.GeoDataFrame]:
    out = {}
    for key, path in SHP.items():
        if not path.exists():
            raise SystemExit(f"missing {path}; run the Natural Earth download first")
        g = gpd.read_file(path)
        if g.crs is None:
            g = g.set_crs(4326)
        out[key] = g
        log(f"loaded {key}: {len(g)} features")
    return out


# --------------------------------------------------------------------------- #
def build_nations(ne: dict) -> gpd.GeoDataFrame:
    admin = ne["admin0"]
    admin = admin.copy()
    admin["nation_id"] = [
        nation_for(a, c, s)
        for a, c, s in zip(admin["ADMIN"], admin["CONTINENT"], admin["SUBREGION"])
    ]
    unknown = set(admin["nation_id"]) - set(NATION_BY_ID)
    if unknown:
        raise SystemExit(f"unmapped nation ids: {unknown}")

    dissolved = admin.dissolve(by="nation_id", as_index=False)[["nation_id", "geometry"]]
    rows = []
    for _, r in dissolved.iterrows():
        meta = NATION_BY_ID[r["nation_id"]]
        rows.append({
            "nation_id": r["nation_id"],
            "name": meta["name"],
            "short": meta["short"],
            "pop_m": meta["pop_m"],
            "geometry": r["geometry"],
        })
    g = gpd.GeoDataFrame(rows, crs=4326)
    covered = set(admin["nation_id"])
    missing = set(NATION_BY_ID) - covered
    if missing:
        log(f"WARNING: no polygon for {sorted(missing)}")
    log(f"nations: {len(g)} polities, {g['nation_id'].nunique()} ids, "
        f"area={g.to_crs(6933).area.sum() / 1e12:.1f} M km2")
    return g


def build_cities() -> gpd.GeoDataFrame:
    cities = load_cities()
    rows = [{
        "city": c.name, "nation": c.nation, "tz": c.tz,
        "pop_wan": c.population_wan, "index": c.index, "blurb": c.blurb,
        "geometry": Point(c.lon, c.lat),
    } for c in cities]
    g = gpd.GeoDataFrame(rows, crs=4326)
    log(f"cities: {len(g)}")
    return g


def build_stations(cities: gpd.GeoDataFrame) -> gpd.GeoDataFrame:
    stations = load_stations()
    by_name = {r["city"]: (r.geometry.y, r.geometry.x) for _, r in cities.iterrows()}
    rows = []
    for s in stations:
        host = next((c for c in s.cities if c in by_name), None)
        if host is None:
            # National networks (e.g. FB-108 "东华/全国") have no single city;
            # place them at their country's capital rather than dropping them.
            host = NATION_CAPITAL.get(s.nation)
            if host in by_name:
                log(f"  station {s.callsign} has no city; placed at capital {host}")
        if host is None or host not in by_name:
            log(f"WARNING: station {s.callsign} has no known city {s.cities}")
            continue
        lat, lon = by_name[host]
        rows.append({
            "callsign": s.callsign, "name": s.name, "nation": s.nation,
            "host_city": host, "power_kw": s.power_kw,
            "freqs_khz": ",".join(f"{f:.0f}" for f in s.freqs_khz),
            "languages": s.languages, "utc_slots": s.utc_slots, "focus": s.focus,
            "geometry": Point(lon, lat),
        })
    g = gpd.GeoDataFrame(rows, crs=4326)
    log(f"stations: {len(g)}")
    return g


def _match_lines(ne: dict, key: str, world_name: str, real_name: str) -> gpd.GeoDataFrame | None:
    g = ne[key]
    if "name" not in g.columns:
        return None
    hit = g[g["name"].fillna("") == real_name]
    if hit.empty:
        hit = g[g["name"].fillna("").str.contains(real_name, case=False, regex=False)]
    if hit.empty:
        return None
    hit = hit.copy()
    hit["world_name"] = world_name
    hit["real_name"] = real_name
    return hit[["world_name", "real_name", "geometry"]]


def build_hydro(ne: dict) -> tuple[gpd.GeoDataFrame, gpd.GeoDataFrame]:
    rivers, lakes = [], []
    for world_name, real in RIVER_MAP.items():
        hit = _match_lines(ne, "rivers", world_name, real)
        if hit is None:
            log(f"WARNING: river {world_name} <- {real} not found")
            continue
        rivers.append(hit)
    for world_name, real in LAKE_MAP.items():
        hit = _match_lines(ne, "lakes", world_name, real)
        if hit is None:
            log(f"WARNING: lake {world_name} <- {real} not found")
            continue
        lakes.append(hit)
    r = gpd.GeoDataFrame(pd.concat(rivers, ignore_index=True), crs=4326) if rivers else gpd.GeoDataFrame(columns=["world_name", "real_name", "geometry"], crs=4326)
    l = gpd.GeoDataFrame(pd.concat(lakes, ignore_index=True), crs=4326) if lakes else gpd.GeoDataFrame(columns=["world_name", "real_name", "geometry"], crs=4326)
    log(f"hydro: {len(r)} river segments, {len(l)} lake polygons")
    return r, l


def build_peaks() -> gpd.GeoDataFrame:
    rows = [{
        "feature": name, "kind": kind, "elev_m": elev, "note": note,
        "geometry": Point(lon, lat),
    } for name, kind, lat, lon, elev, note in PEAKS]
    g = gpd.GeoDataFrame(rows, crs=4326)
    log(f"relief: {len(g)} named features")
    return g


def build_chokepoints() -> gpd.GeoDataFrame:
    rows = [{
        "feature": name, "kind": kind, "width_km": width, "note": note,
        "geometry": Point(lon, lat),
    } for name, kind, lat, lon, width, note in CHOKEPOINTS]
    g = gpd.GeoDataFrame(rows, crs=4326)
    log(f"chokepoints: {len(g)}")
    return g


# --------------------------------------------------------------------------- #
def write_full(layers: dict[str, gpd.GeoDataFrame]) -> Path:
    OUT_FULL.mkdir(parents=True, exist_ok=True)
    gpkg = OUT_FULL / "world.gpkg"
    if gpkg.exists():
        gpkg.unlink()
    for name, g in layers.items():
        g.to_file(gpkg, layer=name, driver="GPKG")
        log(f"  gpkg layer {name}: {len(g)}")
    log(f"wrote {gpkg} ({gpkg.stat().st_size / 1e6:.1f} MB)")
    return gpkg


def write_slim(layers: dict[str, gpd.GeoDataFrame], tolerance: float) -> None:
    OUT_SLIM.mkdir(parents=True, exist_ok=True)
    groups = {
        "world_nations": ["nations"],
        "world_land": ["land"],
        "world_coastline": ["coastline"],
        "world_cities": ["cities", "stations"],
        "world_hydro": ["rivers", "lakes"],
        "world_relief": ["peaks", "chokepoints"],
    }
    for fname, keys in groups.items():
        parts = []
        for k in keys:
            g = layers[k].copy()
            if g.empty:
                continue
            geom_types = set(g.geom_type)
            if not geom_types <= {"Point", "MultiPoint"}:
                g["geometry"] = g.geometry.simplify(tolerance, preserve_topology=True)
            g["layer"] = k
            parts.append(g)
        if not parts:
            continue
        merged = gpd.GeoDataFrame(pd.concat(parts, ignore_index=True), crs=4326)
        path = OUT_SLIM / f"{fname}.geojson"
        merged.to_file(path, driver="GeoJSON")
        size_mb = path.stat().st_size / 1e6
        log(f"  slim {path.name}: {len(merged)} features, {size_mb:.2f} MB")
        if size_mb > 1.8:
            log(f"  WARNING: {path.name} is close to the 2 MB tracked-file limit")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tolerance", type=float, default=0.02, help="simplify tolerance in degrees")
    ap.add_argument("--no-slim", action="store_true")
    args = ap.parse_args(argv)

    ne = load_natural_earth()
    cities = build_cities()
    layers = {
        "nations": build_nations(ne),
        "land": ne["land"][["geometry"]],
        "coastline": ne["coastline"][["geometry"]],
        "cities": cities,
        "stations": build_stations(cities),
        "peaks": build_peaks(),
        "chokepoints": build_chokepoints(),
    }
    rivers, lakes = build_hydro(ne)
    layers["rivers"] = rivers
    layers["lakes"] = lakes

    write_full(layers)
    if not args.no_slim:
        write_slim(layers, args.tolerance)

    # A tiny manifest so later steps (and the docs) can cite exact counts.
    manifest = {
        layer: {"features": int(len(g)), "geom": sorted(set(g.geom_type))}
        for layer, g in layers.items()
    }
    (OUT_FULL / "layers.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    log("manifest: " + ", ".join(f"{k}={v['features']}" for k, v in manifest.items()))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
