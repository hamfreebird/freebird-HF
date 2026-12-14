"""Canonical names and target-language glossaries for batch 02."""

NAMES = {
    "Eastland": {"zh": "东华联邦", "ja": "東華連邦", "ru": "Дунхуа"},
    "Lanjing": {"zh": "澜京", "ja": "ランキン", "ru": "Ланьцзин"},
    "Inglia": {"zh": "英格利亚联邦", "ja": "イングリア", "ru": "Инглия"},
    "Rosia": {"zh": "罗西亚联邦", "ja": "ロシアル", "ru": "Росия"},
    "Sunrise": {"zh": "日升", "ja": "サンライズ", "ru": "Санрайз"},
    "Europa": {"zh": "欧罗巴", "ja": "エウロパ", "ru": "Эуропа"},
    "Mocha": {"zh": "摩诃城", "ja": "モカ", "ru": "Моха"},
    "Coral Port": {"zh": "珊瑚港", "ja": "コーラルポート", "ru": "Коралловый порт"},
    "Kava": {"zh": "卡瓦火山", "ja": "カヴァ", "ru": "Кава"},
    "Gaoling": {"zh": "高岭山口", "ja": "ガオリン峠", "ru": "перевал Гаолин"},
    "Shirare": {"zh": "白岭", "ja": "シラレ", "ru": "Сирарэ"},
    "Dongcang": {"zh": "东沧", "ja": "東滄", "ru": "Дунцан"},
    "Nanyang": {"zh": "南洋", "ja": "南洋", "ru": "Наньян"},
    "UNO": {"zh": "UNO", "ja": "UNO", "ru": "UNO"},
}

for _en, _vals in NAMES.items():
    _vals.setdefault("en", _en)

FORBIDDEN = [
    "兰景", "东兰德", "英利亚", "东兰", "澜京市?京", "ロシア", "Россия",
    "Китай", "Япония", "Европа", "Америка", "中国", "日本", "欧洲", "南海",
]


def glossary_for(lang: str) -> dict[str, str]:
    return {en: vals[lang] for en, vals in NAMES.items()}


def required_terms(lang: str) -> list[str]:
    # two anchors that must survive translation
    return [NAMES["Lanjing"][lang]]
