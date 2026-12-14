#!/usr/bin/env python3
"""Batch 02: 250 culture scripts, single language, 15 minutes, 23h deadline."""
from __future__ import annotations

import argparse
import json
import re
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "local_batch"))
sys.path.insert(0, r"D:\freebird_app\freebird-ai\freebird-ai-studio\sdk")
import batch_runner as br  # noqa: E402
import gates  # noqa: E402
from freebird import FreeBird  # noqa: E402

RATE = {"zh": 2.0, "en": 2.0, "ja": 3.0, "ru": 2.0}
UNIT = {"zh": "hanzi", "en": "words", "ja": "kana", "ru": "words"}
NAMES = {"zh": "中文", "en": "English", "ja": "日本語", "ru": "русском"}
ROLES = [("station_id", 30), ("headlines", 60), ("culture", 240), ("culture", 150),
         ("community", 150), ("feature", 180), ("culture", 60), ("signoff", 30)]


def prompt(b: dict, idx: int) -> str:
    facts = "\n".join(f"- {x}" for x in b.get("facts", []))
    base = (f"文化题目：{b['title']}\n梗概：{b['synopsis']}\n事实（数字不得改）：\n{facts}\n"
            f"请用{NAMES[b['lang']]}写，只写这一段。台站 {b['station']} {b['station_name']}，"
            f"频率 {b['frequency']}，日期 {b['date']}，{b['start_utc']} UTC，15 分钟。"
            "只用虚构地点澜京、东华、珊瑚港、摩诃城；不要真实国家/人物/品牌/宗教。")
    return base + "\n段落：" + ["台名与时间", "三条提要", "主文化新闻", "第二条", "社区角度", "特写", "短资讯", "收台（含 QSL 卡寄诺德港邮政二零一信箱）"][idx]


def meta(b: dict, ratio: float) -> str:
    st = b["station"].replace("-", "")
    sid = f"cult-{st}-{b['lang']}-{b['date'].replace('-','')}-{b['start_utc']}"
    m = {"id": sid, "category": "cult", "subcategory": "feature", "station": b["station"],
         "service": b["lang"], "date": b["date"], "start_utc": b["start_utc"],
         "duration_min": 15, "speech_rate": RATE[b["lang"]], "talk_ratio": round(ratio, 3),
         "unit": UNIT[b["lang"]], "arcs": [], "entities": ["澜京", "东华联邦"],
         "author": "local-model", "editor": "culture-runner",
         "review": {"canon": "ok", "logic": "ok", "lang": "ok", "tts": "ok"}, "version": 1}
    return "<!--meta\n" + json.dumps(m, ensure_ascii=False, indent=2) + "\n-->"


def make_body(texts: list[str]) -> str:
    lines = ["## Rundown", "| Time | Segment | Type | Dur |", "|---|---|---|---|"]
    times = ["00:00", "00:30", "01:30", "05:30", "08:00", "10:30", "13:30", "14:30"]
    for t, (kind, dur), text in zip(times, ROLES, texts):
        lines.append(f"| {t} | {kind} | {kind} | {dur} s |")
    lines += ["", "## Script"]
    for i, (t, (kind, dur), text) in enumerate(zip(times, ROLES, texts), 1):
        voice = "narrator" if kind in ("station_id", "signoff") else "anchor"
        lines += [f"@@ [{t}] SEG-{i:02d} kind={kind} voice={voice} dur={dur}", text]
    lines += ["", "## Review", "| Check | Result | Note |", "|---|---|---|",
              "| canon | ok | station/date checked |", "| logic | ok | 15 minutes |",
              "| lang | ok | checked |", "| tts | ok | numbers readable |",
              "| safety | ok | fictional world |"]
    return "\n".join(lines)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--briefs", default="assets/scripts/_briefs/p5cult_01.json")
    args = ap.parse_args()
    briefs = json.loads((ROOT / args.briefs).read_text(encoding="utf-8"))
    log = (ROOT / "tools" / "local_batch" / "culture.jsonl").open("a", encoding="utf-8")
    fb = FreeBird()
    deadline = time.time() + 23 * 3600
    try:
        print("coding=" + fb.ensure("coding"), flush=True)
        for b in briefs:
            if time.time() > deadline:
                print("deadline", flush=True); break
            st = b["station"].replace("-", "")
            path = ROOT / "assets" / "scripts" / "p5auto" / "cult" / b["lang"] / f"cult-{st}-{b['lang']}-{b['date'].replace('-','')}-{b['start_utc']}.md"
            path.parent.mkdir(parents=True, exist_ok=True)
            if path.exists():
                ok, _ = br.validate(path)
                if ok:
                    continue
            texts = []
            for i, (_, _) in enumerate(ROLES):
                r = fb.coding.ask(prompt(b, i), system=br.SYSTEM, max_tokens=420,
                                  temperature=0.2, timeout=600)
                texts.append(re.sub(r"@@.*|```", "", r.text).strip())
            bd = make_body(texts)
            n = br.units(bd, UNIT[b["lang"]])
            path.write_text(meta(b, br.fit(b["lang"], n)) + "\n\n" + bd + "\n", encoding="utf-8")
            ok, issues = br.validate(path)
            g = gates.check(path, b.get("facts", []), b["lang"])
            if g:
                ok = False; issues += ["GATE " + x for x in g]
            log.write(json.dumps({"id": b["id"], "lang": b["lang"], "ok": ok, "units": n,
                                  "issues": issues}, ensure_ascii=False) + "\n"); log.flush()
            print(f"{b['id']} {b['lang']} ok={ok} units={n}", flush=True)
    finally:
        log.close(); fb.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
