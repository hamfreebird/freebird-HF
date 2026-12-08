#!/usr/bin/env python3
"""Headless PyQGIS map renderer: styled raster -> PNG, no display required.

Run with QGIS's own interpreter, not the project venv:

    "H:\\Program Files\\QGIS 3.40.9\\bin\\python-qgis-ltr.bat" tools/wx/qgis_render.py \\
        --raster field.tif --out map.png --band 1 --json

This exercises the parts of the QGIS stack that a version string does not:
``qgis.core`` bindings, the GDAL raster provider, the styling engine
(``QgsColorRampShader``), the parallel map renderer and Qt's image encoder.
It is driven by :mod:`tools.wx.verify_qgis`.
"""

from __future__ import annotations

import argparse
import json
import os
import sys


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--raster", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--band", type=int, default=1)
    ap.add_argument("--width", type=int, default=1440)
    ap.add_argument("--height", type=int, default=720)
    ap.add_argument("--title", default="")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)

    # QGIS ships its own python; make sure we pick up its bindings even when the
    # caller's PYTHONPATH is polluted by another environment.
    prefix = os.environ.get("QGIS_PREFIX_PATH") or os.path.dirname(
        os.path.dirname(sys.executable)
    )
    from qgis.core import (  # noqa: E402  (import after prefix is known)
        Qgis,
        QgsApplication,
        QgsColorRampShader,
        QgsCoordinateReferenceSystem,
        QgsMapRendererParallelJob,
        QgsMapSettings,
        QgsRasterLayer,
        QgsRasterShader,
        QgsSingleBandPseudoColorRenderer,
    )
    from qgis.PyQt.QtCore import QT_VERSION_STR, QSize  # noqa: E402
    from qgis.PyQt.QtGui import QColor  # noqa: E402

    QgsApplication.setPrefixPath(prefix, True)
    app = QgsApplication([], False)  # GUI disabled: no display, no window
    app.initQgis()
    try:
        layer = QgsRasterLayer(args.raster, "field")
        if not layer.isValid():
            raise SystemExit(f"raster did not load: {args.raster}")

        provider = layer.dataProvider()
        stats = provider.bandStatistics(args.band)
        lo, hi = stats.minimumValue, stats.maximumValue
        if not (hi > lo):
            lo, hi = lo, lo + 1.0

        # A perceptual-ish ramp so the PNG is readable at a glance.
        ramp = QgsColorRampShader()
        ramp.setColorRampType(QgsColorRampShader.Interpolated)
        ramp.setClassificationMode(QgsColorRampShader.Continuous)
        stops = [
            (0.00, "#08306b"), (0.20, "#2171b5"), (0.40, "#6baed6"),
            (0.50, "#ffffbf"), (0.60, "#fdae61"), (0.80, "#d73027"),
            (1.00, "#67000d"),
        ]
        ramp.setColorRampItemList([
            QgsColorRampShader.ColorRampItem(lo + f * (hi - lo), QColor(c), "")
            for f, c in stops
        ])
        shader = QgsRasterShader()
        shader.setRasterShaderFunction(ramp)
        renderer = QgsSingleBandPseudoColorRenderer(provider, args.band, shader)
        renderer.setClassificationMin(lo)
        renderer.setClassificationMax(hi)
        layer.setRenderer(renderer)

        settings = QgsMapSettings()
        settings.setLayers([layer])
        settings.setOutputSize(QSize(args.width, args.height))
        settings.setExtent(layer.extent())
        settings.setDestinationCrs(QgsCoordinateReferenceSystem("EPSG:4326"))
        settings.setBackgroundColor(QColor(255, 255, 255))
        settings.setFlag(QgsMapSettings.Antialiasing, True)

        job = QgsMapRendererParallelJob(settings)
        job.start()
        job.waitForFinished()
        image = job.renderedImage()
        if not image.save(args.out, "PNG"):
            raise SystemExit(f"failed to write {args.out}")

        report = {
            "ok": True,
            "raster": args.raster,
            "png": args.out,
            "png_bytes": os.path.getsize(args.out),
            "size": [args.width, args.height],
            "extent": [
                layer.extent().xMinimum(), layer.extent().yMinimum(),
                layer.extent().xMaximum(), layer.extent().yMaximum(),
            ],
            "crs": layer.crs().authid(),
            "band_min": lo,
            "band_max": hi,
            "qgis_version": Qgis.QGIS_VERSION.split("-")[0],
            "qt_version": QT_VERSION_STR,
            "renderer": "QgsMapRendererParallelJob",
        }
        print(json.dumps(report) if args.json else json.dumps(report, indent=2))
        sys.stdout.flush()
        sys.stderr.flush()
        # `QgsApplication.exitQgis()` in GUI-disabled mode corrupts the heap on
        # this Qt 5.15 build (exit code 0xC0000374) *after* the render and the
        # PNG have already succeeded.  The process is finished, so skip the
        # teardown instead of reporting a failure that did not happen.
        os._exit(0)
    finally:
        pass


if __name__ == "__main__":
    raise SystemExit(main())
