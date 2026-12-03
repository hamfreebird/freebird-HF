#!/usr/bin/env python3
"""Validate local M5 content: manifest, PCM duration, RMS and peak."""

from __future__ import annotations

import argparse
import math
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "local_assets" / "content" / "manifest.tsv"
RATE = 12_000


def pcm_stats(path: Path) -> tuple[float, float, float]:
    data = path.read_bytes()
    if not data or len(data) % 2:
        raise ValueError("not 16-bit PCM")
    count = len(data) // 2
    values = struct.unpack(f"<{count}h", data)
    duration = count / RATE
    rms = math.sqrt(sum((value / 32768.0) ** 2 for value in values) / max(1, count))
    peak = max(abs(value) for value in values) / 32768.0
    return duration, rms, peak


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--strict", action="store_true", help="fail on warning")
    args = parser.parse_args()
    if not MANIFEST.exists():
        print(f"missing manifest: {MANIFEST}", file=sys.stderr)
        return 2
    rows = [
        line.rstrip("\n").split("|")
        for line in MANIFEST.read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.startswith("#")
    ]
    header = rows.pop(0) if rows and rows[0][0] == "id" else []
    problems = 0
    print(f"{'id':10s} {'kind':5s} {'dur':>7s} {'rms':>7s} {'peak':>6s}  title")
    for row in rows:
        if len(row) < 7:
            print(f"bad row: {row}", file=sys.stderr)
            problems += 1
            continue
        ident, kind, title, expected, _source, _license, relative = row[:7]
        path = ROOT / relative
        if not path.exists():
            print(f"MISSING {path}", file=sys.stderr)
            problems += 1
            continue
        try:
            duration, rms, peak = pcm_stats(path)
        except ValueError as error:
            print(f"BAD {path}: {error}", file=sys.stderr)
            problems += 1
            continue
        expected_duration = float(expected)
        state = "ok"
        if abs(duration - expected_duration) > 1.0:
            state = "DURATION"
        if rms < 0.005:
            state = "SILENT"
        if peak > 0.999:
            state = "CLIP"
        if state != "ok":
            problems += 1
        print(
            f"{ident:10s} {kind:5s} {duration:7.1f} {20 * math.log10(max(rms, 1e-9)):7.1f}"
            f" {20 * math.log10(max(peak, 1e-9)):6.1f}  {title} [{state}]"
        )
    print(f"{len(rows)} entries, {problems} problem(s)" + (f", header={header}" if header else ""))
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main())
