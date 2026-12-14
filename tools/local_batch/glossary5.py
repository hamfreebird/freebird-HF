#!/usr/bin/env python3
"""Canonical names, forbidden variants and repairs for the 5-minute pilot.

The single source is `assets/world/12_names.md` (cities, organizations) plus
the accepted P3 English usage for countries/regions that the name table does
not spell in English.  A deliberate exception is documented here:

    摩诃城 = Mahapur (12_names.md), while the already-accepted P3 scripts use
    "Mochapur" in 48 places.  The pilot follows the name table and flags the
    P3 spelling as legacy drift; see docs/P5_LOCAL_BATCH.md.

`FORBIDDEN[lang]` entries are regular expressions searched in the target text.
`REPAIR[lang]` is a last-resort replacement applied *before* checking; it is
not a substitute for a correct prompt/glossary.
"""
from __future__ import annotations

import re

NAMES = [
    {"en": "Lanjing", "zh": "澜京", "ja": "ランキン", "ru": "Ланьцзин"},
    {"en": "Eastland", "zh": "东华联邦", "ja": "東華連邦", "ru": "Федерация Дунхуа"},
    {"en": "Inglia", "zh": "英格利亚联邦", "ja": "イングリア連邦", "ru": "Федерация Инглия"},
    {"en": "Rosia", "zh": "罗西亚联邦", "ja": "ロシアル連邦", "ru": "Федерация Росия"},
    {"en": "Sunrise", "zh": "日升群岛国", "ja": "サンライズ諸島国", "ru": "Архипелаг Жишэн"},
    {"en": "Europa", "zh": "欧罗巴联盟", "ja": "エウロパ連合", "ru": "Эуропа"},
    {"en": "Nanya", "zh": "南亚共和国", "ja": "南アジア共和国", "ru": "Нанья"},
    {"en": "Nanyang", "zh": "南洋共同体", "ja": "南洋共同体", "ru": "Наньян"},
    {"en": "South New mainland", "zh": "南新大陆", "ja": "南新大陸", "ru": "Южный Новый континент"},
    {"en": "Nordport", "zh": "诺德港", "ja": "ノルドポート", "ru": "Нордпорт"},
    {"en": "Westport", "zh": "西港", "ja": "ウェストポート", "ru": "Уэстпорт"},
    {"en": "Silver Bay", "zh": "银湾", "ja": "シルバーベイ", "ru": "Сильвер-Бей"},
    {"en": "Jindu", "zh": "津渡", "ja": "ジンドゥ", "ru": "Цзиньду"},
    {"en": "Nanwan", "zh": "南湾", "ja": "ナンワン", "ru": "Наньвань"},
    {"en": "Rongyu", "zh": "榕屿", "ja": "ロンユー", "ru": "Жунъюй"},
    {"en": "Silver Plains", "zh": "银原", "ja": "シルバープレインズ", "ru": "Серебряные равнины"},
    {"en": "Silverport", "zh": "银港", "ja": "シルバーポート", "ru": "Сильверпорт"},
    {"en": "Mahapur", "zh": "摩诃城", "ja": "マハプル", "ru": "Махапур"},
    {"en": "Kaviport", "zh": "卡维港", "ja": "カヴィポート", "ru": "Кавипорт"},
    {"en": "Haiyu", "zh": "海屿", "ja": "ハイユー", "ru": "Хайюй"},
    {"en": "Severososk", "zh": "北松城", "ja": "セヴェロソスク", "ru": "Северососск"},
    {"en": "Shirare", "zh": "白岭", "ja": "白嶺", "ru": "Сирарэ"},
    {"en": "Kasumi", "zh": "霞见", "ja": "霞見", "ru": "Касуми"},
    {"en": "Matsukaze", "zh": "松风", "ja": "松風", "ru": "Мацукадзэ"},
    {"en": "Uminari", "zh": "海鸣", "ja": "海鳴", "ru": "Уминари"},
    {"en": "Copperbelt", "zh": "铜带高原", "ja": "コッパーベルト高原", "ru": "Коппербелт"},
    {"en": "Dongcang", "zh": "东沧", "ja": "東滄", "ru": "Дунцан"},
    {"en": "Kava", "zh": "卡瓦火山", "ja": "カヴァ火山", "ru": "Кава"},
    {"en": "UNO", "zh": "寰球联合组织", "ja": "UNO", "ru": "UNO"},
    {"en": "OTO", "zh": "寰球贸易组织", "ja": "OTO", "ru": "OTO"},
    {"en": "IBC World Service", "zh": "IBC 世界服务", "ja": "IBCワールドサービス", "ru": "Всемирная служба IBC"},
    {"en": "Bell Tower Square", "zh": "钟楼广场", "ja": "鐘楼広場", "ru": "Площадь Колокольни"},
    {"en": "Lanjing Grand Theatre", "zh": "澜京大剧院", "ja": "ランキン大劇場", "ru": "Большой театр Ланьцзина"},
    {"en": "Lantern Festival", "zh": "元宵节", "ja": "元宵節", "ru": "Праздник фонарей"},
    {"en": "East Cang Sea", "zh": "东沧海", "ja": "東滄海", "ru": "Восточно-Цанское море"},
    {"en": "Ye Chengxi", "zh": "叶承熙", "ja": "葉承熙", "ru": "Е Чэнси"},
]

