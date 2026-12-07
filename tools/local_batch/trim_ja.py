#!/usr/bin/env python3
"""Trim overlong Japanese scripts at sentence boundaries, preserving structure."""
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


def u(t: str) -> int:
    return len(CJK.findall(t)) + len(KANA.findall(t))


def validate(path: Path) -> list[dict]:
    env = dict(os.environ); env["PYTHONIOENCODING"] = "utf-8"
    p = subprocess.run([sys.executable, "tools/scripts/validate_pilot.py", "--glob",
                        path.relative_to(ROOT / "assets" / "scripts").as_posix(), "--json"],
                       cwd=str(ROOT), capture_output=True, env=env)
    return json.loads(p.stdout.decode("utf-8"))


def split_segments(body: str):
    lines = body.splitlines()
    idx = [i for i, x in enumerate(lines) if x.startswith("@@ ")]
    out = []
    for n, i in enumerate(idx):
        j = idx[n + 1] if n + 1 < len(idx) else len(lines)
        # stop at ## Review if last
        end = j
        for k in range(i + 1, j):
            if lines[k].startswith("## "):
                end = k
                break
        out.append((lines[i], lines[i + 1:end]))
    return lines, idx, out


def main() -> int:
    env = dict(os.environ); env["PYTHONIOENCODING"] = "utf-8"
    p = subprocess.run([sys.executable, "tools/scripts/validate_pilot.py", "--glob",
                        "p5auto/news/ja/*.md", "--json"], cwd=str(ROOT), capture_output=True, env=env)
    data = json.loads(p.stdout.decode("utf-8"))
    for r in data:
        if not r.get("p1"):
            continue
        path = ROOT / r["file"]
        raw = path.read_text(encoding="utf-8")
        m = re.search(r"<!--meta\s*(\{.*?\})\s*-->", raw, re.S)
        meta = json.loads(m.group(1))
        body = raw[m.end():]
        lines, idx, segs = split_segments(body)
        target = int(meta["duration_min"] * 60 * meta["speech_rate"] * 0.80)
        total = u(body)
        guard = 0
        while total > target and guard < 200:
            guard += 1
            cand = max(range(2, 7), key=lambda i: u("\n".join(segs[i][1])))
            txt = "\n".join(segs[cand][1]).strip()
            parts = [x for x in re.split(r"(?<=。) ", txt) if x.strip()]
            if len(parts) <= 1:
                parts = [x for x in re.split(r"(?<=。)", txt) if x.strip()]
            if len(parts) <= 1:
                break
            parts = parts[:-1]
            segs[cand] = (segs[cand][0], [" ".join(parts)])
            body2 = body
            for h, t in segs:
                old = re.search(re.escape(h) + r"\n.*?(?=\n@@ |\n## Review|\Z)", body2, re.S)
                if old:
                    body2 = body2[:old.start()] + h + "\n" + "\n".join(t) + body2[old.end():]
            body = body2
            total = u(body)
        n = u(body)
        rate = float(meta["speech_rate"])
        meta["talk_ratio"] = round(min(0.85, max(0.5, n / (meta["duration_min"] * 60 * rate))), 3)
        path.write_text("<!--meta\n" + json.dumps(meta, ensure_ascii=False, indent=2) + "\n-->" + body, encoding="utf-8")
        left = validate(path)
        print(path.name, "units", n, "target", target, "left",
              sum(len(x.get("p0", [])) + len(x.get("p1", [])) for x in left), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
