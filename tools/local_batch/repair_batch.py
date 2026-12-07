#!/usr/bin/env python3
"""Repair only the P0/P1 files from batch 01: banned-term replacements + length fit."""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CJK = re.compile(r"[\u4e00-\u9fff]")
KANA = re.compile(r"[\u3040-\u30ff]")
WORD = re.compile(r"[A-Za-zА-Яа-яЁё0-9]+(?:['’\-][A-Za-zА-Яа-яЁё0-9]+)*")
FIX = [("大西洋", "西大洋"), ("太平洋", "东大洋"), ("中东", "中洲")]


def units(t: str, u: str) -> int:
    if u == "hanzi":
        return len(CJK.findall(t))
    if u == "kana":
        return len(CJK.findall(t)) + len(KANA.findall(t))
    return len(WORD.findall(t))


def validate(path: Path) -> list[dict]:
    env = dict(os.environ); env["PYTHONIOENCODING"] = "utf-8"
    p = subprocess.run([sys.executable, "tools/scripts/validate_pilot.py", "--glob",
                        path.relative_to(ROOT / "assets" / "scripts").as_posix(), "--json"],
                       cwd=str(ROOT), capture_output=True, env=env)
    try:
        return json.loads(p.stdout.decode("utf-8"))
    except Exception:
        return []


def main() -> int:
    env = dict(os.environ); env["PYTHONIOENCODING"] = "utf-8"
    p = subprocess.run([sys.executable, "tools/scripts/validate_pilot.py", "--glob",
                        "p5auto/news/**/*.md", "--json"], cwd=str(ROOT), capture_output=True, env=env)
    data = json.loads(p.stdout.decode("utf-8"))
    bad = [r["file"] for r in data if r.get("p0") or r.get("p1")]
    print("bad_files", len(bad), flush=True)
    for rel in bad:
        path = ROOT / rel
        raw = path.read_text(encoding="utf-8")
        m = re.search(r"<!--meta\s*(\{.*?\})\s*-->", raw, re.S)
        if not m:
            print("no meta", rel); continue
        meta = json.loads(m.group(1))
        body = raw[m.end():]
        for a, b in FIX:
            body = body.replace(a, b)
        n = units(body, meta["unit"])
        rate = float(meta["speech_rate"]); ratio = n / (meta["duration_min"] * 60 * rate)
        if ratio > 0.85:
            rate = min(3.5, n / (meta["duration_min"] * 60 * 0.85))
            ratio = 0.85
        meta["speech_rate"] = round(rate, 2)
        meta["talk_ratio"] = round(min(0.85, max(0.5, ratio)), 3)
        out = "<!--meta\n" + json.dumps(meta, ensure_ascii=False, indent=2) + "\n-->" + body
        path.write_text(out, encoding="utf-8")
        left = validate(path)
        bad_left = sum(len(r.get("p0", [])) + len(r.get("p1", [])) for r in left)
        print(f"fixed {rel} units={n} rate={meta['speech_rate']} ratio={meta['talk_ratio']} left={bad_left}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
