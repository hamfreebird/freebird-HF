#!/usr/bin/env python3
"""For four short English masters, back-translate the existing Chinese version to English."""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "local_batch"))
sys.path.insert(0, r"D:\freebird_app\freebird-ai\freebird-ai-studio\sdk")
import batch_runner as br  # noqa: E402
from freebird import FreeBird  # noqa: E402

EN = [
    "news-FB711-en-20260308-2100.md",
    "news-FB711-en-20260310-0900.md",
]


def segs(path: Path):
    raw = path.read_text(encoding="utf-8")
    body = raw.split("-->", 1)[1]
    out = []
    for m in re.finditer(r"^@@ .*$", body, re.M):
        start = m.end() + 1
        nxt = re.search(r"^@@ |^## Review", body[start:], re.M)
        end = start + nxt.start() if nxt else len(body)
        out.append(body[start:end].strip())
    return out[:8]


def main() -> int:
    fb = FreeBird()
    try:
        print("translate=" + fb.ensure("translate"), flush=True)
        for name in EN:
            en_path = ROOT / "assets" / "scripts" / "p5auto" / "news" / "en" / name
            zh_path = en_path.parent.parent / "zh" / name.replace("-en-", "-zh-")
            zh = segs(zh_path)
            en = [fb.translate.text(x, source="zh-Hans", target="en", timeout=600).text for x in zh]
            raw = en_path.read_text(encoding="utf-8")
            meta = json.loads(re.search(r"<!--meta\s*(\{.*?\})\s*-->", raw, re.S).group(1))
            b = {"station": meta["station"], "date": meta["date"], "start_utc": meta["start_utc"]}
            body = br.body(en, [x[2] for x in br.SEGS])
            n = br.units(body, "words")
            en_path.write_text(br.meta(b, "en", br.fit("en", n)) + "\n\n" + body + "\n", encoding="utf-8")
            ok, issues = br.validate(en_path)
            print(f"{name} words={n} ok={ok}", flush=True)
    finally:
        fb.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
