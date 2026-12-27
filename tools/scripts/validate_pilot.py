#!/usr/bin/env python3
"""P1 pilot validator for Freebird HF broadcast scripts.

Checks metadata, station/language/date, duration vs speech rate, segment
duration sum, banned real-world terms, review records, and basic broadcast
sign-on/off presence. It never edits scripts.
"""
from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys
from dataclasses import dataclass, field

ROOT = pathlib.Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "assets" / "scripts"
CANON = SCRIPTS / "_meta" / "canon.json"
BANNED = pathlib.Path(__file__).resolve().parent / "banned.txt"

META_RE = re.compile(r"<!--meta\s*(\{.*?\})\s*-->", re.S)
SEG_RE = re.compile(r"^@@\s*\[(\d{1,2}):(\d{2})\]\s+\S+\s+kind=([a-z_]+).*?\bdur=(\d+)", re.M)
CJK_RE = re.compile(r"[\u4e00-\u9fff]")
KANA_RE = re.compile(r"[\u3040-\u30ff]")
WORD_RE = re.compile(r"[A-Za-zА-Яа-яЁё0-9]+(?:['’\-][A-Za-zА-Яа-яЁё0-9]+)*")


@dataclass
class Issue:
    level: str  # P0 / P1 / WARN
    code: str
    message: str


@dataclass
class Result:
    path: pathlib.Path
    meta: dict = field(default_factory=dict)
    issues: list[Issue] = field(default_factory=list)

    @property
    def p0(self) -> list[Issue]:
        return [i for i in self.issues if i.level == "P0"]

    @property
    def p1(self) -> list[Issue]:
        return [i for i in self.issues if i.level == "P1"]


def load_canon() -> dict:
    return json.loads(CANON.read_text(encoding="utf-8"))


def load_banned() -> list[str]:
    if not BANNED.exists():
        return []
    out = []
    for line in BANNED.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            out.append(line)
    return out


def count_units(text: str, unit: str) -> int:
    if unit == "hanzi":
        return len(CJK_RE.findall(text))
    if unit == "kana":
        return len(CJK_RE.findall(text)) + len(KANA_RE.findall(text))
    if unit == "words":
        return len(WORD_RE.findall(text))
    return len(re.sub(r"\s", "", text))


def split_meta(text: str) -> tuple[dict | None, str]:
    m = META_RE.search(text)
    if not m:
        return None, text
    try:
        return json.loads(m.group(1)), text[m.end() :]
    except json.JSONDecodeError:
        return None, text[m.end() :]


