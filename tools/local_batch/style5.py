#!/usr/bin/env python3
"""Radio-prose style rules and checkers for the 5-minute news pilot.

The rules codify `assets/world/13_style.md` §6 (news writing) and §7
(per-language style): inverted pyramid, varied sentence length, flowing
sentences instead of one-fact-per-sentence, transitions between stories,
attribution inside the sentence, plain explanatory tone.

Style issues never fail a fact gate by themselves; they drive one rewrite
attempt for the English master and one coding-model polish pass for
translations.  Residual style issues are recorded, not hidden.
"""
from __future__ import annotations

import re

# ---------------------------------------------------------------- sentences

def sentences(text: str, lang: str) -> list[str]:
    if lang in ("zh", "ja"):
        parts = re.split(r"[。！？；!?]", text)
    else:
        parts = re.split(r"(?<=[.!?])\s+", text)
    return [p.strip() for p in parts if len(p.strip()) >= 2]


def words_en(text: str) -> list[str]:
    return re.findall(r"[A-Za-z0-9]+(?:['’\-][A-Za-z0-9]+)*", text)


def words_ru(text: str) -> list[str]:
    return re.findall(r"[А-Яа-яЁё0-9]+(?:['’\-][А-Яа-яЁё0-9]+)*", text)


def chars_cjk(text: str) -> list[str]:
    return re.findall(r"[\u4e00-\u9fff]", text)


def chars_ja(text: str) -> list[str]:
    return re.findall(r"[\u4e00-\u9fff\u3040-\u30ff]", text)


# ---------------------------------------------------------------- lists

EN_BANNED = [
    "welcome to", "stay tuned", "don't go away", "do not go away",
    "thanks for listening", "thank you for listening", "we hope",
    "as we all know", "it is worth noting", "in conclusion",
    "testament", "vibrant", "delve", "tapestry", "myriad", "plethora",
    "in today's world", "navigate the", "ever-evolving", "unwavering",
    "showcasing", "fostering", "pivotal", "crucial",
]
EN_CONNECTIVES = [
    "and", "but", "while", "after", "before", "when", "as", "so",
    "still", "however", "meanwhile", "also", "with", "according to",
    "now", "then", "if", "though", "because", "by",
]

ZH_BANNED = [
    "据悉", "有关方面", "消息称", "值得一提的是", "综上所述", "总的来说",
    "欢迎收听", "敬请期待", "进行了", "作出了", "不可否认", "众所周知",
]
ZH_CONNECTIVES = [
    "而", "但", "随着", "目前", "与此同时", "此外", "其中", "由于",
    "为了", "并", "还", "也", "再", "已", "据", "为",
]

JA_BANNED = ["ご視聴", "ウェルカム", "ご清聴ありがとう", "なお、", "ちなみに"]
JA_CONNECTIVES = [
    "しかし", "一方", "その後", "また", "今後", "さらに", "現在",
    "〜とみられ", "とみられます", "模様です", "によりますと", "によると",
    "ため", "が、",
]

RU_BANNED = [
    "добро пожаловать", "оставайтесь с нами", "спасибо за внимание",
    "не вызывает сомнений", "как известно",
]
RU_CONNECTIVES = [
    "однако", "при этом", "также", "после этого", "тем временем",
    "по данным", "кроме того", "чтобы", "когда", "если", "уже", "ещё",
    "еще", "по-прежнему",
]

BANNED = {"en": EN_BANNED, "zh": ZH_BANNED, "ja": JA_BANNED, "ru": RU_BANNED}
CONNECTIVES = {
    "en": EN_CONNECTIVES, "zh": ZH_CONNECTIVES,
    "ja": JA_CONNECTIVES, "ru": RU_CONNECTIVES,
}

# segments where choppiness is fine (short facts are the format)
LISTY_OK = {"headlines", "weather", "station_id", "signoff"}