# Translation hints that are not proper names, so they are not name-checked.
EXTRA = {
    "orbis units": {"zh": "寰元", "ja": "オービス単位", "ru": "орбис"},
    "A season": {"zh": "A 季", "ja": "Aシーズン", "ru": "сезон A"},
}

FORBIDDEN = {
    "en": [
        r"\bChina\b", r"\bJapan\b", r"\bJapanese\b(?! service)",
        r"\bRussia\b", r"\bRussian\b(?! service)", r"\bSoviet\b",
        r"\bBritain\b", r"\bBritish\b", r"\bEurope\b", r"\bAmerica\b",
        r"\bAustralia\b", r"\bIndia\b", r"\bMoscow\b", r"\bBeijing\b",
        r"\bTokyo\b", r"\bLondon\b", r"\bNew York\b", r"\bMochapur\b",
        r"\bInstagram\b", r"\bTikTok\b", r"\bGoogle\b", r"\bFacebook\b",
        r"\bTwitter\b", r"\bWhatsApp\b", r"\bUnited Nations\b",
        r"\bRed Cross\b",
    ],
    "zh": [
        "兰景", "东兰德", "英利亚", "摩卡", "莫卡", "北港", "罗刹",
        "俄罗斯", "苏联", "中国", "日本", "欧洲", "美国", "英国", "南海",
    ],
    "ja": [
        r"ロシア", r"中国", r"日本(?!語)", r"ヨーロッパ", r"アメリカ",
        r"イギリス", r"モスクワ", r"北京", r"東京", r"南海", r"東海",
    ],
    "ru": [
        r"Россия", r"России", r"Россию", r"Китай", r"Япония", r"Европа",
        r"Америка", r"Москва", r"Пекин", r"Токио", r"Великобритания",
        r"Индия",
    ],
}

