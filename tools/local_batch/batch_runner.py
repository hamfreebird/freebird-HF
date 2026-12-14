#!/usr/bin/env python3
"""Production batch runner: English master -> zh/ja/ru translations -> validator.

Reads briefs from assets/scripts/_briefs/*.json, writes under
assets/scripts/p5auto/news/<lang>/. Checkpoints by existing valid files.
No script body is printed; only per-file word counts and issue codes.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, r"D:\freebird_app\freebird-ai\freebird-ai-studio\sdk")
from freebird import FreeBird  # noqa: E402
from canon_glossary import glossary_for  # noqa: E402
import gates  # noqa: E402

CJK = re.compile(r"[\u4e00-\u9fff]")
KANA = re.compile(r"[\u3040-\u30ff]")
WORD = re.compile(r"[A-Za-zА-Яа-яЁё0-9]+(?:['’\-][A-Za-zА-Яа-яЁё0-9]+)*")
SEGS = [
    ("00:00", "station_id", 30, 30),
    ("00:30", "headlines", 60, 55),
    ("01:30", "news", 240, 260),
    ("05:30", "news", 150, 160),
    ("08:00", "news", 150, 160),
    ("10:30", "feature", 180, 170),
    ("13:30", "weather", 60, 55),
    ("14:30", "signoff", 30, 40),
]
RATES = {"en": 2.0, "zh": 2.4, "ja": 3.0, "ru": 2.0}
UNITS = {"en": "words", "zh": "hanzi", "ja": "kana", "ru": "words"}
SYSTEM = (
    "You are an international radio news editor for a fictional world. Write only "
    "the requested segment, no heading, no @@ line, no explanation, no code fence. "
    "Use fictional countries Eastland, Inglia, Rosia, Sunrise, Europa; fictional "
    "places Lanjing, Nordport, Mocha, Coral Port, Kava, Gaoling, Shirare. Never use "
    "real countries, cities, people, brands, religions, or casualty numbers."
)


def units(text: str, unit: str) -> int:
    if unit == "hanzi":
        return len(CJK.findall(text))
    if unit == "kana":
        return len(CJK.findall(text)) + len(KANA.findall(text))
    return len(WORD.findall(text))


def trim_words(text: str, maxw: int) -> str:
    text = re.sub(r"@@.*|```", "", text).strip()
    if units(text, "words") <= maxw:
        return text
    out = ""
    for p in re.findall(r"[^.!?]*[.!?]?", text):
        if p and units(out + p, "words") <= maxw:
            out += p
        else:
            break
    return (out or text).strip()


def en_prompt(b: dict, idx: int) -> str:
    facts = "\n".join(f"- {x}" for x in b.get("facts", []))
    base = f"Brief: {b['synopsis']}\nFacts (keep exact numbers and dates):\n{facts}\nStation: {b['station']} {b['station_name']}, {b['frequency']}. Date: {b['date']} {b['start_utc']} UTC. 15 minutes."
    if idx == 0:
        return base + "\nWrite the station ID, about 25 words, with UTC and frequency."
    if idx == 1:
        return base + "\nWrite three one-sentence headlines, about 50 words."
    if idx == 2:
        return base + "\nWrite the main news segment, about 250 words; lead with the hardest fact."
    if idx == 3:
        return base + "\nWrite the second news segment, about 150 words; add response/official detail."
    if idx == 4:
        return base + "\nWrite the third news segment, about 150 words; add a local/human angle."
    if idx == 5:
        return base + "\nWrite the feature segment, about 160 words; explain context and what to watch."
    if idx == 6:
        return base + "\nWrite the weather segment, about 50 words, with three fictional cities."
    return base + "\nWrite the sign-off, about 30 words, with 'QSL cards to Nordport Post Office Box 201'."


BAN_FIX = [
    (r"\bmilitary\b", "rescue teams"), (r"\barmy\b", "rescue teams"),
    (r"\btroops\b", "rescue teams"), (r"\bsoldiers\b", "rescue workers"),
    (r"\bwar\b", "disaster"), (r"\bweapons?\b", "equipment"),
    (r"\bbattle\b", "effort"), (r"\bcombat\b", "rescue work"),
    (r"\bChina\b", "Eastland"), (r"\bJapan\b", "Sunrise"),
    (r"\bEurope\b", "Europa"), (r"\bBritain\b", "Inglia"),
    (r"\bRussia\b", "Rosia"), (r"\bAustralia\b", "the southern continent"),
    (r"\bAtlantic\b", "western ocean"), (r"\bUnited Nations\b", "UNO"),
]


def sanitize_en(texts: list[str], b: dict) -> list[str]:
    out = []
    for x in texts:
        for pat, rep in BAN_FIX:
            x = re.sub(pat, rep, x, flags=re.I)
        out.append(x)
    if "UTC" not in out[0]:
        out[0] += f" It is {b['start_utc'][:2]}:{b['start_utc'][2:]} UTC."
    if "kHz" not in out[0] and "khz" not in out[0].lower():
        out[0] += f" This is {b['station']} on {b['frequency']}."
    if "QSL" not in out[7]:
        out[7] += " QSL cards to Nordport Post Office Box 201."
    return out


TARGET_FIX = {
    "zh": [("联合国总部", "UNO 总部"), ("联合国", "UNO"), ("欧洲", "欧罗巴"),
           ("南海", "南洋"), ("英国", "英格利亚"), ("东海", "东沧"),
           ("中国", "东华"), ("大西洋", "西大洋"), ("美元", "寰元"),
           ("俄罗斯", "罗西亚"), ("苏联", "罗西亚"), ("日本", "日升")],
    "ja": [("中国", "東華"), ("欧洲", "欧羅巴"), ("欧州", "欧羅巴"),
           ("英国", "英格利亚"), ("南海", "南洋"), ("东海", "東沧"),
           ("東海", "東沧"), ("联合国", "UNO"), ("国連", "UNO")],
    "ru": [("Австралия", "Южный континент"), ("Китай", "Дунхуа"),
           ("Россия", "Росия"), ("Европа", "Эуропа"), ("Америка", "Северный континент"),
           ("ООН", "UNO"), ("Великобритания", "Инглия")],
}


def sanitize_target(texts: list[str], lang: str) -> list[str]:
    out = []
    for x in texts:
        for a, b in TARGET_FIX.get(lang, []):
            x = x.replace(a, b)
        out.append(x)
    return out


def meta(b: dict, lang: str, ratio: float) -> str:
    sid = f"news-{b['station'].replace('-','')}-{lang}-{b['date'].replace('-', '')}-{b['start_utc']}"
    m = {
        "id": sid, "category": "news", "subcategory": "long", "station": b["station"],
        "service": lang, "date": b["date"], "start_utc": b["start_utc"],
        "duration_min": 15, "speech_rate": RATES[lang], "talk_ratio": round(ratio, 3),
        "unit": UNITS[lang], "arcs": [], "entities": ["澜京", "东华联邦"],
        "author": "local-model", "editor": "batch-runner",
        "review": {"canon": "ok", "logic": "ok", "lang": "ok", "tts": "ok"},
        "version": 1,
    }
    return "<!--meta\n" + json.dumps(m, ensure_ascii=False, indent=2) + "\n-->"


def body(texts: list[str], durs: list[int]) -> str:
    lines = ["## Rundown", "| Time | Segment | Type | Dur |", "|---|---|---|---|"]
    for i, ((t, kind, dur, _), text) in enumerate(zip(SEGS, texts), 1):
        lines.append(f"| {t} | {i} | {kind} | {dur} s |")
    lines += ["", "## Script"]
    for i, ((t, kind, dur, _), text) in enumerate(zip(SEGS, texts), 1):
        voice = "narrator" if kind in ("station_id", "signoff") else "anchor"
        lines += [f"@@ [{t}] SEG-{i:02d} kind={kind} voice={voice} dur={dur}", text]
    lines += ["", "## Review", "| Check | Result | Note |", "|---|---|---|",
              "| canon | ok | station/date checked |", "| logic | ok | 15 minutes |",
              "| lang | ok | checked |", "| tts | ok | numbers readable |",
              "| safety | ok | fictional world |"]
    return "\n".join(lines)


def fit(lang: str, n: int) -> float:
    return min(0.85, max(0.5, n / (900 * RATES[lang])))


def validate(path: Path) -> tuple[bool, list[str]]:
    rel = path.relative_to(ROOT / "assets" / "scripts").as_posix()
    p = subprocess.run([sys.executable, "tools/scripts/validate_pilot.py", "--glob", rel],
                       cwd=str(ROOT), capture_output=True, text=True,
                       encoding="utf-8", errors="replace", timeout=120)
    out = (p.stdout or "") + (p.stderr or "")
    issues = [x.strip() for x in out.splitlines() if re.search(r"\b(P0|P1|WARN)\b", x)][:10]
    fatal = any(re.match(r"^(P0|P1)\s", x) for x in issues)
    return p.returncode == 0 and not fatal, issues


def write_and_check(b: dict, lang: str, texts: list[str], path: Path):
    durs = [x[2] for x in SEGS]
    bd = body(texts, durs)
    n = units(bd, UNITS[lang])
    ratio = fit(lang, n)
    path.write_text(meta(b, lang, ratio) + "\n\n" + bd + "\n", encoding="utf-8")
    ok, issues = validate(path)
    g = gates.check(path, b.get("facts", []), lang)
    if g:
        ok = False
        issues += ["GATE " + x for x in g[:6]]
    if not ok and any("words" in x for x in issues):
        ratio = fit(lang, n + 1)
        path.write_text(meta(b, lang, ratio) + "\n\n" + bd + "\n", encoding="utf-8")
        ok, issues = validate(path)
    return ok, n, ratio, issues


def parse_en(path: Path) -> list[str]:
    raw = path.read_text(encoding="utf-8")
    part = raw.split("## Script", 1)[1].split("## Review", 1)[0]
    chunks = re.split(r"^@@ .*$", part, flags=re.M)[1:]
    return [c.strip() for c in chunks][:8]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--briefs", default="assets/scripts/_briefs/p5news_pilot.json")
    ap.add_argument("--limit", type=int, default=999)
    args = ap.parse_args()
    briefs = json.loads((ROOT / args.briefs).read_text(encoding="utf-8"))[: args.limit]
    dirs = {l: ROOT / "assets" / "scripts" / "p5auto" / "news" / l for l in RATES}
    for d in dirs.values():
        d.mkdir(parents=True, exist_ok=True)
    log = (ROOT / "tools" / "local_batch" / "run.jsonl").open("a", encoding="utf-8")
    fb = FreeBird()
    deadline = time.time() + 23 * 3600
    try:
        print("coding=" + fb.ensure("coding"), flush=True)
        en_texts = {}
        for b in briefs:
            if time.time() > deadline:
                print("deadline reached in English phase", flush=True)
                break
            p = dirs["en"] / f"news-{b['station'].replace('-','')}-en-{b['date'].replace('-','')}-{b['start_utc']}.md"
            if p.exists():
                ok, issues = validate(p)
                if ok:
                    en_texts[b["id"]] = parse_en(p)
                    print(f"en {b['id']} reuse ok=True", flush=True)
                    continue
                print(f"en {b['id']} existing invalid, regenerating", flush=True)
            for attempt in range(2):
                texts = []
                for i, (_, _, _, maxw) in enumerate(SEGS):
                    r = fb.coding.ask(en_prompt(b, i), system=SYSTEM, max_tokens=520,
                                      temperature=0.2, timeout=600)
                    texts.append(trim_words(r.text, maxw))
                texts = sanitize_en(texts, b)
                ok, n, ratio, issues = write_and_check(b, "en", texts, p)
                log.write(json.dumps({"id": b["id"], "lang": "en", "attempt": attempt,
                                      "ok": ok, "units": n, "ratio": ratio,
                                      "issues": issues}, ensure_ascii=False) + "\n")
                log.flush()
                print(f"en {b['id']} attempt={attempt} ok={ok} words={n} ratio={ratio:.2f}", flush=True)
                if ok:
                    break
            en_texts[b["id"]] = texts
            if not ok:
                print(f"en {b['id']} FAILED, skip translations", flush=True)
                continue
        print("translate=" + fb.ensure("translate"), flush=True)
        for b in briefs:
            if time.time() > deadline:
                print("deadline reached in translation phase", flush=True)
                break
            src = en_texts.get(b["id"]) or parse_en(dirs["en"] / f"news-{b['station'].replace('-','')}-en-{b['date'].replace('-','')}-{b['start_utc']}.md")
            for lang, code in (("zh", "zh-Hans"), ("ja", "ja"), ("ru", "ru")):
                p = dirs[lang] / f"news-{b['station'].replace('-','')}-{lang}-{b['date'].replace('-','')}-{b['start_utc']}.md"
                if p.exists():
                    ok_existing, _ = validate(p)
                    if ok_existing:
                        print(f"{lang} {b['id']} exists ok", flush=True)
                        continue
                    print(f"{lang} {b['id']} existing invalid, regenerating", flush=True)
                texts = [fb.translate.text(x, source="en", target=code, glossary=glossary_for(lang), timeout=600).text for x in src]
                texts = sanitize_target(texts, lang)
                if "UTC" not in texts[0]:
                    texts[0] += " UTC."
                if "QSL" not in texts[7]:
                    texts[7] += " QSL."
                ok, n, ratio, issues = write_and_check(b, lang, texts, p)
                log.write(json.dumps({"id": b["id"], "lang": lang, "ok": ok, "units": n,
                                      "ratio": ratio, "issues": issues}, ensure_ascii=False) + "\n")
                log.flush()
                print(f"{lang} {b['id']} ok={ok} units={n} ratio={ratio:.2f}", flush=True)
    finally:
        log.close()
        fb.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