# concrete rewrite advice per style issue prefix
STYLE_HINTS = {
    "fact-list": (
        "Combine two or three facts into one sentence with connectives "
        "(\"and\", \"while\", \"after\", \"according to\"). Keep one short "
        "sentence for emphasis, then a longer one that carries two facts."
    ),
    "few connectives": (
        "Join ideas with words like \"and\", \"but\", \"while\", \"meanwhile\", "
        "\"according to\", \"after\". Flow matters more than brevity."
    ),
    "repeated sentence starts": (
        "Vary how sentences begin: lead with the place, the source, the time "
        "or a connective instead of the same subject."
    ),
    "sentences too long": (
        "Split the longest sentence into two. Keep one idea per sentence."
    ),
    "longest sentence": (
        "Split the longest sentence into two. Keep one idea per sentence."
    ),
    "banned phrase": "Remove the phrase; do not replace it with filler.",
    "not in polite form": "Rewrite every sentence in です/ます form.",
}


def style_hints(issues: list[str]) -> list[str]:
    out = []
    for x in issues:
        if not x.startswith("style:"):
            continue
        body = x[len("style:"):]
        for key, hint in STYLE_HINTS.items():
            if body.strip().startswith(key):
                out.append(hint)
                break
    return out


def _banned_hits(lang: str, text: str) -> list[str]:
    low = text.lower()
    return [b for b in BANNED[lang] if b in low]


def _connective_hits(lang: str, text: str) -> int:
    low = text.lower()
    n = 0
    for c in CONNECTIVES[lang]:
        n += len(re.findall(re.escape(c), low))
    return n


def _repeated_starts(sents: list[str], key_len: int, limit: int) -> str | None:
    starts: dict[str, int] = {}
    for s in sents:
        key = s[:key_len]
        starts[key] = starts.get(key, 0) + 1
    for key, n in starts.items():
        if n >= limit:
            return key
    return None