REPAIR = {
    "en": [
        ("Mochapur", "Mahapur"),
        ("Rusia", "Rosia"), ("Rossiya", "Rosia"), ("Russia", "Rosia"),
        ("Japan Coast Guard", "Sunrise Coast Guard"),
        ("Japanese fisheries", "Sunrise fisheries"),
        ("Japanese", "Sunrise"),
        ("China", "Eastland"),
        ("Russia", "Rosia"),
        ("Europe", "Europa"),
        ("United Nations", "UNO"),
        ("Red Cross", "Orbis Red Cross"),
    ],
    "zh": [
        ("兰景", "澜京"), ("兰京", "澜京"), ("东兰德", "东华联邦"), ("英利亚", "英格利亚联邦"),
        ("摩卡", "摩诃城"), ("莫卡", "摩诃城"), ("北港", "诺德港"),
        ("罗西亚联邦联邦", "罗西亚联邦"), ("俄罗斯", "罗西亚"),
        ("中国服务", "中文服务"), ("韦斯特波特", "西港"),
        ("A 季的活动", "A 季"), ("A 赛季", "A 季"),
        ("或比斯单位", "寰元"), ("或比斯", "寰元"),
        ("欧比斯单位", "寰元"), ("欧比斯", "寰元"),
        ("奥比斯单位", "寰元"), ("奥比斯", "寰元"),
        ("西欧地区", "欧罗巴联盟西部地区"), ("西欧", "欧罗巴西部"),
        ("个寰元单位", "寰元"), ("个寰元", "寰元"), ("寰元单位", "寰元"),
        ("个“寰元”", "寰元"), ("“寰元”", "寰元"),
        ("在特定时间", "在整点"), ("东部东华联邦地区", "东华联邦东部地区"),
        ("举行的灯笼节", "举行的灯笼市集"), ("灯笼节将于", "灯笼市集将于"),
        ("下一次短消息", "下一次新闻简报"),
        ("叶成熙", "叶承熙"),
        ("IBC World Service", "IBC 世界服务"),
    ],
    "ja": [
        ("ロシア", "ロシアル"), ("中国", "東華"), ("ヨーロッパ", "エウロパ"),
        ("アメリカ", "北アメリカ大陸"), ("イギリス", "イングリア"),
        ("日本サービス", "日本語サービス"),
        ("叶成熙", "葉承熙"), ("叶承熙", "葉承熙"),
        ("IBC World Service", "IBCワールドサービス"),
    ],
    "ru": [
        ("Наньване", "Нанья"), ("Наньван", "Нанья"),
        ("Eastland", "Федерация Дунхуа"), ("Nanya", "Нанья"),
        ("Sunrise", "Санрайз"), ("Inglia", "Инглия"), ("Rosia", "Росия"),
        ("Europa", "Эуропа"), ("Lanjing", "Ланьцзин"),
        ("Mahapur", "Махапур"), ("Shirare", "Сирарэ"),
        ("Haiyu", "Хайюй"), ("Severososk", "Северососск"),
        ("Dongcang", "Дунцан"), ("Silver Plains", "Серебряные равнины"),
        ("Silverport", "Сильверпорт"),
        ("Россия", "Росия"), ("России", "Росии"), ("Россию", "Росию"),
        ("Китай", "Дунхуа"), ("Япония", "Санрайз"), ("Европа", "Эуропа"),
        ("Америка", "Северный континент"), ("Великобритания", "Инглия"),
        ("IBC World Service", "Всемирная служба IBC"),
    ],
}


def glossary_for(lang: str) -> dict[str, str]:
    out = {n["en"]: n[lang] for n in NAMES}
    out.update({k: v[lang] for k, v in EXTRA.items()})
    return out


# The name table allows the full name on first use and a short form afterwards.
SHORT = {
    "zh": {
        "东华联邦": ["东华"], "英格利亚联邦": ["英格利亚"],
        "罗西亚联邦": ["罗西亚"], "日升群岛国": ["日升"],
        "欧罗巴联盟": ["欧罗巴"], "南亚共和国": ["南亚"],
        "南洋共同体": ["南洋"], "南新大陆": ["南新"],
        "摩诃城": ["摩诃"], "铜带高原": ["铜带"], "卡瓦火山": ["卡瓦"],
    },
    "ja": {
        "東華連邦": ["東華"], "イングリア連邦": ["イングリア"],
        "ロシアル連邦": ["ロシアル"], "サンライズ諸島国": ["サンライズ"],
        "エウロパ連合": ["エウロパ"], "南アジア共和国": ["南アジア"],
        "南洋共同体": ["南洋"],
    },
    "ru": {
        "Федерация Дунхуа": ["Дунхуа"], "Федерация Инглия": ["Инглия"],
        "Федерация Росия": ["Росия"],
        "Архипелаг Жишэн": ["Жишэн", "Санрайз", "Санрайзе"],
        "Южный Новый континент": ["Южный Новый"],
    },
}


def short_forms(lang: str, name: str) -> list[str]:
    return SHORT.get(lang, {}).get(name, [])


def repair(lang: str, text: str) -> str:
    for a, b in REPAIR.get(lang, []):
        if lang == "ja" and a == "日本":
            text = re.sub(r"日本(?!語)", b, text)
        else:
            text = text.replace(a, b)
    return text


def forbidden_hits(lang: str, text: str) -> list[str]:
    hits: list[str] = []
    for pat in FORBIDDEN.get(lang, []):
        m = re.search(pat, text)
        if m:
            hits.append(m.group(0))
    return hits


def name_forms(lang: str) -> list[str]:
    return [n[lang] for n in NAMES]
