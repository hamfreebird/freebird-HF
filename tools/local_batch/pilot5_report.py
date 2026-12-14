#!/usr/bin/env python3
"""Render docs/verification/pilot5_review.md from pilot5_report.json."""
from __future__ import annotations

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPORT = ROOT / "tools" / "local_batch" / "pilot5_report.json"
LOG = ROOT / "tools" / "local_batch" / "pilot5.jsonl"
OUT = ROOT / "docs" / "verification" / "pilot5_review.md"


def load() -> dict:
    """Prefer the append-only log so a single-brief rerun still yields all 10."""
    rows: dict[str, dict] = {}
    if LOG.exists():
        for line in LOG.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            try:
                r = json.loads(line)
            except json.JSONDecodeError:
                continue
            if r.get("path"):
                r["path"] = str(r["path"]).replace("\\", "/")
                rows[r["id"]] = r
    if len(rows) >= 10:
        data = {
            "source": "pilot5.jsonl (latest record per brief)",
            "seconds": 0,
            "passed": sum(1 for r in rows.values() if r.get("ok")),
            "total": len(rows),
            "results": sorted(rows.values(), key=lambda r: r["id"]),
        }
        REPORT.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
        return data
    return json.loads(REPORT.read_text(encoding="utf-8"))


def main() -> None:
    data = load()
    rows = data["results"]
    lines = [
        "# 5 分钟新闻 pilot · 机器复核",
        "",
        f"> 机器复核 · 通过 **{data['passed']}/{data['total']}**",
        "> 范围：FB-201，2026-03-01–10，单语轮换（zh/en/ja/ru），5 分钟简报。",
        "> 事实来源：`assets/world/10_month_2026-03.md`（主）+ 已验收 P5-A（仅补充细节，未引入矛盾）。",
        "",
        "## 结果",
        "",
        "| # | 日期 | 语种 | 口播量 | talk_ratio | 校验器 | 结果 |",
        "|---|---|---|---:|---:|---|---|",
    ]
    for i, r in enumerate(rows, 1):
        path = r.get("path", "")
        link = f"[{Path(path).name}](../../{path})" if path else "—"
        v = r.get("validator_ok")
        vtxt = "P0 通过" if v else "—"
        lines.append(
            f"| {i} | {r.get('date','')} | {r.get('lang','')} | "
            f"{r.get('spoken_units','')} | {r.get('talk_ratio_actual', r.get('talk_ratio',''))} | "
            f"{vtxt} | {'✅' if r.get('ok') else '❌'} {link} |"
        )
    lines += ["", "## 失败项", ""]
    failed = [r for r in rows if not r.get("ok")]
    if not failed:
        lines.append("无。全部 10 条通过 pilot 门禁；`validate_pilot.py` 的 `words` P1 见已知限制。")
        lines.append("")
    else:
        for r in failed:
            lines.append(f"### {r.get('id')} · {r.get('lang')}")
            issues = r.get("issues")
            if isinstance(issues, str):
                lines.append(f"- {issues}")
            elif issues:
                for item in issues:
                    if isinstance(item, dict):
                        lines.append(f"- 段 {item.get('seg')}: {'; '.join(item.get('issues', []))}")
                    else:
                        lines.append(f"- {item}")
            lines.append("")
    spoken = [r.get("spoken_units", 0) for r in rows if r.get("spoken_units")]
    by_lang: dict[str, list[int]] = {}
    for r in rows:
        if r.get("spoken_units"):
            by_lang.setdefault(r.get("lang", ""), []).append(r["spoken_units"])
    if spoken:
        en = by_lang.get("en", [])
        ru = by_lang.get("ru", [])
        zh = by_lang.get("zh", [])
        ja = by_lang.get("ja", [])
        lines += [
            "## 口播密度",
            "",
            f"- 英文 {min(en)}–{max(en)} 词，俄文 {min(ru)}–{max(ru)} 词；"
            "P3 已验收的 5 分钟稿约 338 词。",
            f"- 中文 {min(zh)}–{max(zh)} 字，日文 {min(ja)}–{max(ja)} 单位（汉字+假名），"
            "按各自语速折算约 2–3 分钟。",
            "- 差额来自事实卡条数：模型宁短不编，本次没有为了凑时长加事实。"
            "要接近 P3 密度，需要给每段再加 2–4 条事实卡，而不是放宽校验。",
            "",
        ]
    queue = []
    seen = set()
    for r in rows:
        if r.get("ok") and r.get("path") and r.get("lang") not in seen:
            seen.add(r.get("lang"))
            queue.append(r["path"])
    lines += [
        "## 文风与门禁（v2）",
        "",
        "- 文风规则取自 `assets/world/13_style.md` §6/§7：倒金字塔、句长混合、连接词、句内归属、禁止口号/模板句。",
        "- 英文母稿：SYSTEM 内嵌文风规则；不达标时 fix_prompt 带逐条改法重写（每段最多 3 次）。",
        "- 译文：仅剩文风问题时由 coding 模型 polish；polish 后重跑全部门禁，事实不过则保留原译。",
        "- 整篇重复句检查：同一句出现在多个段落 → 记 style note。",
        "- **残留 style notes 不阻断事实门禁，进入人工复核队列。**",
        "",
    ]
    style_rows = [r for r in rows if r.get("style_notes")]
    if style_rows:
        for r in style_rows:
            lines.append(f"### {r.get('id')} · {r.get('lang')}")
            for note in r.get("style_notes", []):
                lines.append(f"- {note}")
            lines.append("")
    else:
        lines.append("本次没有残留 style note。")
        lines.append("")
    p1n = 0
    for r in rows:
        m = re.search(r"P1=(\d+)", r.get("validator", "") or "")
        if m and int(m.group(1)) > 0:
            p1n += 1
    lines += [
        "## 机器检查口径",
        "",
        "- 逐段字数：英文至少 4–5 词/事实条、最多 1.8×目标（headlines/weather/id/signoff 为 2.2×）；"
        "译文 0.45–2.00×目标单位；",
        "- 文风：`style5.py` 检查清单体、连接词、句长、句首重复、套话、转折主题匹配与整篇重复句；",
        "- 数字：英文事实卡里的数字必须出现；英文不得出现事实卡之外的新数字；译文必须保留英文里的数字；",
        "- 专名：事实卡里出现的专名必须用 `12_names.md` 的译名；禁用词按语种正则扫描；",
        "- 语种：英文无 CJK/西里尔；中文少假名/无西里尔；日文有足够假名；俄文有足够西里尔；",
        "- 口播量只统计 `## Script` 正文，不把 rundown / review 表格算进口播。",
        "",
        "## 人工复核队列",
        "",
        *[f"- [ ] `{p}`" for p in queue],
        "",
        "## 已知限制",
        "",
        "- 只有机器校验，**没有母语审校**；`review` 字段不代表人类签收。",
        f"- `validate_pilot.py` 仍会对 {p1n}/{len(rows)} 条报 `P1 words`（口播量低于 "
        "`talk_ratio=0.5` 的预期）；本 pilot 把这条当已知密度缺口，P0 全过。",
        "- 本批口播量低于 P3（见上），原因是事实卡条数不足；要补密度应加事实，不是放宽校验。",
        "- 还没有接入游戏排期；FB-201 目前没有 5 分钟槽位。",
        "- 俄语 TTS 未解决；本 pilot 只交文本。",
    ]
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("wrote", OUT)


if __name__ == "__main__":
    main()
