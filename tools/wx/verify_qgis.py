#!/usr/bin/env python3
"""Verify that the QGIS toolchain actually works on this machine.

Installed-but-broken is the normal failure mode for a GIS stack (missing
projections database, Qt plugin mismatch, GDAL Python bindings built against a
different GDAL, a processing provider that never loads).  Version strings prove
none of it, so this script drives the real pipeline end to end:

1. report every component version (QGIS, Qt, Python, GDAL/OGR, PROJ);
2. export one real forecast field to an ESRI ASCII grid and let GDAL warp it
   into a georeferenced GeoTIFF;
3. run the QGIS *processing* engine headlessly and check the statistics it
   reports match the ones we computed in numpy -- a data-path check, not a
   "the command exited 0" check;
4. render a styled PNG through PyQGIS offscreen;
5. optionally launch the GUI and confirm a real window appears.

The result is a machine-checked JSON report plus the PNG, committed under
``docs/verification/`` so the claim in the docs is reproducible.

Run with the project venv (it only needs xarray/numpy to read the field):

    python tools/wx/verify_qgis.py --field local_assets/wx_runs/fuxi/001.nc \\
        --var t2m --report docs/verification/qgis_verify.json
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

import numpy as np

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_QGIS = Path(r"H:\Program Files\QGIS 3.40.9")
OUT_DIR = REPO_ROOT / "docs" / "verification"


# --------------------------------------------------------------------------- #
# helpers
# --------------------------------------------------------------------------- #
def find_qgis(explicit: str | None) -> Path:
    if explicit:
        p = Path(explicit)
        if (p / "bin" / "qgis-ltr-bin.exe").exists():
            return p
        raise SystemExit(f"not a QGIS install: {p}")
    env = os.environ.get("QGIS_PREFIX_PATH")
    if env and (Path(env) / "bin").exists():
        return Path(env)
    for cand in [
        DEFAULT_QGIS,
        Path(r"C:\Program Files\QGIS 3.40.9"),
        Path(r"C:\Program Files\QGIS 3.34.0"),
    ]:
        if (cand / "bin" / "qgis-ltr-bin.exe").exists():
            return cand
    raise SystemExit("QGIS not found; pass --qgis <install dir>")


def run(cmd: list[str], timeout: int = 180, env: dict | None = None) -> dict:
    """Run a command and record argv, exit code, and both output streams."""
    t0 = time.perf_counter()
    try:
        p = subprocess.run(
            cmd, capture_output=True, text=True, timeout=timeout,
            env={**os.environ, **(env or {})}, errors="replace",
        )
        rc, out, err = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        rc, out, err = 124, "", "timeout"
    return {
        "argv": cmd,
        "exit": rc,
        "seconds": round(time.perf_counter() - t0, 2),
        "stdout": out.strip(),
        "stderr": err.strip()[-2000:],
    }


def first_line(text: str) -> str:
    for line in text.splitlines():
        if line.strip():
            return line.strip()
    return ""


def _sanitize(obj):
    """Replace machine-specific absolute paths before the report is committed.

    ``tools/check_repo_assets.py`` rejects personal absolute paths in tracked
    docs, and there is no reason for the repo to record where this checkout
    lives anyway.
    """
    root = str(REPO_ROOT)
    home = str(Path.home())
    if isinstance(obj, str):
        return obj.replace(root, "<repo>").replace(home, "<home>")
    if isinstance(obj, list):
        return [_sanitize(v) for v in obj]
    if isinstance(obj, dict):
        return {k: _sanitize(v) for k, v in obj.items()}
    return obj


def write_ascii_grid(values: np.ndarray, lats: np.ndarray, lons: np.ndarray, path: Path) -> dict:
    """Write a regular lat/lon field as an ESRI ASCII grid.

    The grid must run north -> south and west -> east; forecast NetCDF from
    both models is already ordered 90..-90 and 0..359.75, so we assert the
    orientation rather than silently flipping it.
    """
    if lats[0] < lats[-1] or lons[0] > lons[-1]:
        raise SystemExit("expected lat descending and lon ascending")
    if values.shape != (len(lats), len(lons)):
        raise SystemExit(f"shape {values.shape} != ({len(lats)}, {len(lons)})")

    dlat = float(abs(lats[1] - lats[0]))
    dlon = float(abs(lons[1] - lons[0]))
    if abs(dlat - dlon) > 1e-9:
        print(f"  [warn] non-square cells ({dlat} vs {dlon}); using {dlat}")
    cell = dlat

    with open(path, "w", encoding="ascii", newline="\n") as fh:
        fh.write(f"ncols {len(lons)}\n")
        fh.write(f"nrows {len(lats)}\n")
        # xllcorner/yllcorner are the *outer* corner, while lats/lons are cell
        # centres, so both need a half-cell shift.
        fh.write(f"xllcorner {float(lons[0]) - cell / 2:.6f}\n")
        fh.write(f"yllcorner {float(lats[-1]) - cell / 2:.6f}\n")
        fh.write(f"cellsize {cell:.6f}\n")
        fh.write("NODATA_value -9999\n")
        np.savetxt(fh, values.astype(np.float32), fmt="%.4f")
    return {
        "path": str(path),
        "ncols": len(lons),
        "nrows": len(lats),
        "cell": cell,
        "xll": float(lons[0]) - cell / 2,
        "yll": float(lats[-1]) - cell / 2,
        "bytes": path.stat().st_size,
    }


def load_field(path: Path, var: str) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Read one 2-D field, tolerating the naming of both writers in this repo.

    ``run_fuxi.py``/``run_aurora.py`` write ``lat``/``lon`` with short variable
    names (``t2m``, ``2t``); Aurora's own ``Batch.to_netcdf`` writes
    ``latitude``/``longitude`` with ``surf_``/``atmos_`` prefixes.
    """
    import xarray as xr

    ds = xr.open_dataset(path)
    lat_name = next((n for n in ("lat", "latitude") if n in ds.coords or n in ds.dims), None)
    lon_name = next((n for n in ("lon", "longitude") if n in ds.coords or n in ds.dims), None)
    if lat_name is None or lon_name is None:
        raise SystemExit(f"{path} has no lat/lon coordinates (found {list(ds.coords)})")

    candidates = [var, f"surf_{var}", f"atmos_{var}"]
    name = next((c for c in candidates if c in ds.data_vars), None)
    if name is None:
        raise SystemExit(
            f"{path} has no variable {var!r} (tried {candidates}); "
            f"available: {list(ds.data_vars)[:20]}"
        )
    da = ds[name]
    drop = [d for d in da.dims if d not in (lat_name, lon_name)]
    if drop:
        da = da.isel({d: 0 for d in drop})
    return da.values, ds[lat_name].values, ds[lon_name].values


