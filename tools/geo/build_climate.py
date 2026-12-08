#!/usr/bin/env python3
"""Build a real climate-zone layer, vectorised through the local GIS toolchain.

The world bible (``01_geography.md`` §5.1) names eight climate zones and says
where they are. Rather than drawing those boxes by hand -- which would be
invented geography -- this classifies the real surface with the **Köppen-Geiger**
map shipped by ``kgcpy`` (Rubel et al. 2016, 100 arc-second resolution), groups
the 30 Köppen classes into the bible's eight, and then vectorises the result
with GDAL:

    ASCII grid  ->  gdal_translate  ->  qgis_process gdal:polygonize
                ->  qgis_process gdal:dissolve  ->  GeoPackage

That keeps the geometry derived from data and the toolchain doing the raster ->
vector conversion, which is what QGIS is for.

    python tools/geo/build_climate.py [--res 0.5]
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

import geopandas as gpd
import numpy as np
from shapely.ops import unary_union

# The console on this host defaults to GBK; several Köppen class names carry
# non-GBK characters (Köppen, Ocean), so pin the stream to UTF-8.
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

REPO_ROOT = Path(__file__).resolve().parents[2]
OUT_FULL = REPO_ROOT / "local_assets" / "geo"
OUT_SLIM = REPO_ROOT / "assets" / "data" / "geo"
QGIS = Path(r"H:\Program Files\QGIS 3.40.9\bin")

#: Köppen class -> the world bible's eight zones. Covers every A/B/C/D/E class.
CLIMATE_GROUPS: list[tuple[int, str, str, tuple[str, ...]]] = [
    (1, "tropical_rainforest", "热带雨林", ("Af", "Am")),
    (2, "tropical_monsoon", "热带季风", ("Aw", "As")),
    (3, "arid", "干旱/沙漠", ("BWh", "BWk", "BSh", "BSk")),
    (4, "mediterranean", "地中海式", ("Csa", "Csb", "Csc")),
    (5, "subtropical_monsoon", "亚热带季风", ("Cfa", "Cwa", "Cwb")),
    (6, "temperate_oceanic", "温带海洋性", ("Cfb", "Cfc")),
    (7, "temperate_continental", "温带大陆性",
     ("Dfa", "Dfb", "Dsa", "Dsb", "Dwa", "Dwb")),
    (8, "subarctic_polar", "亚寒带/极地",
     ("Dfc", "Dfd", "Dsc", "Dsd", "Dwc", "Dwd", "ET", "EF")),
]


def log(msg: str) -> None:
    print(f"[climate] {msg}")


def koppen_grid(res: float) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Sample the packaged Köppen map onto a regular lat/lon grid."""
    import kgcpy
    from PIL import Image

    img = np.array(Image.open(kgcpy.img.fp)) if hasattr(kgcpy.img, "fp") else np.array(kgcpy.img)
    rows, cols = img.shape
    zone_to_kg = dict(zip(kgcpy.kg_zoneNum_df["zoneNum"], kgcpy.kg_zoneNum_df["kg_zone"]))
    kg_to_code = {}
    for code, _, _, classes in CLIMATE_GROUPS:
        for k in classes:
            kg_to_code[k] = code

    n_lon = int(round(360 / res))
    n_lat = int(round(180 / res))
    lons = -180 + (np.arange(n_lon) + 0.5) * res
    lats = 90 - (np.arange(n_lat) + 0.5) * res

    x = np.clip(np.round((lons + 180) * cols / 360 - 0.5).astype(int), 0, cols - 1)
    y = np.clip(np.round(-(lats - 90) * rows / 180 - 0.5).astype(int), 0, rows - 1)
    zones = img[np.ix_(y, x)]

    flat = zones.ravel()
    out = np.zeros(flat.shape, dtype=np.uint8)
    cache: dict[int, int] = {}
    unmapped: set[str] = set()
    for i, z in enumerate(flat):
        c = cache.get(int(z))
        if c is None:
            kg = zone_to_kg.get(int(z), "")
            c = kg_to_code.get(kg, 0)
            cache[int(z)] = c
            if c == 0:
                unmapped.add(kg)
        out[i] = c
    grid = out.reshape(zones.shape)
    if unmapped:
        log(f"WARNING: unmapped Köppen classes (left as 0): {sorted(unmapped)}")
    log(f"sampled {res}° grid: {grid.shape[1]}x{grid.shape[0]}, "
        f"{int((grid > 0).sum())} classified cells of {grid.size}")
    return grid, lats, lons


