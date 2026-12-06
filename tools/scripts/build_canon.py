#!/usr/bin/env python3
"""Build the P1 canon registry from the hand-written world bible.

This reads Markdown tables only. It never writes broadcast prose; it only
turns the hand-maintained tables into a machine-checkable JSON registry.
"""
from __future__ import annotations

import json
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[2]
WORLD = ROOT / "assets" / "world"
OUT = ROOT / "assets" / "scripts" / "_meta" / "canon.json"


def table_blocks(text: str) -> list[list[str]]:
    blocks: list[list[str]] = []
    cur: list[str] = []
    for line in text.splitlines():
        if line.strip().startswith("|"):
            cur.append(line)
        elif cur:
            blocks.append(cur)
            cur = []
    if cur:
        blocks.append(cur)
    return blocks


def cells(line: str) -> list[str]:
    return [c.strip().strip("*").strip() for c in line.strip().strip("|").split("|")]


def find_block(blocks: list[list[str]], *needles: str) -> list[list[str]]:
    for block in blocks:
        head = block[0]
        if all(n in head for n in needles):
            return block
    raise SystemExit(f"table not found: {needles}")


def rows(block: list[list[str]]) -> list[list[str]]:
    out = []
    for line in block[1:]:
        if re.match(r"^\|[\s:\-|]+\|$", line.strip()):
            continue
        c = cells(line)
        if c and any(c):
            out.append(c)
    return out


