#!/usr/bin/env python3
"""Repository guard for public Freebird HF.

Fails when tracked files contain copyrighted/local media, oversized files,
or personal absolute paths. Runs in CI and locally:

    python tools/check_repo_assets.py --strict
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

FORBIDDEN_DIRS = (
    "assets/musics/",
    "assets/audio/",
    "assets/raw/",
    "local_assets/",
)
FORBIDDEN_MEDIA_EXTS = {
    ".mp3", ".wav", ".flac", ".ogg", ".pcm", ".m4a",
    ".aac", ".opus", ".mp4", ".mkv", ".webm",
}
ALLOWED_MEDIA_PREFIX = "assets/sfx/"
MAX_MEDIA_BYTES = 2 * 1024 * 1024
MAX_FILE_BYTES = 5 * 1024 * 1024
STRICT_MAX_FILE_BYTES = 2 * 1024 * 1024

SCAN_PREFIXES = (
    "README.md",
    "docs/",
    "assets/data/",
    "src/",
    "Cargo.toml",
    "deny.toml",
    "rust-toolchain.toml",
    ".github/",
)
SKIP_SCAN = {
    "tools/check_repo_assets.py",
    "tools/check_docs_links.py",
}
PERSONAL_MARKERS = (
    "C:" + "\\Users\\",
    "H:" + "\\Dev\\",
    "/home/",
    "/Users/",
)
REQUIRED_GITIGNORE = ("assets/musics/", "local_assets/")


def tracked_files() -> list[str]:
    proc = subprocess.run(
        ["git", "ls-files", "-z"],
        cwd=ROOT,
        capture_output=True,
        check=False,
    )
    if proc.returncode != 0:
        raise SystemExit(f"git ls-files failed: {proc.stderr.decode(errors='replace')}")
    return [p for p in proc.stdout.decode("utf-8", errors="replace").split("\0") if p]


def is_scanned(path: str) -> bool:
    if path in SKIP_SCAN:
        return False
    return any(path == p or path.startswith(p) for p in SCAN_PREFIXES)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--strict", action="store_true", help="lower size limit to 2 MB")
    args = parser.parse_args()

    max_file = STRICT_MAX_FILE_BYTES if args.strict else MAX_FILE_BYTES
    errors: list[str] = []
    files = tracked_files()

    for path in files:
        posix = path.replace("\\", "/")
        full = ROOT / path
        size = full.stat().st_size if full.exists() else 0

        if any(posix.startswith(d) for d in FORBIDDEN_DIRS):
            errors.append(f"forbidden local/copyright directory: {posix}")
            continue

        suffix = full.suffix.lower()
        if suffix in FORBIDDEN_MEDIA_EXTS:
            if not (posix.startswith(ALLOWED_MEDIA_PREFIX) and size <= MAX_MEDIA_BYTES):
                errors.append(f"forbidden media file: {posix}")
            continue

        if size > max_file:
            errors.append(f"file too large ({size} bytes): {posix}")

        if is_scanned(posix) and suffix in {".md", ".rs", ".toml", ".yml", ".yaml", ".json", ".ron", ".txt"}:
            try:
                text = full.read_text(encoding="utf-8")
            except (UnicodeDecodeError, OSError):
                continue
            for lineno, line in enumerate(text.splitlines(), 1):
                for marker in PERSONAL_MARKERS:
                    if marker in line:
                        errors.append(f"personal path '{marker}' at {posix}:{lineno}: {line.strip()[:160]}")
                        break

    gitignore = ROOT / ".gitignore"
    if gitignore.exists():
        ignored = gitignore.read_text(encoding="utf-8")
        for entry in REQUIRED_GITIGNORE:
            if entry not in ignored:
                errors.append(f".gitignore must contain {entry!r}")
    else:
        errors.append(".gitignore is missing")

    if errors:
        print("repo-guard: FAILED", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        print(f"\n{len(errors)} issue(s). See docs/DESIGN.md §6.9.", file=sys.stderr)
        return 1

    print(f"repo-guard: OK ({len(files)} tracked files, no local media, no personal paths)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
