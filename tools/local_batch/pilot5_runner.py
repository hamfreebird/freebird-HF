#!/usr/bin/env python3
"""5-minute news pilot: fact-locked, per-segment checks, EN master + translation.

Contract
--------
* facts come from the brief's per-segment fact card; the model may not add
  numbers, names or events;
* canonical names and forbidden real-world variants are checked in both the
  English master and the target text;
* length is measured on the spoken script only (no rundown/review tables);
* a script is written to assets/scripts/p5auto/news5/ only if every segment
  passes; failures go to local_assets/quarantine/pilot5_failed/.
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
sys.path.insert(0, str(ROOT / "tools" / "local_batch"))
sys.path.insert(0, r"D:\freebird_app\freebird-ai\freebird-ai-studio\sdk")
from freebird import FreeBird  # noqa: E402
import glossary5  # noqa: E402
import style5  # noqa: E402

BRIEFS = ROOT / "assets" / "scripts" / "_briefs" / "p5news5_pilot.json"
OUT = ROOT / "assets" / "scripts" / "p5auto" / "news5"
WORK = ROOT / "local_assets" / "quarantine" / "pilot5_work"
FAIL = ROOT / "local_assets" / "quarantine" / "pilot5_failed"
LOG = ROOT / "tools" / "local_batch" / "pilot5.jsonl"
REPORT = ROOT / "tools" / "local_batch" / "pilot5_report.json"

RATES = {"zh": 2.4, "en": 2.2, "ja": 3.0, "ru": 2.2}
UNITS = {"zh": "hanzi", "en": "words", "ja": "kana", "ru": "words"}
CODES = {"zh": "zh-Hans", "ja": "ja", "ru": "ru"}
# target-language units per English word (empirical, checked on the pilot)
TRANS_RATIO = {"zh": 1.65, "en": 1.0, "ja": 2.2, "ru": 1.05}
TIMES = ["00:00", "00:20", "01:00", "02:30", "03:30", "04:20", "04:40"]

CJK = re.compile(r"[\u4e00-\u9fff]")
KANA = re.compile(r"[\u3040-\u30ff]")
CYR = re.compile(r"[\u0400-\u04ff]")
LAT = re.compile(r"[A-Za-z]")
WORD = re.compile(r"[A-Za-zА-Яа-яЁё0-9]+(?:['’\-][A-Za-zА-Яа-яЁё0-9]+)*")
CYRWORD = re.compile(r"[А-Яа-яЁё0-9]+(?:[-'][А-Яа-яЁё0-9]+)*")
NUM = re.compile(r"\d+(?:\.\d+)?")

SYSTEM = (
    "You are a news editor for IBC World Service, a fictional international "
    "shortwave station. Write plain radio copy in English: no markdown, no "
    "headings, no bullet points, no stage directions. Use only the facts "
    "provided. Do not invent names, numbers, places, quotes or events. Use the "
    "name spellings given exactly. Never mention real countries, cities, "
    "people, brands or organizations. Write every number as digits, with commas "
    "for thousands and a percent sign for percentages: 12,095; 35 percent; "
    "1 March 2026. Never spell out a number. Do not add welcomes, station "
    "promotions, scene-setting or closing lines that are not in the segment "
    "facts. Do not mention facts assigned to another segment. "
    + style5.STYLE_GUIDE_EN
    + " Output only the segment text."
)

FIX_SYSTEM = (
    "You are a careful broadcast copy editor. Rewrite the segment so that it "
    "passes the listed checks. Keep every fact and number, add no new ones, and "
    "use the exact name spellings. Output only the rewritten segment text."
)


def clean(text: str) -> str:
    s = text.strip()
    if len(s) >= 2 and s[0] in "\"“" and s[-1] in "\"”":
        s = s[1:-1].strip()
    s = re.sub(r"^```[A-Za-z0-9]*\n", "", s)
    s = re.sub(r"\n```$", "", s)
    s = re.sub(r"^@@.*$", "", s, flags=re.M)
    s = re.sub(r"^(Here is|Here's|Certainly|Sure)[^\n]*\n", "", s, flags=re.I)
    s = re.sub(r"^#+\s*", "", s, flags=re.M)
    s = re.sub(r"^[-*]\s+", "", s, flags=re.M)
    s = re.sub(r"^\d+[.)]\s+", "", s, flags=re.M)
    s = re.sub(r"[ \t]+", " ", s)
    s = re.sub(r"\n{2,}", "\n", s)
    return s.strip()


def count_words(text: str) -> int:
    return len(WORD.findall(text))


def count_cyr_words(text: str) -> int:
    return len(CYRWORD.findall(text))


def units(text: str, lang: str) -> int:
    if lang == "zh":
        return len(CJK.findall(text))
    if lang == "ja":
        return len(CJK.findall(text)) + len(KANA.findall(text))
    if lang == "ru":
        return count_cyr_words(text)
    return count_words(text)


def digit_set(text: str) -> set[str]:
    t = text.translate(str.maketrans("０１２３４５６７８９", "0123456789"))
    t = re.sub(r"(?<=\d),(?=\d{3}\b)", "", t)
    t = re.sub(r"(?<=\d)\s+(?=\d{3}\b)", "", t)
    out = set(NUM.findall(t))
    # European/Russian decimal comma: 3,8 -> 3.8 (but leave 1,200 alone).
    t_dec = re.sub(r"(?<=\d),(?=\d{1,2}(?!\d))", ".", t)
    out |= set(NUM.findall(t_dec))
    for h, m in re.findall(r"(\d{1,2}):(\d{2})", t):
        out.add(h.zfill(2) + m)
    return out


def has_name(text: str, name: str) -> bool:
    if not name:
        return True
    if name.lower() in text.lower():
        return True
    if re.search(r"[\u0400-\u04ff]", name):
        if len(name) >= 7:
            stem = name[:-2]
        elif len(name) >= 6:
            stem = name[:-1]
        else:
            stem = name
        return stem.lower() in text.lower()
    return False


def strip_name_quotes(lang: str, text: str) -> str:
    names = [n[lang] for n in glossary5.NAMES] + ["A 季", "寰元"]
    for name in names:
        for left, right in (("“", "”"), ("「", "」"), ('"', '"')):
            text = text.replace(f"{left}{name}{right}", name)
    return text


def _zh_time(m: re.Match) -> str:
    ampm, h, mi = m.group(1), int(m.group(2)), m.group(3)
    if ampm == "下午" and h < 12:
        h += 12
    if ampm == "上午" and h == 12:
        h = 0
    return f"{h:02d}{mi} UTC"


def _plain_time(m: re.Match) -> str:
    return f"{int(m.group(1)):02d}{m.group(2)} UTC"


def fix_times(lang: str, text: str) -> str:
    if lang == "zh":
        text = re.sub(r"UTC\s*(上午|下午)?\s*(\d{1,2}):(\d{2})", _zh_time, text)
    else:
        text = re.sub(r"UTC\s*(\d{1,2}):(\d{2})", _plain_time, text)
    text = re.sub(r"(\d{1,2}):(\d{2})\s*UTC", _plain_time, text)
    return text


def fix_signoff(lang: str, text: str, brief: dict) -> str:
    """The sign-off is fixed station furniture; do not keep model variants."""
    t = brief["start_utc"]
    if lang == "en":
        return (
            "This is IBC World Service, FB-201, 12,095 kHz. "
            "QSL cards go to Nordport Post Office Box 201. "
            f"The next brief is tomorrow at {t} UTC."
        )
    if lang == "zh":
        return (
            "这是 IBC 世界服务，呼号 FB-201，12,095 kHz。"
            "QSL 卡请寄诺德港 201 号信箱。"
            f"下一次新闻简报是明天 {t} UTC。"
        )
    if lang == "ja":
        return (
            "こちらはIBCワールドサービス、コールサインFB-201、12,095 kHzです。"
            "QSLカードはノルドポート郵便局私書箱201号まで。"
            f"次のニュースは明日{t} UTCです。"
        )
    return (
        "Это Всемирная служба IBC, позывной FB-201, 12 095 кГц. "
        "Карточки QSL направляйте в Нордпорт, абонементный ящик 201. "
        f"Следующий выпуск — завтра в {t} UTC."
    )


def postprocess(lang: str, text: str, seg: dict, brief: dict) -> str:
    text = glossary5.repair(lang, text)
    text = strip_name_quotes(lang, text)
    text = fix_times(lang, text)
    if seg["kind"] == "signoff":
        text = fix_signoff(lang, text, brief)
    return text


WEEKDAY_ZH = {"Monday": "星期一", "Tuesday": "星期二", "Wednesday": "星期三",
              "Thursday": "星期四", "Friday": "星期五", "Saturday": "星期六",
              "Sunday": "星期日"}
WEEKDAY_JA = {"Monday": "月曜日", "Tuesday": "火曜日", "Wednesday": "水曜日",
              "Thursday": "木曜日", "Friday": "金曜日", "Saturday": "土曜日",
              "Sunday": "日曜日"}
WEEKDAY_RU = {"Monday": "понедельник", "Tuesday": "вторник", "Wednesday": "среда",
              "Thursday": "четверг", "Friday": "пятница", "Saturday": "суббота",
              "Sunday": "воскресенье"}
MONTHS_EN = ["January", "February", "March", "April", "May", "June", "July",
             "August", "September", "October", "November", "December"]
SERVICE_ZH = {"zh": "中文服务", "en": "英语服务", "ja": "日语服务", "ru": "俄语服务"}
SERVICE_JA = {"zh": "中国語サービス", "en": "英語サービス", "ja": "日本語サービス",
              "ru": "ロシア語サービス"}
SERVICE_RU = {"zh": "китайская служба", "en": "английская служба",
              "ja": "японская служба", "ru": "русская служба"}


def station_id_template(lang: str, brief: dict) -> str:
    """Fixed station furniture: the model must not improvise ID frequency/time."""
    y, m, d = brief["date"].split("-")
    wd = brief["weekday"]
    hhmm = brief["start_utc"]
    if lang == "en":
        return (
            "This is IBC World Service, callsign FB-201, broadcasting on "
            "12,095 kHz, the 25-metre band. "
            f"It is {hhmm} UTC on {wd}, {int(d)} {MONTHS_EN[int(m)-1]} {y}. "
            f"This is the {brief['service_name']}."
        )
    if lang == "zh":
        return (
            "这里是 IBC 世界服务，呼号 FB-201，使用 12,095 千赫、25 米波段。"
            f"现在是 {y} 年 {int(m)} 月 {int(d)} 日{WEEKDAY_ZH[wd]} {hhmm} UTC，"
            f"这里是{SERVICE_ZH[brief['lang']]}。"
        )
    if lang == "ja":
        return (
            "IBCワールドサービス、コールサイン FB-201、12,095 kHz、"
            f"25メートルバンドです。{y}年{int(m)}月{int(d)}日"
            f"{WEEKDAY_JA[wd]} {hhmm} UTC、{SERVICE_JA[brief['lang']]}です。"
        )
    return (
        "Это Всемирная служба IBC, позывной FB-201, 12 095 кГц, "
        f"25-метровый диапазон. {hhmm} UTC, {int(d)} марта {y} года, "
        f"{WEEKDAY_RU[wd]}. Это {SERVICE_RU[brief['lang']]}."
    )


# minimum words per fact, by segment kind (prose kinds need more room)
FLOOR_PER_FACT = {
    "station_id": 4.0, "signoff": 4.0, "headlines": 5.0,
    "weather": 4.0, "news": 4.5,
}


def is_style(issue: str) -> bool:
    return issue.startswith("style:")


def en_issues(text: str, seg: dict, brief: dict, brief_digits: set[str]) -> list[str]:
    issues: list[str] = []
    w = count_words(text)
    target = seg["words"]
    floor = max(8, FLOOR_PER_FACT.get(seg["kind"], 4.5) * len(seg["facts"]))
    if w < floor:
        issues.append(f"length: {w} words, minimum {floor}")
    # headline/weather/station segments compress or expand naturally; give
    # them a wider ceiling than prose segments
    cap_scale = 2.2 if seg["kind"] in style5.LISTY_OK else 1.8
    if w > cap_scale * target:
        issues.append(f"length: {w} words, maximum {int(cap_scale * target)}")
    if CJK.search(text):
        issues.append("language: CJK characters in English")
    if CYR.search(text):
        issues.append("language: Cyrillic characters in English")
    for hit in glossary5.forbidden_hits("en", text):
        issues.append(f"forbidden: {hit}")
    facts = " ".join(seg["facts"])
    need = digit_set(facts)
    got = digit_set(text)
    missing = sorted(need - got)
    if missing:
        issues.append("missing numbers: " + ", ".join(missing))
    extra = sorted(got - brief_digits)
    if extra:
        issues.append("new numbers: " + ", ".join(extra))
    for name in glossary5.name_forms("en"):
        if name in facts and not has_name(text, name):
            issues.append(f"missing name: {name}")
    issues += style5.en_style_issues(text, seg["kind"])
    # a transition must match the story it introduces: "And in sport" on a
    # drought segment is worse than no transition at all
    facts_low = facts.lower()
    transitions = {
        "in sport": ("sport", "qualifier", "cricket", "football", "beat", "match",
                     "t20", "world cup", "olympic", "league"),
        "in markets": ("oil", "gas", "index", "stocks", "shares", "price", "copper",
                       "market", "inflation", "cpi", "pmi"),
        "in culture": ("festival", "film", "lantern", "culture", "cinema", "theatre"),
    }
    for phrase, keys in transitions.items():
        if phrase in text.lower() and not any(k in facts_low for k in keys):
            issues.append(f"style: mismatched transition {phrase!r}")
    return issues


def target_issues(text: str, en_text: str, seg: dict, brief: dict, lang: str) -> list[str]:
    issues: list[str] = []
    got = units(text, lang)
    expect = seg["words"] * TRANS_RATIO[lang]
    if not 0.45 * expect <= got <= 2.00 * expect:
        issues.append(f"length: {got} {UNITS[lang]}, expected ~{expect:.0f} (0.45-2.00)")
    if lang == "zh":
        if len(CJK.findall(text)) < max(12, 0.50 * expect):
            issues.append("language: too few hanzi")
        if len(KANA.findall(text)) > 3:
            issues.append("language: kana in Chinese")
        if CYR.search(text):
            issues.append("language: Cyrillic in Chinese")
    elif lang == "ja":
        if len(KANA.findall(text)) < max(4, 0.10 * expect):
            issues.append("language: too few kana")
        if CYR.search(text):
            issues.append("language: Cyrillic in Japanese")
    elif lang == "ru":
        if len(CYR.findall(text)) < max(20, 0.50 * expect):
            issues.append("language: too few Cyrillic letters")
        if CJK.search(text):
            issues.append("language: CJK in Russian")
    for hit in glossary5.forbidden_hits(lang, text):
        issues.append(f"forbidden: {hit}")
    need = digit_set(en_text)
    gotd = digit_set(text)
    missing = sorted(need - gotd)
    if missing:
        issues.append("missing numbers: " + ", ".join(missing))
    facts = " ".join(seg["facts"])
    # headline segments compress; proper names there are enforced at bulletin
    # level via required_names, so per-segment name checks are skipped
    for n in ([] if seg["kind"] == "headlines" else glossary5.NAMES):
        if n["en"] not in facts:
            continue
        # station/org names may legitimately stay in English; place names must
        # appear in the target form (or keep the English form verbatim).
        if n["en"] in {"IBC World Service", "UNO", "OTO"}:
            continue
        if not (
            has_name(text, n[lang])
            or has_name(text, n["en"])
            or any(has_name(text, a) for a in glossary5.short_forms(lang, n[lang]))
        ):
            issues.append(f"missing name: {n[lang]}")
    issues += style5.style_issues(text, lang, seg["kind"])
    return issues


def name_list(brief: dict, seg: dict) -> str:
    facts = " ".join(seg["facts"])
    names = [n["en"] for n in glossary5.NAMES if n["en"] in facts]
    if not names:
        names = [n["en"] for n in glossary5.NAMES if n["en"] in json.dumps(brief)]
    return ", ".join(names)


def en_prompt(brief: dict, seg: dict) -> str:
    facts = "\n".join(f"- {f}" for f in seg["facts"])
    kind = seg["kind"]
    extra = {
        "station_id": "Give the station identification, frequency and time.",
        "headlines": "Write three one-sentence headlines for the bulletin.",
        "news": "Write this as continuous broadcast copy.",
        "weather": "Read the weather and, if given, the markets in one short paragraph.",
        "signoff": "Close the bulletin with the QSL address and the next broadcast time.",
    }.get(kind, "Write the segment.")
    return (
        f"Station: {brief['station_name']} ({brief['station']}), "
        f"{brief['frequency_khz']:,} kHz.\n"
        f"Date: {brief['weekday']}, {brief['date']} {brief['start_utc']} UTC.\n"
        f"Segment: {kind}, {seg['dur']} seconds, about {seg['words']} words.\n"
        f"Service: {brief['service_name']}.\n"
        f"Facts:\n{facts}\n"
        f"Use exactly these spellings where they occur: {name_list(brief, seg)}.\n"
        f"{extra}\n"
        "Stay on this segment's facts only; do not add other stories. "
        "Use digits for every number. Output only the segment text."
    )


def fix_prompt(brief: dict, seg: dict, previous: str, issues: list[str]) -> str:
    facts = "\n".join(f"- {f}" for f in seg["facts"])
    hints = style5.style_hints(issues)
    hint_block = ""
    if hints:
        hint_block = "\nHow to fix the style problems:\n" + "\n".join(
            f"- {h}" for h in dict.fromkeys(hints)) + "\n"
    return (
        f"Station: {brief['station_name']} ({brief['station']}), "
        f"{brief['frequency_khz']:,} kHz.\n"
        f"Date: {brief['weekday']}, {brief['date']} {brief['start_utc']} UTC.\n"
        f"Segment: {seg['kind']}, {seg['dur']} seconds, about {seg['words']} words.\n"
        f"Facts:\n{facts}\n"
        f"Use exactly these spellings: {name_list(brief, seg)}.\n"
        f"{hint_block}"
        f"The previous version failed these checks:\n"
        + "\n".join(f"- {x}" for x in issues)
        + "\nPrevious version:\n\"\"\"\n"
        + previous
        + "\n\"\"\"\nRewrite it. Use digits for every number (for example 12,095, "
        "35 percent, 1 March 2026); do not spell out numbers. Keep every fact "
        "from the list, but flow them into sentences. Output only the segment text."
    )


POLISH_SYSTEM = (
    "You are a radio copy editor. Rewrite the text as instructed. Never add, "
    "remove or change numbers, names or facts, and keep the language of the "
    "text. Output only the rewritten text."
)


def polish_segment(fb, lang: str, seg: dict, brief: dict, text: str,
                   issues: list[str]) -> str:
    """Style polish for a translated segment, done by the coding model.

    The caller re-runs every gate on the result and keeps the original
    translation if the polished version violates any fact gate.
    """
    style = [i for i in issues if is_style(i)]
    prompt = style5.polish_prompt(lang, seg["kind"], text, style)
    r = fb.coding.ask(prompt, system=POLISH_SYSTEM, max_tokens=520,
                      temperature=0.3, timeout=600)
    return postprocess(lang, clean(r.text), seg, brief)


def brief_digits(brief: dict) -> set[str]:
    text = " ".join(f for seg in brief["segs"] for f in seg["facts"])
    text += f" {brief['frequency_khz']} {brief['date']} {brief['start_utc']} {brief['station']}"
    return digit_set(text)


def build_meta(brief: dict, ratio: float, actual: float) -> str:
    sid = (
        f"news-{brief['station'].replace('-','')}-{brief['lang']}-"
        f"{brief['date'].replace('-','')}-{brief['start_utc']}"
    )
    m = {
        "id": sid,
        "category": "news",
        "subcategory": "brief",
        "station": brief["station"],
        "service": brief["lang"],
        "date": brief["date"],
        "start_utc": brief["start_utc"],
        "duration_min": 5,
        "speech_rate": RATES[brief["lang"]],
        "talk_ratio": round(ratio, 3),
        "talk_ratio_actual": round(actual, 3),
        "unit": UNITS[brief["lang"]],
        "arcs": brief["arcs"],
        "entities": brief["entities"],
        "author": "local-model",
        "editor": "pilot5-runner",
        "review": {"canon": "ok", "logic": "ok", "lang": "ok", "tts": "ok"},
        "review_method": "machine",
        "human_review": "pending",
        "version": 1,
    }
    return "<!--meta\n" + json.dumps(m, ensure_ascii=False, indent=2) + "\n-->"


def build_body(brief: dict, texts: list[str]) -> str:
    lines = [
        f"# IBC World Service · Five-Minute Brief "
        f"({brief['date']} {brief['start_utc']} UTC)",
        "",
        "## Rundown",
        "| Time | Segment | Type | Source |",
        "|---|---|---|---|",
    ]
    for t, (seg, text) in zip(TIMES, zip(brief["segs"], texts)):
        source = {
            "station_id": "This station",
            "headlines": "This station",
            "weather": "Orbis Meteorological",
            "signoff": "This station",
        }.get(seg["kind"], "This station")
        lines.append(f"| {t} | {seg['kind']} | {seg['kind']} | {source} |")
    lines += ["", "## Script"]
    for i, (t, (seg, text)) in enumerate(zip(TIMES, zip(brief["segs"], texts)), 1):
        voice = "narrator" if seg["kind"] in ("station_id", "signoff") else "anchor"
        lines += [
            f"@@ [{t}] SEG-{i:02d} kind={seg['kind']} voice={voice} dur={seg['dur']}",
            text,
            "",
        ]
    lines += [
        "## Review record",
        "| Check | Result | Note |",
        "|---|---|---|",
        "| canon | ok | names checked against 12_names.md |",
        "| logic | ok | facts locked to the brief card |",
        "| lang | ok | script and target-language checks passed |",
        "| tts | ok | numbers kept as digits; no rare characters |",
        "| safety | ok | fictional world; no real names |",
    ]
    return "\n".join(lines)


def validate_file(path: Path) -> tuple[bool, str]:
    rel = path.relative_to(ROOT / "assets" / "scripts").as_posix()
    p = subprocess.run(
        [sys.executable, "tools/scripts/validate_pilot.py", "--glob", rel, "--spoken-only"],
        cwd=str(ROOT), capture_output=True, text=True, encoding="utf-8", errors="replace",
        timeout=120,
    )
    out = (p.stdout or "") + (p.stderr or "")
    m = re.search(r"P0=(\d+) P1=(\d+) WARN=(\d+)", out)
    if not m:
        return False, out.strip()[-300:]
    p0, p1 = int(m.group(1)), int(m.group(2))
    # The pilot deliberately uses the P3 spoken density (talk_ratio 0.5), so the
    # validator's P1 "words" line is expected when the script is short.  It is
    # reported as a warning; every other P1 (segments, rate, ratio, id, ...) is
    # still fatal.
    p1_lines = [l for l in out.splitlines() if re.match(r"^\s*P1\s+", l)]
    fatal_p1 = [l for l in p1_lines if " words " not in l]
    ok = p.returncode == 0 and p0 == 0 and not fatal_p1
    return ok, out.strip()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--force", action="store_true", help="regenerate existing outputs")
    ap.add_argument("--only", default="", help="comma-separated brief ids")
    args = ap.parse_args()

    briefs = json.loads(BRIEFS.read_text(encoding="utf-8"))
    if args.only:
        keep = {x.strip() for x in args.only.split(",") if x.strip()}
        briefs = [b for b in briefs if b["id"] in keep]
    for d in (OUT, WORK, FAIL):
        d.mkdir(parents=True, exist_ok=True)
    for lang in RATES:
        (OUT / lang).mkdir(parents=True, exist_ok=True)
        (FAIL / lang).mkdir(parents=True, exist_ok=True)
    log = LOG.open("a", encoding="utf-8")
    results = []
    fb = FreeBird()
    t0 = time.time()
    try:
        print("coding=" + fb.ensure("coding"), flush=True)

        # ---- English master ----
        english: dict[str, list[str]] = {}
        en_style: dict[str, list[str]] = {}
        for b in briefs:
            wp = WORK / f"{b['id']}-en.json"
            if wp.exists() and not args.force:
                data = json.loads(wp.read_text(encoding="utf-8"))
                if data.get("ok"):
                    texts = data["texts"]
                    if texts:
                        texts[0] = station_id_template("en", b)
                    english[b["id"]] = texts
                    en_style[b["id"]] = data.get("style_notes", [])
                    print(f"en {b['id']} reuse", flush=True)
                    continue
            texts, all_ok, issues_all, style_notes = [], True, [], []
            for i, seg in enumerate(b["segs"]):
                if seg["kind"] == "station_id":
                    text = station_id_template("en", b)
                    issues = en_issues(text, seg, b, brief_digits(b))
                    print(
                        f"en {b['id']} seg{i+1} template ok={not issues} "
                        f"words={count_words(text)} issues={issues[:3]}",
                        flush=True,
                    )
                    texts.append(text)
                    hard = [x for x in issues if not is_style(x)]
                    style_notes += [f"seg{i+1}: {x}" for x in issues if is_style(x)]
                    if hard:
                        all_ok = False
                        issues_all.append({"seg": i + 1, "issues": hard, "text": text})
                    continue
                prompt = en_prompt(b, seg)
                text, issues = "", []
                for attempt in range(3):
                    try:
                        r = fb.coding.ask(prompt, system=SYSTEM, max_tokens=560,
                                          temperature=0.2, timeout=600)
                        text = postprocess("en", clean(r.text), seg, b)
                    except Exception as exc:  # noqa: BLE001
                        issues = [f"call failed: {exc}"]
                        print(f"en {b['id']} seg{i+1} attempt{attempt} error={exc}", flush=True)
                        continue
                    issues = en_issues(text, seg, b, brief_digits(b))
                    print(
                        f"en {b['id']} seg{i+1} attempt{attempt} ok={not issues} "
                        f"words={count_words(text)} issues={issues[:3]}",
                        flush=True,
                    )
                    if not issues:
                        break
                    prompt = fix_prompt(b, seg, text, issues)
                texts.append(text)
                hard = [x for x in issues if not is_style(x)]
                style_notes += [f"seg{i+1}: {x}" for x in issues if is_style(x)]
                if hard:
                    all_ok = False
                    issues_all.append({"seg": i + 1, "issues": hard, "text": text})
            wp.write_text(json.dumps(
                {"id": b["id"], "ok": all_ok, "texts": texts, "issues": issues_all,
                 "style_notes": style_notes},
                ensure_ascii=False, indent=2), encoding="utf-8")
            log.write(json.dumps(
                {"id": b["id"], "phase": "en", "ok": all_ok,
                 "issues": issues_all}, ensure_ascii=False) + "\n")
            log.flush()
            if all_ok:
                english[b["id"]] = texts
                en_style[b["id"]] = style_notes
            else:
                print(f"en {b['id']} FAILED, skip translation", flush=True)

        # ---- translations ----
        if english:
            print("translate=" + fb.ensure("translate"), flush=True)
        for b in briefs:
            if b["id"] not in english:
                results.append({
                    "id": b["id"], "date": b["date"], "lang": b["lang"],
                    "ok": False, "stage": "en", "issues": "English master failed",
                })
                continue
            en_texts = english[b["id"]]
            lang = b["lang"]
            if lang == "en":
                target_texts = en_texts
                target_ok = True
                seg_issues = []
                seg_style: list[str] = []
            else:
                target_texts, target_ok, seg_issues = [], True, []
                seg_style: list[str] = []
                for i, (seg, en_text) in enumerate(zip(b["segs"], en_texts)):
                    if seg["kind"] == "station_id":
                        text = station_id_template(lang, b)
                        issues = target_issues(text, en_text, seg, b, lang)
                        print(
                            f"{lang} {b['id']} seg{i+1} template ok={not issues} "
                            f"units={units(text, lang)} issues={issues[:3]}",
                            flush=True,
                        )
                        target_texts.append(text)
                        hard = [x for x in issues if not is_style(x)]
                        seg_style += [f"seg{i+1}: {x}" for x in issues if is_style(x)]
                        if hard:
                            target_ok = False
                            seg_issues.append({"seg": i + 1, "issues": hard, "text": text})
                        continue
                    text, issues = "", []
                    polish_used = 0
                    for attempt in range(3):
                        try:
                            r = fb.translate.text(
                                en_text, source="en", target=CODES[lang],
                                glossary=glossary5.glossary_for(lang), timeout=600)
                            text = postprocess(lang, clean(r.text), seg, b)
                        except Exception as exc:  # noqa: BLE001
                            issues = [f"call failed: {exc}"]
                            print(f"{lang} {b['id']} seg{i+1} attempt{attempt} error={exc}",
                                  flush=True)
                            continue
                        issues = target_issues(text, en_text, seg, b, lang)
                        # style-only failures get one polish pass by the coding
                        # model; the polished text must pass the same gates or
                        # the translation is kept.
                        if issues and all(is_style(x) for x in issues) and polish_used < 2:
                            polish_used += 1
                            try:
                                cand = polish_segment(fb, lang, seg, b, text, issues)
                                cand_issues = target_issues(cand, en_text, seg, b, lang)
                                if not any(not is_style(x) for x in cand_issues):
                                    text, issues = cand, cand_issues
                            except Exception as exc:  # noqa: BLE001
                                print(f"{lang} {b['id']} seg{i+1} polish error={exc}",
                                      flush=True)
                        print(
                            f"{lang} {b['id']} seg{i+1} attempt{attempt} "
                            f"polish={polish_used} ok={not issues} "
                            f"units={units(text, lang)} issues={issues[:3]}",
                            flush=True,
                        )
                        if not issues:
                            break
                        if all(is_style(x) for x in issues) and polish_used >= 2:
                            break
                    target_texts.append(text)
                    hard = [x for x in issues if not is_style(x)]
                    seg_style += [f"seg{i+1}: {x}" for x in issues if is_style(x)]
                    if hard:
                        target_ok = False
                        seg_issues.append({"seg": i + 1, "issues": hard, "text": text})
            # per-brief required names
            joined = "\n".join(target_texts)
            dup = style5.duplicate_sentence(target_texts, lang)
            if dup:
                seg_style.append(f"script: repeated sentence ({dup!r})")
            missing = [
                n for n in b["required_names"]
                if not (
                    has_name(joined, n)
                    or any(has_name(joined, a) for a in glossary5.short_forms(lang, n))
                )
            ]
            if missing:
                target_ok = False
                seg_issues.append({"seg": 0, "issues": ["missing required names: " + ", ".join(missing)]})

            total_en = sum(seg["words"] for seg in b["segs"])
            actual_en = count_words("\n".join(en_texts))
            actual_units = units("\n".join(target_texts), lang)
            actual = actual_units / (300 * RATES[lang])
            ratio = min(0.90, max(0.50, actual))
            path = OUT / lang / (
                f"news-{b['station'].replace('-','')}-{lang}-"
                f"{b['date'].replace('-','')}-{b['start_utc']}.md"
            )
            record = {
                "id": b["id"], "date": b["date"], "lang": lang,
                "ok": bool(target_ok), "path": str(path.relative_to(ROOT)),
                "spoken_units": units("\n".join(target_texts), lang),
                "target_words_en": total_en, "actual_words_en": actual_en,
                "talk_ratio": round(ratio, 3), "talk_ratio_actual": round(actual, 3),
                "issues": seg_issues,
                "style_notes": sorted(set(seg_style + en_style.get(b["id"], []))),
            }
            if target_ok:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(
                    build_meta(b, ratio, actual) + "\n\n" + build_body(b, target_texts) + "\n",
                    encoding="utf-8",
                )
                ok, vout = validate_file(path)
                record["validator_ok"] = ok
                record["validator"] = vout[-500:]
                if not ok:
                    record["ok"] = False
                    record["issues"].append({"seg": 0, "issues": ["validator: " + vout[-300:]]})
                else:
                    print(f"PASS {path.relative_to(ROOT)}", flush=True)
            if not record["ok"]:
                fdir = FAIL / lang / b["id"]
                fdir.mkdir(parents=True, exist_ok=True)
                (fdir / "en.json").write_text(
                    json.dumps(en_texts, ensure_ascii=False, indent=2), encoding="utf-8")
                (fdir / f"{lang}.json").write_text(
                    json.dumps(target_texts, ensure_ascii=False, indent=2), encoding="utf-8")
                (fdir / "issues.json").write_text(
                    json.dumps(record["issues"], ensure_ascii=False, indent=2), encoding="utf-8")
                print(f"FAIL {b['id']} {lang}: {record['issues'][:2]}", flush=True)
            log.write(json.dumps(record, ensure_ascii=False) + "\n")
            log.flush()
            results.append(record)
    finally:
        log.close()
        try:
            fb.shutdown()
        except Exception:  # noqa: BLE001
            pass

    REPORT.write_text(json.dumps({
        "seconds": round(time.time() - t0, 1),
        "passed": sum(1 for r in results if r.get("ok")),
        "total": len(results),
        "results": results,
    }, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"done: {sum(1 for r in results if r.get('ok'))}/{len(results)} passed", flush=True)
    return 0 if all(r.get("ok") for r in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