def write_ascii(grid: np.ndarray, res: float, path: Path) -> None:
    nrows, ncols = grid.shape
    with open(path, "w", encoding="ascii", newline="\n") as fh:
        fh.write(f"ncols {ncols}\nnrows {nrows}\n")
        fh.write(f"xllcorner -180\nyllcorner -90\ncellsize {res}\n")
        fh.write("NODATA_value 0\n")
        np.savetxt(fh, grid, fmt="%d")


def run(cmd: list[str], label: str) -> None:
    log(f"{label}: {' '.join(str(c) for c in cmd[1:4])} ...")
    p = subprocess.run(cmd, capture_output=True, text=True, errors="replace")
    if p.returncode != 0:
        raise SystemExit(f"{label} failed ({p.returncode}):\n{p.stderr[-1500:]}")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--res", type=float, default=0.5)
    ap.add_argument("--no-slim", action="store_true")
    args = ap.parse_args(argv)

    work = Path(tempfile.mkdtemp(prefix="fb_climate_"))
    grid, lats, lons = koppen_grid(args.res)
    asc = work / "climate.asc"
    write_ascii(grid, args.res, asc)

    tif = work / "climate.tif"
    run([str(QGIS / "gdal_translate.exe"), "-q", "-of", "GTiff", "-ot", "Byte",
         "-a_srs", "EPSG:4326", str(asc), str(tif)], "gdal_translate")

    raw = work / "climate_raw.gpkg"
    run([str(QGIS / "qgis_process-qgis-ltr.bat"), "run", "gdal:polygonize",
         f"--INPUT={tif}", "--BAND=1", "--FIELD=clim", f"--OUTPUT={raw}"], "gdal:polygonize")

    # Dissolve in geopandas rather than gdal:dissolve: the QGIS algorithm exits 0
    # on this input but leaves a zero-feature GeoPackage behind, and this step is
    # a one-line group-by anyway.
    g = gpd.read_file(raw)
    log(f"polygonized: {len(g)} features")
    g = g.dissolve(by="clim", as_index=False)
    log(f"dissolved: {len(g)} climate classes")
    code_meta = {c: (slug, name) for c, slug, name, _ in CLIMATE_GROUPS}
    g = g[g["clim"].isin(code_meta)]
    g["zone"] = g["clim"].map(lambda c: code_meta[int(c)][0])
    g["name"] = g["clim"].map(lambda c: code_meta[int(c)][1])

    # Clip to land: the bible's zones describe where people live.
    gpkg = OUT_FULL / "world.gpkg"
    land = gpd.read_file(gpkg, layer="land")
    land_union = unary_union(land.geometry.values)
    g["geometry"] = g.geometry.intersection(land_union)
    g = g[~g.geometry.is_empty].explode(index_parts=False).reset_index(drop=True)
    log(f"clipped to land: {len(g)} features")

    g["area_mkm2"] = (g.to_crs(6933).area / 1e12).round(3)
    totals = g.groupby(["zone", "name"])["area_mkm2"].sum().sort_values(ascending=False)
    for (zone, name), area in totals.items():
        log(f"  {name:<10} {area:9.1f} M km2")

    out = g[["clim", "zone", "name", "area_mkm2", "geometry"]]
    out.to_file(gpkg, layer="climate", driver="GPKG")
    log(f"appended gpkg layer climate: {len(out)} features")

    if not args.no_slim:
        slim = out.copy()
        slim["geometry"] = slim.geometry.simplify(0.05, preserve_topology=True)
        path = OUT_SLIM / "world_climate.geojson"
        slim.to_file(path, driver="GeoJSON")
        log(f"wrote {path.name}: {len(slim)} features, {path.stat().st_size / 1e6:.2f} MB")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