# --------------------------------------------------------------------------- #
# main
# --------------------------------------------------------------------------- #
def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--qgis", default=None)
    ap.add_argument("--field", type=Path, default=None, help="NetCDF with lat/lon dims")
    ap.add_argument("--var", default="t2m")
    ap.add_argument("--work", type=Path, default=None)
    ap.add_argument("--report", type=Path, default=OUT_DIR / "qgis_verify.json")
    ap.add_argument("--png", type=Path, default=OUT_DIR / "qgis_render.png")
    ap.add_argument("--gui", action="store_true", help="also launch the GUI and look for a window")
    args = ap.parse_args(list(argv) if argv is not None else None)

    qgis = find_qgis(args.qgis)
    bin_q = qgis / "bin"
    work = args.work or REPO_ROOT / "local_assets" / "qgis_work"
    work.mkdir(parents=True, exist_ok=True)
    args.report.parent.mkdir(parents=True, exist_ok=True)

    report: dict = {
        "qgis_root": str(qgis),
        "when": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "steps": {},
        "checks": {},
        "verdict": "unknown",
    }
    ok = True

    # ---- 1. versions -------------------------------------------------------
    print("[qgis] versions")
    versions = {
        "qgis_process": run([str(bin_q / "qgis_process-qgis-ltr.bat"), "--version"]),
        "qgis_bin": run([str(bin_q / "qgis-ltr-bin.exe"), "--version"], timeout=120),
        "gdalinfo": run([str(bin_q / "gdalinfo.exe"), "--version"]),
        "ogrinfo": run([str(bin_q / "ogrinfo.exe"), "--version"]),
        "pyqgis": run([
            str(bin_q / "python-qgis-ltr.bat"), "-c",
            "import sys, qgis.core as c;"
            "from qgis.PyQt.QtCore import QT_VERSION_STR;"
            "print('qgis', c.Qgis.QGIS_VERSION);"
            "print('qt', QT_VERSION_STR);"
            "print('python', sys.version.split()[0]);"
            "print('gdal', c.Qgis.version().split('(')[-1].rstrip(')') if '(' in c.Qgis.version() else '?')",
        ], timeout=180),
    }
    report["steps"]["versions"] = {
        k: {"exit": v["exit"], "line": first_line(v["stdout"] or v["stderr"])}
        for k, v in versions.items()
    }
    report["steps"]["pyqgis_lines"] = versions["pyqgis"]["stdout"].splitlines()
    print("  " + " | ".join(f"{k}: {v['line']}" for k, v in report["steps"]["versions"].items()))

    for k, v in versions.items():
        if v["exit"] != 0:
            report["checks"][f"version_{k}"] = f"FAIL exit {v['exit']}: {v['stderr'][:300]}"
            ok = False
    if ok:
        report["checks"]["versions"] = "PASS"

    # ---- 2. processing providers ------------------------------------------
    print("[qgis] processing providers")
    plugins = run([str(bin_q / "qgis_process-qgis-ltr.bat"), "plugins"], timeout=240)
    alg_list = run([str(bin_q / "qgis_process-qgis-ltr.bat"), "list"], timeout=600)
    # `qgis_process list` prints a provider name, then "\t<algorithm id>\t<name>".
    alg_ids = [
        parts[0]
        for line in alg_list["stdout"].splitlines()
        if line.startswith("\t") and len(parts := line.strip().split("\t")) >= 2
    ]
    providers = [
        line.strip()
        for line in alg_list["stdout"].splitlines()
        if line.strip() and not line.startswith("\t") and line.strip() != "Available algorithms"
    ]
    report["steps"]["providers"] = {
        "plugins_exit": plugins["exit"],
        "plugins_stdout": plugins["stdout"][:2000],
        "providers": providers,
        "algorithm_count": len(alg_ids),
        "algorithm_sample": alg_ids[:8],
        "list_seconds": alg_list["seconds"],
    }
    if len(alg_ids) > 100:
        report["checks"]["providers"] = f"PASS ({len(alg_ids)} algorithms, {len(providers)} providers)"
    else:
        report["checks"]["providers"] = f"FAIL providers returned {len(alg_ids)} algorithms"
        ok = False
    print(f"  providers={len(providers)} algorithms={len(alg_ids)}")

    # ---- 3. field -> ASCII grid -> GeoTIFF --------------------------------
    tif = work / "field.tif"
    stats_np: dict | None = None
    if args.field and args.field.exists():
        print(f"[qgis] field {args.field.name}:{args.var}")
        values, lats, lons = load_field(args.field, args.var)
        finite = values[np.isfinite(values)]
        stats_np = {
            "min": float(finite.min()),
            "max": float(finite.max()),
            "mean": float(finite.mean()),
            "count": int(finite.size),
        }
        grid = write_ascii_grid(values, lats, lons, work / "field.asc")
        report["steps"]["ascii_grid"] = grid
        tr = run([
            str(bin_q / "gdal_translate.exe"), "-q", "-of", "GTiff",
            "-a_srs", "EPSG:4326", "-ot", "Float32",
            str(work / "field.asc"), str(tif),
        ])
        report["steps"]["gdal_translate"] = {"exit": tr["exit"], "stderr": tr["stderr"][:500]}
        if tr["exit"] != 0:
            report["checks"]["gdal_translate"] = f"FAIL {tr['stderr'][:300]}"
            ok = False
        else:
            info = run([str(bin_q / "gdalinfo.exe"), "-json", str(tif)])
            meta = json.loads(info["stdout"]) if info["exit"] == 0 and info["stdout"] else {}
            report["steps"]["geotiff"] = {
                "bytes": tif.stat().st_size,
                "size": meta.get("size"),
                "crs": (meta.get("coordinateSystem") or {}).get("wkt", "")[:120],
                "origin_bbox": (meta.get("cornerCoordinates") or {}).get("upperLeft"),
            }
            report["checks"]["geotiff"] = "PASS"
            report["steps"]["numpy_stats"] = stats_np
    else:
        print("[qgis] no --field given: skipping raster pipeline")
        report["checks"]["geotiff"] = "SKIP (no field)"

    # ---- 4. run a real processing algorithm ------------------------------
    if tif.exists():
        print("[qgis] qgis_process: native:rasterlayerstatistics")
        proc = run([
            str(bin_q / "qgis_process-qgis-ltr.bat"), "run",
            "native:rasterlayerstatistics",
            f"--INPUT={tif}", "--BAND=1",
            f"--OUTPUT={work / 'stats.json'}", "--json",
        ], timeout=600)
        # With `--json`, QGIS prints one (pretty-printed, banner-free) JSON
        # object to stdout; the algorithm metadata sits under `results`.
        qres: dict | None = None
        raw = proc["stdout"]
        start = raw.find("{")
        if start >= 0:
            try:
                qres = json.loads(raw[start:]).get("results")
            except Exception as exc:  # noqa: BLE001
                report["steps"]["processing_parse_error"] = f"{exc}: {raw[start:start + 400]}"
        report["steps"]["processing_statistics"] = {
            "exit": proc["exit"],
            "seconds": proc["seconds"],
            "results": qres,
            "stderr": proc["stderr"][-500:],
        }

        match = None
        if qres and stats_np:
            match = {
                "count_equal": int(qres.get("COUNT", -1)) == stats_np["count"],
                "min_delta": round(float(qres.get("MIN", np.nan)) - stats_np["min"], 6),
                "max_delta": round(float(qres.get("MAX", np.nan)) - stats_np["max"], 6),
                "mean_delta": round(float(qres.get("MEAN", np.nan)) - stats_np["mean"], 6),
            }
            match["pass"] = (
                match["count_equal"]
                and abs(match["min_delta"]) < 1e-3
                and abs(match["max_delta"]) < 1e-3
                and abs(match["mean_delta"]) < 1e-3
            )
            report["steps"]["processing_vs_numpy"] = match
        if proc["exit"] == 0 and match and match["pass"]:
            report["checks"]["processing"] = (
                f"PASS matches numpy (count={stats_np['count'] if stats_np else '?'})"
            )
        elif proc["exit"] == 0:
            report["checks"]["processing"] = f"FAIL exit 0 but stats disagree: {match}"
            ok = False
        else:
            report["checks"]["processing"] = f"FAIL exit {proc['exit']}: {proc['stderr'][:400]}"
            ok = False
        print(f"  processing exit={proc['exit']} in {proc['seconds']}s match={match}")

    # ---- 5. PyQGIS offscreen render --------------------------------------
    if tif.exists():
        print("[qgis] PyQGIS offscreen render")
        render_py = Path(__file__).with_name("qgis_render.py")
        r = run([
            str(bin_q / "python-qgis-ltr.bat"), str(render_py),
            "--raster", str(tif), "--out", str(args.png), "--band", "1", "--json",
        ], timeout=600)
        rendered = None
        for line in r["stdout"].splitlines():
            line = line.strip()
            if line.startswith("{"):
                try:
                    rendered = json.loads(line)
                except Exception:
                    pass
        report["steps"]["pyqgis_render"] = {
            "exit": r["exit"],
            "seconds": r["seconds"],
            "result": rendered,
            "stderr": r["stderr"][-800:],
        }
        if r["exit"] == 0 and args.png.exists() and args.png.stat().st_size > 10_000:
            report["checks"]["render"] = f"PASS ({args.png.stat().st_size} bytes PNG)"
        else:
            report["checks"]["render"] = f"FAIL exit {r['exit']}: {r['stderr'][-400:]}"
            ok = False
        print(f"  render exit={r['exit']} png={args.png.exists()}")

    # ---- 6. GUI smoke test ------------------------------------------------
    if args.gui:
        print("[qgis] GUI launch smoke test")
        exe = bin_q / "qgis-ltr-bin.exe"
        proc = subprocess.Popen([str(exe), "--noversioncheck"],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.time() + 75
        title = ""
        while time.time() < deadline:
            time.sleep(3)
            ps = run([
                "powershell", "-NoProfile", "-Command",
                "Get-Process qgis-ltr-bin -ErrorAction SilentlyContinue | "
                "Where-Object { $_.MainWindowTitle -ne '' } | "
                "Select-Object -First 1 -ExpandProperty MainWindowTitle",
            ], timeout=30)
            title = ps["stdout"].strip()
            if title:
                break
        alive = proc.poll() is None
        report["steps"]["gui"] = {
            "alive_after_launch": alive,
            "window_title": title,
            "seconds_waited": round(75 - max(deadline - time.time(), 0), 1),
        }
        try:
            proc.terminate()
            proc.wait(timeout=20)
        except Exception:
            proc.kill()
        if alive and title:
            report["checks"]["gui"] = f"PASS window={title!r}"
        elif alive:
            report["checks"]["gui"] = "PARTIAL process alive, no window title seen"
        else:
            report["checks"]["gui"] = f"FAIL process exited rc={proc.returncode}"
            ok = False
        print(f"  gui alive={alive} title={title!r}")

    report["verdict"] = "PASS" if ok and all(
        not str(v).startswith("FAIL") for v in report["checks"].values()
    ) else "FAIL"
    args.report.write_text(
        json.dumps(_sanitize(report), indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(f"\n[qgis] verdict={report['verdict']}")
    for k, v in report["checks"].items():
        print(f"  {k:<18} {v}")
    print(f"[qgis] report -> {args.report}")
    return 0 if report["verdict"] == "PASS" else 1


if __name__ == "__main__":
    raise SystemExit(main())
