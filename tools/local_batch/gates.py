"""Fast consistency gate for batch 02 scripts (no model calls)."""
from __future__ import annotations

import re
from pathlib import Path

from canon_glossary import FORBIDDEN, required_terms


def check(path: Path, facts: list[str], lang: str) -> list[str]:
    raw = path.read_text(encoding="utf-8")
    body = raw.split("-->", 1)[1] if "-->" in raw else raw
    low = body.lower()
    issues = []
    for bad in FORBIDDEN:
        if re.search(bad, body):
            issues.append(f"forbidden:{bad}")
    for m in re.finditer(r"(\d{1,2})\s*月", body):
        if int(m.group(1)) != 3:
            issues.append(f"month:{m.group(1)}")
    for m in re.finditer(r"\b(January|February|April|May|June|July|August|September|October|November|December)\b", body, re.I):
        issues.append(f"month:{m.group(1)}")
    for f in facts:
        for n in re.findall(r"\d+(?:\.\d+)?", f):
            if n not in body:
                issues.append(f"missing_number:{n}")
                break
    for term in required_terms(lang):
        if term not in body:
            issues.append(f"missing_term:{term}")
            break
    return issues
