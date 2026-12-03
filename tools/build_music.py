#!/usr/bin/env python3
"""Build 12 kHz mono PCM music for Freebird HF (local test content).

The output lives in gitignored local_assets/ and is never shipped. Public builds
fall back to the synthesized station loop.

Usage:
  python tools/build_music.py --limit 4 --jobs 2
  python tools/build_music.py --all --jobs 4
"""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INPUT = ROOT / "assets" / "musics"
OUTPUT = ROOT / "local_assets" / "audio" / "music" / "library"
MANIFEST = ROOT / "local_assets" / "content" / "manifest.tsv"
SAMPLE_RATE = 12_000
DURATION_TOLERANCE = 1.0


def probe_duration(path: Path) -> float:
    result = subprocess.run(
        [
            "ffprobe",
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "json",
            str(path),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip()[:200])
    return float(json.loads(result.stdout)["format"]["duration"])


def slugify(text: str) -> str:
    text = re.sub(r"[^\w\u4e00-\u9fff-]+", "_", text, flags=re.UNICODE).strip("_")
    return text[:48] or "track"


def convert(source: Path, force: bool = False) -> tuple[str, str, float, str]:
    duration = probe_duration(source)
    stem = slugify(source.stem)
    target = OUTPUT / f"{stem}.pcm"
    title = source.stem
    if target.exists() and not force:
        existing = target.stat().st_size / (SAMPLE_RATE * 2)
        if abs(existing - duration) <= DURATION_TOLERANCE:
            return stem, title, duration, "skip"
    command = [
        "ffmpeg",
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-i",
        str(source),
        "-ac",
        "1",
        "-ar",
        str(SAMPLE_RATE),
        "-af",
        "highpass=f=90,lowpass=f=4800,"
        "acompressor=threshold=-18dB:ratio=3:attack=5:release=120,"
        "loudnorm=I=-18:TP=-3",
        "-f",
        "s16le",
        str(target),
    ]
    result = subprocess.run(command, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip()[:300])
    target.with_suffix(".title").write_text(title + "\n", encoding="utf-8")
    return stem, title, duration, "built"


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--limit", type=int, default=4, help="max tracks (default 4)")
    parser.add_argument("--all", action="store_true", help="process all tracks")
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--match", default="", help="substring filter on filename")
    parser.add_argument("--force", action="store_true")
    args = parser.parse_args()

    if not INPUT.exists():
        print(f"missing input directory: {INPUT}", file=sys.stderr)
        return 2
    sources = sorted(
        (path for path in INPUT.iterdir() if path.suffix.lower() in {".mp3", ".flac", ".wav", ".m4a"}),
        key=lambda path: path.name.lower(),
    )
    if args.match:
        sources = [path for path in sources if args.match.lower() in path.name.lower()]
    if not args.all:
        sources = sources[: args.limit]
    if not sources:
        print("no source tracks matched", file=sys.stderr)
        return 2
    OUTPUT.mkdir(parents=True, exist_ok=True)
    MANIFEST.parent.mkdir(parents=True, exist_ok=True)
    print(f"building {len(sources)} track(s) -> {OUTPUT}")

    rows: list[tuple[str, str, float, str]] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        futures = {pool.submit(convert, source, args.force): source for source in sources}
        for future in concurrent.futures.as_completed(futures):
            source = futures[future]
            try:
                stem, title, duration, status = future.result()
                rows.append((stem, title, duration, status))
                print(f"  {status:5s} {duration:6.1f}s  {source.name}")
            except Exception as error:  # noqa: BLE001 - CLI reports per-file failure
                print(f"  FAIL  {source.name}: {error}", file=sys.stderr)

    rows.sort(key=lambda row: row[0])
    existing: list[str] = []
    if MANIFEST.exists():
        for line in MANIFEST.read_text(encoding="utf-8").splitlines():
            if line.startswith("#") or line.startswith("id|") or not line.strip():
                continue
            if line.split("|")[1:2] != ["music"]:
                existing.append(line)
    with MANIFEST.open("w", encoding="utf-8", newline="\n") as handle:
        handle.write("# generated local content manifest (gitignored)\n")
        handle.write("id|kind|title|duration_s|source|license|file\n")
        for line in existing:
            handle.write(line + "\n")
        for index, (stem, title, duration, _status) in enumerate(rows, 1):
            handle.write(
                f"music_{index:04d}|music|{title}|{duration:.2f}|local_test|"
                f"local-only|local_assets/audio/music/library/{stem}.pcm\n"
            )
    print(f"manifest: {MANIFEST} ({len(rows)} entries)")
    return 0 if rows else 1


if __name__ == "__main__":
    raise SystemExit(main())

