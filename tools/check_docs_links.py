#!/usr/bin/env python3
"""Check relative links and personal absolute paths in markdown docs.

    python tools/check_docs_links.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[1]
FENCE_RE = re.compile(r"(?s)```.*?```")
INLINE_CODE_RE = re.compile(r"`[^`\n]*`")
LINK_RE = re.compile(r"!?\[[^\]]*\]\(([^)]+)\)")
PERSONAL_MARKERS = ("C:" + "\\Users\\", "H:" + "\\Dev\\", "/home/", "/Users/")
SCHEMES = ("http://", "https://", "mailto:", "tel:", "data:")


def markdown_files() -> list[Path]:
    files = [ROOT / "README.md"]
    files.extend(sorted((ROOT / "docs").rglob("*.md")))
    return [f for f in files if f.exists()]


def clean_destination(raw: str) -> str:
    dest = raw.strip()
    if dest.startswith("<") and dest.endswith(">"):
        dest = dest[1:-1].strip()
    # Markdown allows an optional "title" after whitespace.
    if " " in dest and not dest.startswith("("):
        dest = dest.split(" ", 1)[0]
    return dest


def main() -> int:
    errors: list[str] = []
    checked = 0

    for md in markdown_files():
        text = md.read_text(encoding="utf-8")
        rel = md.relative_to(ROOT).as_posix()

        for lineno, line in enumerate(text.splitlines(), 1):
            for marker in PERSONAL_MARKERS:
                if marker in line:
                    errors.append(f"{rel}:{lineno}: personal absolute path '{marker}'")

        stripped = INLINE_CODE_RE.sub("", FENCE_RE.sub("", text))
        for match in LINK_RE.finditer(stripped):
            dest = clean_destination(match.group(1))
            if not dest or dest.startswith("#") or dest.lower().startswith(SCHEMES):
                continue
            target_part = unquote(dest.split("#", 1)[0])
            if not target_part:
                continue
            checked += 1
            target = (md.parent / target_part).resolve()
            if not target.exists():
                errors.append(f"{rel}: broken link -> {dest}")

    if errors:
        print("docs-links: FAILED", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(f"docs-links: OK ({checked} relative links checked)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