def _flow_issues(text: str, lang: str, wfunc) -> list[str]:
    """Choppiness / connectives / repetition, for prose segments only."""
    issues: list[str] = []
    sents = sentences(text, lang)
    if len(sents) < 3:
        return issues
    lens = [len(wfunc(s)) for s in sents]
    mean = sum(lens) / max(1, len(lens))
    # a "fact list" is many short sentences with a low mean; broadcast prose
    # mixes short and long sentences (13_style §6.2).  Accepted P3 English
    # prose averages ~16.6 words/sentence, so the mean cut is generous.
    short_cut = 9 if lang in ("en", "ru") else 12
    short_frac = sum(1 for n in lens if n < short_cut) / len(lens)
    mean_cut = 14 if lang in ("en", "ru") else 13
    if mean < mean_cut and short_frac >= 0.45:
        issues.append(
            f"style: fact-list (mean {mean:.1f}, {short_frac:.0%} of sentences under {short_cut})")
    conn = _connective_hits(lang, text)
    total = sum(lens)
    if lang == "ja":
        # polite verb forms already chain sentences; ask for one explicit
        # connective per long segment only
        need = 1 if total >= 80 else 0
    elif total >= 35:
        need = max(2, total // 60)
    else:
        need = 0
    if conn < need:
        issues.append(f"style: few connectives ({conn} in {total} words)")
    if lang == "en":
        if mean > 24:
            issues.append(f"style: sentences too long (mean {mean:.1f} words)")
        longest = max(lens)
        if longest > 34:
            issues.append(f"style: longest sentence {longest} words (>34)")
    if lang == "zh":
        longest = max(lens)
        if longest > 48:
            issues.append(f"style: longest sentence {longest} chars (>48)")
    start = _repeated_starts(sents, 2 if lang in ("zh", "ja") else 5, 3)
    if start:
        issues.append(f"style: repeated sentence starts ({start!r} x{limit_txt(start, sents)})")
    return issues


def limit_txt(start: str, sents: list[str]) -> int:
    return sum(1 for s in sents if s.startswith(start))


def en_style_issues(text: str, kind: str) -> list[str]:
    issues: list[str] = []
    for b in _banned_hits("en", text):
        issues.append(f"style: banned phrase {b!r}")
    if kind not in LISTY_OK:
        issues += _flow_issues(text, "en", words_en)
    return issues


def zh_style_issues(text: str, kind: str) -> list[str]:
    issues: list[str] = []
    for b in _banned_hits("zh", text):
        issues.append(f"style: banned phrase {b!r}")
    if kind not in LISTY_OK:
        issues += _flow_issues(text, "zh", chars_cjk)
    return issues


def ja_style_issues(text: str, kind: str) -> list[str]:
    issues: list[str] = []
    for b in _banned_hits("ja", text):
        issues.append(f"style: banned phrase {b!r}")
    if kind in ("news", "feature") and kind not in LISTY_OK:
        if "です" not in text and "ます" not in text:
            issues.append("style: not in polite form (です/ます missing)")
        issues += _flow_issues(text, "ja", chars_ja)
    return issues


def ru_style_issues(text: str, kind: str) -> list[str]:
    issues: list[str] = []
    for b in _banned_hits("ru", text):
        issues.append(f"style: banned phrase {b!r}")
    if kind not in LISTY_OK:
        issues += _flow_issues(text, "ru", words_ru)
    return issues


def style_issues(text: str, lang: str, kind: str) -> list[str]:
    return {
        "en": en_style_issues, "zh": zh_style_issues,
        "ja": ja_style_issues, "ru": ru_style_issues,
    }[lang](text, kind)


def duplicate_sentence(texts: list[str], lang: str) -> str | None:
    """First sentence that appears in more than one segment of one script."""
    seen: dict[str, int] = {}
    order: list[str] = []
    for text in texts:
        for s in sentences(text, lang):
            key = re.sub(r"[^\w\u4e00-\u9fff\u3040-\u30ff]+", " ", s.lower()).strip()
            if len(key) < (10 if lang in ("zh", "ja") else 25):
                continue
            if key not in seen:
                seen[key] = 0
                order.append(key)
            seen[key] += 1
    for key in order:
        if seen[key] >= 2:
            return key
    return None


# ---------------------------------------------------------------- prompts

STYLE_GUIDE_EN = (
    "Style rules (station guide):\n"
    "- Inverted pyramid: lead with the most important fact and what it means; "
    "then detail, background, impact, next step.\n"
    "- Vary sentence length. Mix short sentences with longer ones of 15-20 "
    "words. Keep every sentence under 20 words.\n"
    "- Connect facts into flowing sentences. Do not write one fact per "
    "sentence.\n"
    "- Use radio transitions between ideas: \"We begin in...\", \"Now to...\", "
    "\"In markets,...\", \"And in sport,...\".\n"
    "- Put attribution inside the sentence: \"the ministry says\", "
    "\"according to the meteorological service\", \"analysts say\".\n"
    "- Where the facts allow, tell listeners what a number means for them.\n"
    "- Address the listener only when a fact is a direct instruction to the "
    "audience; never paste stock listener-address lines into unrelated "
    "segments.\n"
    "- Keep a plain, explanatory tone. No slogans, no filler."
)

POLISH_GUIDE = {
    "zh": (
        "请把这段广播稿改写得更流畅：把短句连成自然的长短句，用“而/但/随着/目前/据”"
        "这类连接词，并在合适处写明消息来源（如“据……说”）。"
        "不得增删任何数字、人名、地名和事实；不得出现新的事实。"
        "每句不超过 30 个汉字。只输出改写后的正文。"
    ),
    "ja": (
        "この放送原稿をより自然に書き直してください。短い文をつなげ、「しかし/一方/"
        "その後/また/〜によりますと」などの接続表現を使い、情報源を文の中に示してください。"
        "数字・人名・地名・事実は一切増やしたり変えたりしないでください。"
        "です・ます調で、一文は短めに。本文のみ出力してください。"
    ),
    "ru": (
        "Перепишите этот радиотекст более плавно: соедините короткие фразы, "
        "используйте связки («однако», «при этом», «тем временем», «по данным»), "
        "укажите источник информации внутри предложения. "
        "Не добавляйте и не меняйте числа, имена, названия и факты. "
        "Пишите короткими предложениями. Выведите только текст."
    ),
}


def polish_prompt(lang: str, kind: str, text: str, issues: list[str]) -> str:
    head = POLISH_GUIDE[lang]
    notes = list(issues) + style_hints(issues)
    note = ""
    if notes:
        note = "\n" + "\n".join(f"- {x}" for x in dict.fromkeys(notes))
    return (
        f"{head}\n"
        f"Segment type: {kind}.\n"
        f"Fix these problems if present:{note}\n"
        f"Text:\n\"\"\"\n{text}\n\"\"\"\n"
    )