def main() -> None:
    names = (WORLD / "12_names.md").read_text(encoding="utf-8")
    stations_md = (WORLD / "11_stations.md").read_text(encoding="utf-8")
    nb = table_blocks(names)
    sb = table_blocks(stations_md)

    countries = []
    for c in rows(find_block(nb, "国家/联盟", "代码")):
        if len(c) < 7:
            continue
        countries.append(
            {
                "id": c[1],
                "zh": c[0],
                "capital": c[2],
                "head": c[3],
                "government": c[4],
                "foreign": c[5],
                "currency": c[6],
            }
        )

    cities = []
    for c in rows(find_block(nb, "城市", "代码", "英语")):
        if len(c) < 6:
            continue
        cities.append(
            {"id": c[1], "zh": c[0], "en": c[3], "ja": c[4], "ru": c[5], "country": c[1].split("-")[0]}
        )

    stations = []
    seen = set()
    for block in sb:
        head = block[0]
        if "呼号" not in head or "台名" not in head:
            continue
        for c in rows(block):
            if len(c) < 8 or c[0] in seen:
                continue
            seen.add(c[0])
            if "目标语言" in head:
                stype = "teaching"
                langs = f"{c[2]}/{c[3]}"
                country_city, power, freqs, utc = c[4], c[5], c[6], c[7]
                focus = f"target={c[2]}; medium={c[3]}"
            elif "信仰" in head:
                stype = "religion"
                langs = c[3]
                country_city, power, freqs, utc = c[4], c[5], c[6], c[7]
                focus = c[2]
            elif "内容" in head:
                stype = "utility"
                langs = c[3]
                country_city, power, freqs, utc = c[4], c[5], c[6], c[7]
                focus = c[2]
            else:
                stype = "broadcast"
                langs = c[5]
                country_city, power, freqs, utc = c[2], c[3], c[4], c[6]
                focus = c[7]
            cc = country_city.split("/")
            stations.append(
                {
                    "id": c[0],
                    "name": c[1],
                    "type": stype,
                    "country": cc[0].strip(),
                    "city": cc[1].strip() if len(cc) > 1 else "",
                    "power": power,
                    "frequencies": freqs,
                    "languages": langs,
                    "utc": utc,
                    "focus": focus,
                }
            )

    people = [
        {"id": "EH-P1", "zh": "韩牧川", "role": "总统", "country": "EH"},
        {"id": "EH-P2", "zh": "叶承熙", "role": "总理", "country": "EH"},
        {"id": "EH-P3", "zh": "周砚", "role": "外长", "country": "EH"},
        {"id": "EH-P4", "zh": "陆明远", "role": "国防与救援部长", "country": "EH"},
        {"id": "EH-P5", "zh": "沈清源", "role": "央行行长", "country": "EH"},
        {"id": "EH-P6", "zh": "顾维桢", "role": "华广台长", "country": "EH"},
        {"id": "IG-P1", "zh": "塞西莉亚二世", "role": "女王", "country": "IG"},
        {"id": "IG-P2", "zh": "埃莉诺·黑尔", "role": "首相", "country": "IG"},
        {"id": "IG-P3", "zh": "詹姆斯·科尔特", "role": "外交大臣", "country": "IG"},
        {"id": "IG-P4", "zh": "理查德·斯通", "role": "财政大臣", "country": "IG"},
        {"id": "IG-P5", "zh": "彼得·肖", "role": "央行行长", "country": "IG"},
        {"id": "RS-P1", "zh": "维克托·萨维林", "role": "总统", "country": "RS"},
        {"id": "RS-P2", "zh": "伊琳娜·沃洛娃", "role": "总理", "country": "RS"},
        {"id": "RS-P3", "zh": "安德烈·莫罗佐夫", "role": "外长", "country": "RS"},
        {"id": "RS-P4", "zh": "德米特里·沃尔科夫", "role": "能源部长", "country": "RS"},
        {"id": "RS-P5", "zh": "娜塔莉亚·索科洛娃", "role": "央行行长", "country": "RS"},
        {"id": "SR-P1", "zh": "春庭", "role": "天皇", "country": "SR"},
        {"id": "SR-P2", "zh": "桂木亮介", "role": "首相", "country": "SR"},
        {"id": "SR-P3", "zh": "三浦千夏", "role": "外相", "country": "SR"},
        {"id": "SR-P4", "zh": "佐藤健一", "role": "防卫与救援大臣", "country": "SR"},
        {"id": "SR-P5", "zh": "小林惠", "role": "央行总裁", "country": "SR"},
        {"id": "EU-P1", "zh": "洛朗·德维尔", "role": "委员会主席", "country": "EU"},
        {"id": "EU-P2", "zh": "安娜·费舍尔", "role": "理事会主席", "country": "EU"},
        {"id": "EU-P3", "zh": "玛尔塔·科瓦奇", "role": "外交与气候高级代表", "country": "EU"},
        {"id": "EU-P4", "zh": "保罗·里维埃", "role": "央行行长", "country": "EU"},
        {"id": "SA-P1", "zh": "阿迪蒂亚·拉奥", "role": "总统", "country": "SA"},
        {"id": "SA-P2", "zh": "苏尼尔·瓦尔玛", "role": "总理", "country": "SA"},
        {"id": "SA-P3", "zh": "米拉·夏尔马", "role": "外长", "country": "SA"},
        {"id": "SA-P4", "zh": "拉杰什·库马尔", "role": "国防与救援部长", "country": "SA"},
        {"id": "SA-P5", "zh": "普里娅·辛格", "role": "央行行长", "country": "SA"},
        {"id": "CL-P1", "zh": "阿卜杜拉·哈米德", "role": "轮值主席", "country": "CL"},
        {"id": "CL-P2", "zh": "莱拉·纳赛尔", "role": "秘书长", "country": "CL"},
        {"id": "CL-P3", "zh": "法赫德·本·萨利姆", "role": "能源部长", "country": "CL"},
        {"id": "NC-P1", "zh": "阿里夫·拉赫曼", "role": "秘书长", "country": "NC"},
        {"id": "NC-P2", "zh": "黄文彬", "role": "轮值主席", "country": "NC"},
        {"id": "AU-P1", "zh": "阿米娜·奥孔科沃", "role": "委员会主席", "country": "AU"},
        {"id": "AU-P2", "zh": "约瑟夫·姆贝基", "role": "轮值主席", "country": "AU"},
        {"id": "SN-P1", "zh": "卡洛斯·门多萨", "role": "银港总统", "country": "SN"},
        {"id": "SN-P2", "zh": "伊莎贝尔·罗哈斯", "role": "铁山总统", "country": "SN"},
        {"id": "UNO-P1", "zh": "英格丽·索伦森", "role": "秘书长", "country": "UNO"},
    ]

    arcs = [
        {"id": "ARC-ASH", "name": "火山灰与南洋海峡", "start": "2026-03-09", "end": "2026-03-31"},
        {"id": "ARC-REEF", "name": "东沧海洋保护区渔业与科研", "start": "2026-03-05", "end": "2026-03-18"},
        {"id": "ARC-LAKE", "name": "高岭冰川湖溃决洪水", "start": "2026-03-17", "end": "2026-03-25"},
        {"id": "ARC-GRID", "name": "北陆电网频率事件", "start": "2026-03-10", "end": "2026-03-27"},
        {"id": "ARC-RATE", "name": "日升央行加息", "start": "2026-03-19", "end": "2026-03-31"},
        {"id": "ARC-COPPER", "name": "铜带矿罢工", "start": "2026-03-09", "end": "2026-03-26"},
        {"id": "ARC-DROUGHT", "name": "南新银原干旱", "start": "2026-03-01", "end": "2026-03-31"},
        {"id": "ARC-WATER", "name": "新月供水与运河收入", "start": "2026-03-20", "end": "2026-03-25"},
    ]

    places = [
        {"zh": "南洋海峡", "type": "strait"},
        {"zh": "珊瑚海峡", "type": "strait"},
        {"zh": "新月运河", "type": "canal"},
        {"zh": "新大陆地峡运河", "type": "canal"},
        {"zh": "北寒航道", "type": "route"},
        {"zh": "东沧海洋保护区", "type": "marine_area"},
        {"zh": "卡瓦火山", "type": "volcano"},
        {"zh": "高岭山口", "type": "pass"},
        {"zh": "镜湖", "type": "lake"},
        {"zh": "银湖", "type": "lake"},
        {"zh": "澜江", "type": "river"},
        {"zh": "大罗河", "type": "river"},
        {"zh": "维尔河", "type": "river"},
        {"zh": "摩诃河", "type": "river"},
        {"zh": "绿河", "type": "river"},
        {"zh": "银原", "type": "plain"},
        {"zh": "大沙海", "type": "desert"},
        {"zh": "铜带高原", "type": "plateau"},
        {"zh": "白城", "type": "holy_city"},
        {"zh": "米纳", "type": "holy_city"},
        {"zh": "萨法", "type": "holy_city"},
    ]

    data = {
        "version": 1,
        "generated_from": [
            "assets/world/12_names.md",
            "assets/world/11_stations.md",
            "assets/world/10_month_2026-03.md",
        ],
        "languages": ["zh", "en", "ja", "ru"],
        "teaching_languages": ["zh", "en", "ja", "ru", "fr", "es", "ar", "hi", "ms", "sw"],
        "countries": countries,
        "cities": cities,
        "people": people,
        "places": places,
        "stations": stations,
        "arcs": arcs,
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {OUT} countries={len(countries)} cities={len(cities)} stations={len(stations)} people={len(people)}")


if __name__ == "__main__":
    main()