def check_one(path: pathlib.Path, canon: dict, banned: list[str],
              spoken_only: bool = False, allow_pending: bool = False) -> Result:
    r = Result(path)
    raw = path.read_text(encoding="utf-8")
    meta, body = split_meta(raw)
    if meta is None:
        r.issues.append(Issue("P0", "meta", "missing or invalid <!--meta {json} --> block"))
        return r
    r.meta = meta

    required = [
        "id", "category", "subcategory", "station", "service", "date",
        "start_utc", "duration_min", "speech_rate", "talk_ratio", "unit",
        "entities", "author", "editor", "review", "version",
    ]
    for key in required:
        if key not in meta:
            r.issues.append(Issue("P0", "schema", f"missing field: {key}"))

    sid = str(meta.get("id", ""))
    cat = str(meta.get("category", ""))
    if not re.match(r"^(news|lang|cult|life|rel|serv)-[A-Z0-9]+-[a-z]{2}-202603\d{2}-\d{4}$", sid):
        r.issues.append(Issue("P0", "id", f"bad id: {sid}"))

    stations = {s["id"]: s for s in canon.get("stations", [])}
    st = stations.get(str(meta.get("station")))
    if not st:
        r.issues.append(Issue("P0", "station", f"unknown station: {meta.get('station')}"))

    service = str(meta.get("service", ""))
    if cat == "lang":
        target = str(meta.get("target", ""))
        medium = str(meta.get("medium", ""))
        if target not in canon.get("teaching_languages", []):
            r.issues.append(Issue("P0", "language", f"target not allowed: {target}"))
        if medium not in ["zh", "en", "ja", "ru"]:
            r.issues.append(Issue("P0", "language", f"medium not allowed: {medium}"))
    else:
        if service not in ["zh", "en", "ja", "ru"]:
            r.issues.append(Issue("P0", "language", f"service not allowed: {service}"))
        lang_name = {"zh": "中文", "en": "英语", "ja": "日语", "ru": "俄语"}.get(service, service)
        if st and lang_name not in str(st.get("languages", "")) and service not in str(st.get("languages", "")):
            r.issues.append(Issue("WARN", "station_lang", f"{st['id']} may not broadcast {service}"))

    date = str(meta.get("date", ""))
    if not re.match(r"^2026-03-(0[1-9]|[12]\d|3[01])$", date):
        r.issues.append(Issue("P0", "date", f"date out of canonical month: {date}"))

    try:
        dur = float(meta.get("duration_min", 0))
        rate = float(meta.get("speech_rate", 0))
        ratio = float(meta.get("talk_ratio", 0))
    except (TypeError, ValueError):
        r.issues.append(Issue("P0", "number", "duration/rate/ratio must be numeric"))
        return r

    if cat == "news":
        min_dur = 5 if meta.get("subcategory") == "brief" else 15
        if not (min_dur <= dur <= 60):
            r.issues.append(Issue("P0", "duration", f"news duration out of {min_dur}-60: {dur}"))
    if cat in ("lang", "cult", "life") and not (10 <= dur <= 60):
        r.issues.append(Issue("P0", "duration", f"{cat} duration out of 10-60: {dur}"))
    if cat == "rel" and not (5 <= dur <= 60):
        r.issues.append(Issue("P0", "duration", f"rel duration out of 5-60: {dur}"))
    if cat == "serv" and not (5 <= dur <= 30):
        r.issues.append(Issue("P0", "duration", f"serv duration out of 5-30: {dur}"))
    if not (2.0 <= rate <= 3.5):
        r.issues.append(Issue("P0", "rate", f"speech_rate out of 2.0-3.5: {rate}"))
    if not (0.5 <= ratio <= 1.0):
        r.issues.append(Issue("P0", "ratio", f"talk_ratio out of 0.5-1.0: {ratio}"))

    unit = str(meta.get("unit", ""))
    unit_body = body
    if spoken_only:
        unit_body = body.split("## Script", 1)[-1].split("## Review", 1)[0]
        unit_body = re.sub(r"^@@.*$", "", unit_body, flags=re.M)
    n = count_units(unit_body, unit)
    expected = dur * 60 * rate * ratio
    if expected > 0:
        err = abs(n - expected) / expected
        if err > 0.12:
            r.issues.append(
                Issue("P1", "words", f"unit count {n}, expected ~{expected:.0f} (err {err:.0%})")
            )
    meta["_unit_count"] = n

    segs = SEG_RE.findall(body)
    if not segs:
        r.issues.append(Issue("P0", "segments", "no @@ segment markers found"))
    else:
        total = sum(int(s[3]) for s in segs)
        target = int(dur * 60)
        if abs(total - target) > max(10, int(target * 0.03)):
            r.issues.append(Issue("P1", "segments", f"segment dur sum {total}s vs {target}s"))

    review = meta.get("review")
    review_keys = ("canon", "logic", "lang", "tts")
    allowed_review = {"ok", "pending"} if allow_pending else {"ok"}
    if not isinstance(review, dict) or any(review.get(k) not in allowed_review for k in review_keys):
        detail = "ok or pending" if allow_pending else "ok"
        r.issues.append(Issue("P0", "review", f"review must be {{canon,logic,lang,tts}}={detail}"))
    elif allow_pending and any(review.get(k) == "pending" for k in review_keys):
        r.issues.append(Issue("WARN", "review", "pending (未经人工审校)"))

    low = body.lower()
    # 元宵節/元宵节 is canonical world content; the substring 日元 inside it
    # must not trip the banned scan (validator-level whitelist).
    scan_body = body.replace("元宵節", "ooo").replace("元宵节", "ooo")
    scan_low = scan_body.lower()
    for term in banned:
        if re.search(r"[A-Za-zА-Яа-яЁё]", term):
            pattern = re.compile(
                r"(?<![A-Za-zА-Яа-яЁё])" + re.escape(term) + r"(?![A-Za-zА-Яа-яЁё])",
                re.IGNORECASE,
            )
            hit = pattern.search(scan_body) is not None
        else:
            hit = term.lower() in scan_low
        if hit:
            r.issues.append(Issue("P0", "banned", f"banned term: {term}"))

    # Basic broadcast presence (warn only; validators should not over-police style).
    markers = {
        "utc": "utc" in low,
        "frequency": any(x in low for x in ("千赫", "khz", "キロヘルツ", "килогерц", "кгц")),
        "qsl": any(x in low for x in ("qsl", "信箱", "投函", "почт")),
    }
    for k, ok in markers.items():
        if not ok:
            r.issues.append(Issue("WARN", "broadcast", f"missing {k} marker"))

    for ent in meta.get("entities", []):
        if not isinstance(ent, str):
            r.issues.append(Issue("P0", "entities", "entities must be strings"))
            continue
        names = {c["zh"] for c in canon.get("countries", [])} | {c["zh"] for c in canon.get("cities", [])}
        names |= {p["zh"] for p in canon.get("people", [])} | {s["name"] for s in canon.get("stations", [])}
        names |= {p["zh"] for p in canon.get("places", [])}
        if ent not in names:
            r.issues.append(Issue("WARN", "entity", f"not in canon registry: {ent}"))

    return r


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--glob", default="**/*.md")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--spoken-only", action="store_true",
                    help="count units on the ## Script section only (exclude rundown/review tables)")
    ap.add_argument("--allow-pending", action="store_true",
                    help="accept review=<field>:pending as WARN for hand-written unreviewed drafts")
    args = ap.parse_args()

    canon = load_canon()
    banned = load_banned()
    files = sorted(p for p in SCRIPTS.glob(args.glob) if p.name not in ("PILOT.md", "README.md", "PILOT_REPORT.md"))
    if not files:
        print("no scripts found", file=sys.stderr)
        return 2

    results = [check_one(p, canon, banned, spoken_only=args.spoken_only,
                         allow_pending=args.allow_pending) for p in files]
    p0 = sum(len(r.p0) for r in results)
    p1 = sum(len(r.p1) for r in results)
    warn = sum(1 for r in results for i in r.issues if i.level == "WARN")

    if args.json:
        print(json.dumps(
            [
                {
                    "file": str(r.path.relative_to(ROOT)),
                    "id": r.meta.get("id"),
                    "p0": [i.__dict__ for i in r.p0],
                    "p1": [i.__dict__ for i in r.p1],
                    "warn": [i.__dict__ for i in r.issues if i.level == "WARN"],
                }
                for r in results
            ],
            ensure_ascii=False, indent=2,
        ))
    else:
        for r in results:
            if not r.issues:
                print(f"OK   {r.path.relative_to(SCRIPTS)}")
                continue
            print(f"{'FAIL' if r.p0 else 'WARN'} {r.path.relative_to(SCRIPTS)}")
            for i in r.issues:
                print(f"  {i.level:4} {i.code:12} {i.message}")
        print(f"\nfiles={len(results)} P0={p0} P1={p1} WARN={warn}")
    return 1 if p0 else 0


if __name__ == "__main__":
    raise SystemExit(main())
