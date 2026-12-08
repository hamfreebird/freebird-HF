#!/usr/bin/env python3
"""Render the world's vector layers with PyQGIS, offscreen, to a PNG.

Run with QGIS's own interpreter:

    "H:\\Program Files\\QGIS 3.40.9\\bin\\python-qgis-ltr.bat" tools/geo/qgis_map.py \\
        --gpkg local_assets/geo/world.gpkg --out docs/verification/world_map.png --json

This is the same stack ``tools/wx/qgis_render.py`` proves for rasters, applied to
vector data: GDAL/OGR providers, categorised and graduated styling, and the
parallel renderer. The image is the check that the vectors are where the world
bible says they are.
"""

from __future__ import annotations

import argparse
import json
import os
import sys

NATION_COLOURS = [
    "#c94f4f", "#4f7fc9", "#4fc98a", "#c9a14f", "#8a4fc9", "#4fc9c9",
    "#c94fa1", "#7fc94f", "#c97f4f", "#5f6b7a", "#9aa7b5",
]


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--gpkg", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--width", type=int, default=2000)
    ap.add_argument("--height", type=int, default=1000)
    ap.add_argument("--mode", choices=["network", "climate"], default="network")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)

    prefix = os.environ.get("QGIS_PREFIX_PATH") or os.path.dirname(os.path.dirname(sys.executable))
    from qgis.core import (  # noqa: E402
        Qgis, QgsApplication, QgsCoordinateReferenceSystem, QgsCategorizedSymbolRenderer,
        QgsColorRampShader, QgsFillSymbol, QgsGraduatedSymbolRenderer, QgsLineSymbol,
        QgsMapRendererParallelJob, QgsMapSettings, QgsMarkerSymbol, QgsProject,
        QgsRendererCategory, QgsRendererRange, QgsSingleSymbolRenderer, QgsSymbol, QgsVectorLayer,
    )
    from qgis.PyQt.QtCore import QT_VERSION_STR, QSize  # noqa: E402
    from qgis.PyQt.QtGui import QColor  # noqa: E402

    QgsApplication.setPrefixPath(prefix, True)
    app = QgsApplication([], False)
    app.initQgis()
    try:
        layers = []

        def add(name: str, label: str):
            lyr = QgsVectorLayer(f"{args.gpkg}|layername={name}", label, "ogr")
            if not lyr.isValid():
                raise SystemExit(f"layer did not load: {name}")
            return lyr

        # nations -- categorised so neighbouring polities are distinguishable
        nations = add("nations", "nations")
        cats = []
        for i, short in enumerate(nations.uniqueValues(nations.fields().indexOf("short"))):
            sym = QgsFillSymbol.createSimple({
                "color": NATION_COLOURS[i % len(NATION_COLOURS)],
                "outline_color": "#30343a", "outline_width": "0.15",
                "style": "solid",
            })
            sym.setOpacity(0.55)
            cats.append(QgsRendererCategory(short, sym, str(short)))
        nations.setRenderer(QgsCategorizedSymbolRenderer("short", cats))

        # land outline for context, under everything
        try:
            coast = add("coastline", "coastline")
            coast.setRenderer(QgsSingleSymbolRenderer(QgsLineSymbol.createSimple({"color": "#6b7280", "width": "0.10"})))
            layers.append(coast)
        except SystemExit:
            pass

        layers.append(nations)

        if args.mode == "climate":
            climate = add("climate", "climate")
            palette = {
                "热带雨林": "#1b7f3b", "热带季风": "#4fa84f", "干旱/沙漠": "#d8c07a",
                "地中海式": "#b7a34a", "亚热带季风": "#7fb069", "温带海洋性": "#5b9bd5",
                "温带大陆性": "#9aa7b5", "亚寒带/极地": "#dfe7ee",
            }
            ccats = []
            for name in climate.uniqueValues(climate.fields().indexOf("name")):
                sym = QgsFillSymbol.createSimple({
                    "color": palette.get(str(name), "#888888"),
                    "outline_color": "#30343a", "outline_width": "0.05", "style": "solid",
                })
                sym.setOpacity(0.85)
                ccats.append(QgsRendererCategory(name, sym, str(name)))
            climate.setRenderer(QgsCategorizedSymbolRenderer("name", ccats))
            layers.append(climate)

        # hf paths -- graduated by modelled service probability
        paths = add("hf_paths", "hf paths")
        lo, hi = 0.0, 100.0
        bands = [(0, 20), (20, 40), (40, 60), (60, 80), (80, 101)]
        colours = ["#8b1a1a", "#b5651d", "#b8a13a", "#4f8a3f", "#2f6b2f"]
        rngs = []
        for (a, b), c in zip(bands, colours):
            sym = QgsLineSymbol.createSimple({"color": c, "width": "0.35", "capstyle": "round"})
            sym.setOpacity(0.75)
            rngs.append(QgsRendererRange(a, b, sym, f"{a}-{b}%"))
        paths.setRenderer(QgsGraduatedSymbolRenderer("best_prob_pct", rngs))
        if args.mode == "network":
            layers.append(paths)

        # cities and stations
        cities = add("cities", "cities")
        cities.setRenderer(QgsSingleSymbolRenderer(QgsMarkerSymbol.createSimple(
            {"name": "circle", "color": "#f2f2f2", "outline_color": "#111111",
             "outline_width": "0.25", "size": "2.2"})))
        layers.append(cities)

        stations = add("stations", "stations")
        stations.setRenderer(QgsSingleSymbolRenderer(QgsMarkerSymbol.createSimple(
            {"name": "triangle", "color": "#ffd166", "outline_color": "#111111",
             "outline_width": "0.25", "size": "2.6"})))
        layers.append(stations)

        chokepoints = add("chokepoints", "chokepoints")
        chokepoints.setRenderer(QgsSingleSymbolRenderer(QgsMarkerSymbol.createSimple(
            {"name": "square", "color": "#c62828", "outline_color": "#ffffff",
             "outline_width": "0.2", "size": "2.8"})))
        layers.append(chokepoints)

        settings = QgsMapSettings()
        settings.setLayers(layers)
        settings.setOutputSize(QSize(args.width, args.height))
        settings.setDestinationCrs(QgsCoordinateReferenceSystem("EPSG:4326"))
        settings.setExtent(nations.extent())
        settings.setBackgroundColor(QColor(12, 16, 22))
        settings.setFlag(QgsMapSettings.Antialiasing, True)

        job = QgsMapRendererParallelJob(settings)
        job.start()
        job.waitForFinished()
        img = job.renderedImage()
        if not img.save(args.out, "PNG"):
            raise SystemExit(f"failed to write {args.out}")

        report = {
            "ok": True, "png": args.out, "png_bytes": os.path.getsize(args.out),
            "size": [args.width, args.height], "layers": [l.name() for l in layers],
            "qgis": Qgis.QGIS_VERSION.split("-")[0], "qt": QT_VERSION_STR,
            "extent": [nations.extent().xMinimum(), nations.extent().yMinimum(),
                       nations.extent().xMaximum(), nations.extent().yMaximum()],
        }
        print(json.dumps(report) if args.json else json.dumps(report, indent=2))
        sys.stdout.flush()
        sys.stderr.flush()
        # Qt teardown corrupts the heap in GUI-disabled mode on this build; the
        # render and the file are already done, so exit without it.
        os._exit(0)
    finally:
        pass


if __name__ == "__main__":
    raise SystemExit(main())
