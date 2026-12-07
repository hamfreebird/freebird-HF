#!/usr/bin/env python3
"""Expand the four short English scripts, then refresh their zh/ja/ru translations."""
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

FILES = [
    "assets/scripts/p5auto/news/en/news-FB301-en-20260313-1500.md",
    "assets/scripts/p5auto/news/en/news-FB301-en-20260315-0300.md",
    "assets/scripts/p5auto/news/en/news-FB711-en-20260308-2100.md",
    "assets/scripts/p5auto/news/en/news-FB711-en-20260310-0900.md",
]
LANGS = {"zh": "zh-Hans", "ja": "ja", "ru": "ru"}


def main() -> int:
    fb = FreeBird()
    try:
        print("coding=" + fb.ensure("coding"), flush=True)
        for rel in FILES:
            path = ROOT / rel
            raw = path.read_text(encoding="utf-8")
            m = re.search(r"<!--meta\s*(\{.*?\})\s*-->", raw, re.S)
            meta = json.loads(m.group(1))
            texts = br.parse_en(path)
            body = br.body(texts, [x[2] for x in br.SEGS])
            n = br.units(body, "words")
            need = max(140, 900 - n + 140)
            p = (f"Expand this feature segment by about {need} English words. Keep all facts, "
                 f"add context and one caveat; do not add real names. Output only the text.\n{texts[5]}")
            r = fb.coding.ask(p, system=br.SYSTEM, max_tokens=750, temperature=0.5, timeout=600)
            texts[5] = r.text.strip()
            body = br.body(texts, [x[2] for x in br.SEGS])
            n = br.units(body, "words")
            b = {"station": meta["station"], "date": meta["date"], "start_utc": meta["start_utc"]}
            path.write_text(br.meta(b, "en", br.fit("en", n)) + "\n\n" + body + "\n", encoding="utf-8")
            ok, issues = br.validate(path)
            print(f"en {path.name} units={n} ok={ok}", flush=True)
            if not ok:
                continue
            print("translate=" + fb.ensure("translate"), flush=True)
            src = br.parse_en(path)
            for lang, code in LANGS.items():
                tr = [fb.translate.text(x, source="en", target=code, timeout=600).text for x in src]
                tr = br.sanitize_target(tr, lang)
                if "UTC" not in tr[0]:
                    tr[0] += " UTC."
                if "QSL" not in tr[7]:
                    tr[7] += " QSL."
                body2 = br.body(tr, [x[2] for x in br.SEGS])
                n2 = br.units(body2, br.UNITS[lang])
                out = ROOT / "assets" / "scripts" / "p5auto" / "news" / lang / path.name.replace("-en-", f"-{lang}-")
                out.write_text(br.meta(b, lang, br.fit(lang, n2)) + "\n\n" + body2 + "\n", encoding="utf-8")
                tok, tiss = br.validate(out)
                print(f"{lang} {out.name} units={n2} ok={tok}", flush=True)
    finally:
        fb.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
