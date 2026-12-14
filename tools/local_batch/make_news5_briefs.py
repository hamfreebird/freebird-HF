#!/usr/bin/env python3
"""Build the 5-minute news pilot briefs (FB-201, 2026-03-01..10).

One script per day, languages rotate zh -> en -> ja -> ru.
Every segment carries an explicit fact card.  The generator only *stores*
facts; it never writes prose.  Facts come from assets/world/10_month_2026-03.md
(primary) and, where the month table is thin, from the already-accepted P5-A
FB-201 scripts.  No fact may contradict the month table.

Target words per segment scale with the fact count (about 9 English words per
fact for prose segments), because the model will not pad a thin card and
padding is exactly what the old batches did wrong.
"""
from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets" / "scripts" / "_briefs" / "p5news5_pilot.json"

STATION = "FB-201"
STATION_NAME = "IBC World Service"
FREQ = 12095
QSL = "Nordport Post Office Box 201"


def seg(kind: str, dur: int, facts: list[str]) -> dict:
    return {"kind": kind, "dur": dur, "facts": facts}


BRIEFS = [
    {
        "id": "news5-001",
        "date": "2026-03-01",
        "weekday": "Sunday",
        "start_utc": "1200",
        "lang": "zh",
        "service_name": "Chinese service",
        "title": "A season, drought, film festival",
        "arcs": ["ARC-DROUGHT"],
        "entities": ["东华联邦", "英格利亚联邦", "澜京", "银原", "银港"],
        "required_names": ["澜京", "东华联邦", "银原", "银港"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1200 UTC, Sunday, 1 March 2026",
                "This is the Chinese service",
            ]),
            seg("headlines", 40, [
                "The A season begins today",
                "The South New drought report says rainfall is 35 percent of normal",
                "The Lanjing International Film Festival opens tonight",
            ]),
            seg("news", 90, [
                "The A season runs from today until 31 October",
                "At night, the 49- and 41-metre bands are usually stronger",
                "In daylight, the 19- and 16-metre bands work better",
                "The IBC Chinese service stays on 12,095 kHz",
                "Listeners should retune",
                "A-season schedules are available from this station and at post offices",
                "This station has relay points in Nordport, Westport and Silver Bay",
                "The relays cover Inglia, western Europa and the North Cang Sea",
                "If a signal fades, try moving the antenna slightly or listen again on the hour",
            ]),
            seg("news", 60, [
                "The drought report says rainfall in the Silver Plains over the past 90 days is 35 percent of normal",
                "The agriculture ministry gave the forecast",
                "Soil moisture is poor",
                "Soybean output could fall by a quarter",
                "Corn output could fall by nearly a fifth",
                "Importers in Silverport are buying more grain",
                "Soybeans are 420 orbis units a tonne",
                "Corn is 198 orbis units a tonne",
                "The government will prioritise drinking water and livestock, then irrigation",
                "Analysts say prices could rise if April rain is weak",
            ]),
            seg("news", 50, [
                "The Lanjing International Film Festival opens tonight at the Lanjing Grand Theatre",
                "The opening film is Between Mountains and Sea",
                "The festival runs until 7 March",
                "Thirty films are screening in four sections",
                "Twelve cinemas in Lanjing offer reduced-price tickets",
                "The Lantern Festival is on 3 March",
                "The lantern fair at Bell Tower Square runs until 5 March",
            ]),
            seg("weather", 20, [
                "Light rain in eastern Eastland; a high of 12 degrees in Lanjing",
                "Strong wind in western Europa",
                "Crude oil is 78 orbis units a barrel; gas is 38 per megawatt-hour",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1200 UTC",
            ]),
        ],
    },
    {
        "id": "news5-002",
        "date": "2026-03-02",
        "weekday": "Monday",
        "start_utc": "1300",
        "lang": "en",
        "service_name": "English service",
        "title": "Drought assessment, PMI, heat",
        "arcs": ["ARC-DROUGHT"],
        "entities": ["英格利亚联邦", "东华联邦", "南亚共和国", "摩诃城"],
        "required_names": ["Lanjing", "Eastland", "Mahapur"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1300 UTC, Monday, 2 March 2026",
                "This is the English service",
            ]),
            seg("headlines", 40, [
                "The UNO releases a drought assessment for the South New mainland",
                "Eastland's manufacturing index was 51.2 in February",
                "Heat reaches 36 degrees in Mahapur",
            ]),
            seg("news", 90, [
                "The UNO has released a drought assessment for the South New mainland",
                "The assessment reviews rainfall, soil moisture and harvest prospects",
                "The programme says the first shipments will go to affected farmers, pregnant women and children",
                "The South New government says it will help with distribution",
                "The government will prioritise drinking water and livestock, then irrigation",
                "The government will keep monitoring April rain",
            ]),
            seg("news", 60, [
                "Eastland's manufacturing purchasing managers' index was 51.2 in February",
                "The reading means the manufacturing sector is expanding",
                "New orders and production are expanding",
                "Input prices are also rising",
                "Analysts point to the post-holiday restart and export orders",
                "The central bank says it will keep liquidity ample and support the real economy",
                "The Lanjing 300 index closed up 0.6 percent",
            ]),
            seg("news", 50, [
                "Mahapur reached 36 degrees today",
                "The power utility says air-conditioning demand has risen",
                "Some city districts saw short periods of tight supply",
                "The meteorological service advises older people, children and outdoor workers to avoid the afternoon sun",
                "It also advises people to drink water",
                "Hospital emergency visits have risen, mainly from dehydration and heat exhaustion",
                "The city has opened cooling centres",
            ]),
            seg("weather", 20, [
                "Cloudy in Nordport, with a high of 12 degrees; sunny in Lanjing, with a high of 13",
                "Mahapur is at 36 degrees",
                "Crude oil is 78 orbis units a barrel; gas is 38 per megawatt-hour",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1300 UTC",
            ]),
        ],
    },
    {
        "id": "news5-003",
        "date": "2026-03-03",
        "weekday": "Tuesday",
        "start_utc": "1400",
        "lang": "ja",
        "service_name": "Japanese service",
        "title": "Parliament, Lantern Festival, film festival",
        "arcs": [],
        "entities": ["东华联邦", "澜京"],
        "required_names": ["ランキン", "東華連邦"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1400 UTC, Tuesday, 3 March 2026",
                "This is the Japanese service",
            ]),
            seg("headlines", 40, [
                "The Eastland Federal Parliament opens in Lanjing",
                "Premier Ye Chengxi delivers the government work report",
                "The Lantern Festival and the Lanjing film festival continue",
            ]),
            seg("news", 90, [
                "The Eastland Federal Parliament opened in Lanjing today",
                "Premier Ye Chengxi delivered the government work report",
                "The report reviews the past year and sets targets for this year",
                "The work report sets budget and policy priorities",
                "The government sets a GDP growth target of 4.5 to 5.0 percent",
            ]),
            seg("news", 60, [
                "Today is the Lantern Festival",
                "The lantern fair at Bell Tower Square is in its second day",
                "The fair runs until 5 March",
                "The Lanjing International Film Festival continues until 7 March",
                "Thirty films are screening in four sections",
            ]),
            seg("news", 50, [
                "Lanjing is 12 degrees and clear today",
                "The parliament session continues with debate on the report",
                "The lantern fair closes on 5 March",
                "The film festival closes on 7 March",
            ]),
            seg("weather", 20, [
                "Lanjing is 12 degrees and clear",
                "Cloudy in Nordport",
                "Crude oil is 78 orbis units a barrel; gas is 38 per megawatt-hour",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1400 UTC",
            ]),
        ],
    },
    {
        "id": "news5-004",
        "date": "2026-03-04",
        "weekday": "Wednesday",
        "start_utc": "1500",
        "lang": "ru",
        "service_name": "Russian service",
        "title": "Budget, local debt, football",
        "arcs": [],
        "entities": ["东华联邦", "南亚共和国", "澜京"],
        "required_names": ["Ланьцзин", "Федерация Дунхуа"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1500 UTC, Wednesday, 4 March 2026",
                "This is the Russian service",
            ]),
            seg("headlines", 40, [
                "The finance ministry presents a budget with a deficit of 3.8 percent of output",
                "Public service and rescue spending rises by 5.2 percent",
                "Eastland beats Nanya 2-1 in a World Cup qualifier",
            ]),
            seg("news", 90, [
                "The finance ministry presented the budget to parliament on Wednesday",
                "The deficit is 3.8 percent of output",
                "The budget includes measures to resolve local government debt",
                "The ministry says the measures will be carried out in stages",
                "Public service and rescue spending will rise by 5.2 percent",
                "The rise pays for public services and rescue work",
            ]),
            seg("news", 60, [
                "The local debt measures will be carried out in stages",
                "The finance ministry presented the plan with the budget",
                "The government says staged work reduces risk",
            ]),
            seg("news", 50, [
                "In sport, Eastland beat Nanya 2-1 in a World Cup qualifier",
                "The qualifier was played on Wednesday",
                "The qualifier is part of the World Cup qualifying campaign",
            ]),
            seg("weather", 20, [
                "Muggy in Nanya; the heat continues there",
                "Crude oil is 78 orbis units a barrel; gas is 38 per megawatt-hour",
                "Lanjing is cloudy",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1500 UTC",
            ]),
        ],
    },
    {
        "id": "news5-005",
        "date": "2026-03-05",
        "weekday": "Thursday",
        "start_utc": "1200",
        "lang": "zh",
        "service_name": "Chinese service",
        "title": "Buoys, fisheries, Europa CPI",
        "arcs": ["ARC-REEF"],
        "entities": ["东华联邦", "日升群岛国", "南洋共同体", "海屿", "东沧海洋保护区"],
        "required_names": ["东华联邦", "日升群岛国", "海屿", "东沧"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1200 UTC, Thursday, 5 March 2026",
                "This is the Chinese service",
            ]),
            seg("headlines", 40, [
                "An Eastland research vessel places six buoys in the Dongcang marine reserve",
                "Sunrise fisheries groups raise concerns",
                "Europa's inflation rate was 2.8 percent in February",
            ]),
            seg("news", 90, [
                "The Eastland research vessel Lance One placed six buoys in the Dongcang marine reserve today",
                "The buoys measure water temperature, salinity, currents and coral recovery",
                "Data will be updated daily for the reserve's scientific assessment",
                "The buoys avoid the main shipping lanes and carry yellow markers that flash at night",
                "The reserve authority says there is no new no-fishing zone",
                "Boats should keep their distance to avoid tangling nets",
            ]),
            seg("news", 60, [
                "In Sunrise, fisheries groups say the area is a traditional fishing ground",
                "The Sunrise Coast Guard says it will send a patrol vessel to observe",
                "Eastland's foreign ministry says it is ready to resolve the issue through working-level talks",
                "The two sides will meet in Haiyu",
                "There has been no standoff; the vessels are keeping their distance",
            ]),
            seg("news", 50, [
                "Europa's statistics office says consumer prices rose 2.8 percent in February from a year earlier",
                "The rate was unchanged from January",
                "Energy prices are rising more slowly, but food and services remain high",
                "The Europa Central Bank says it will decide on the basis of data",
                "The policy rate is 3.5 percent",
                "The Europa spring summit is on 14 March",
                "Europa stocks rose slightly today, with banks and utilities outperforming",
            ]),
            seg("weather", 20, [
                "Cloudy in Nordport, with a high of 13 degrees; cloudy in Lanjing, with a high of 15",
                "Haiyu is at 31 degrees with thunderstorms",
                "The East Cang Sea is at 24 degrees",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1200 UTC",
            ]),
        ],
    },
    {
        "id": "news5-006",
        "date": "2026-03-06",
        "weekday": "Friday",
        "start_utc": "1300",
        "lang": "en",
        "service_name": "English service",
        "title": "Coast Guard, OTO single window, storms",
        "arcs": ["ARC-REEF"],
        "entities": ["东华联邦", "日升群岛国", "南洋共同体", "海屿", "南湾", "榕屿"],
        "required_names": ["Haiyu", "Sunrise", "Eastland", "Nanyang"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1300 UTC, Friday, 6 March 2026",
                "This is the English service",
            ]),
            seg("headlines", 40, [
                "A Sunrise Coast Guard patrol vessel observes the buoys near the Dongcang reserve",
                "The OTO opens a trade-facilitation meeting in Haiyu and launches a port single-window pilot",
                "Thunderstorms affect parts of Nanyang",
            ]),
            seg("news", 90, [
                "A Sunrise Coast Guard patrol vessel observed the buoys near the Dongcang reserve today",
                "Sunrise says the patrol was checking navigation safety and fishing conditions",
                "Eastland says the buoys are scientific equipment and that it is ready to handle differences through talks",
                "The two sides are keeping their distance",
                "There has been no contact between the vessels",
            ]),
            seg("news", 60, [
                "The Orbis Trade Organization opened a trade-facilitation meeting in Haiyu",
                "It launched a port single-window pilot at Haiyu, Jindu and Kaviport",
                "Companies can submit comments during the pilot",
                "The pilot will be reviewed after three months",
            ]),
            seg("news", 50, [
                "In Nanyang, strong thunderstorms hit this afternoon",
                "Haiyu, Nanwan and Rongyu saw short heavy rain",
                "Some flights were delayed",
                "The meteorological service advises boats to return to port",
            ]),
            seg("weather", 20, [
                "Cloudy in Nordport, with a high of 13 degrees",
                "Haiyu is at 31 degrees with thunderstorms",
                "Crude oil is 78 orbis units a barrel; gas is 38 per megawatt-hour",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1300 UTC",
            ]),
        ],
    },
    {
        "id": "news5-007",
        "date": "2026-03-07",
        "weekday": "Saturday",
        "start_utc": "1400",
        "lang": "ja",
        "service_name": "Japanese service",
        "title": "Ambassador summoned, AIS, cricket",
        "arcs": ["ARC-REEF"],
        "entities": ["东华联邦", "日升群岛国", "南亚共和国", "英格利亚联邦", "霞见"],
        "required_names": ["東華連邦", "サンライズ", "霞見"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1400 UTC, Saturday, 7 March 2026",
                "This is the Japanese service",
            ]),
            seg("headlines", 40, [
                "Sunrise's foreign ministry summons Eastland's ambassador over the Dongcang buoys",
                "AIS data shows the Sunrise patrol vessel turned away near the reserve",
                "Nanya beats Inglia in a T20 qualifier",
            ]),
            seg("news", 90, [
                "Sunrise's foreign ministry summoned Eastland's ambassador today",
                "The ministry asked for an explanation of the buoys in the Dongcang reserve",
                "Eastland says the buoys are scientific equipment and the deployment is lawful",
                "The two sides agreed to continue working-level talks in Haiyu",
            ]),
            seg("news", 60, [
                "AIS data shows the Sunrise patrol vessel turned away near the reserve",
                "The vessel stayed outside the reserve boundary",
                "There was no contact with Eastland vessels",
                "Shipping in the area was not affected",
            ]),
            seg("news", 50, [
                "In sport, Nanya beat Inglia in a T20 qualifier",
                "The qualifier is part of the T20 campaign",
            ]),
            seg("weather", 20, [
                "Kasumi is 15 degrees",
                "Cloudy in Nordport, with a high of 12 degrees",
                "Crude oil is 78 orbis units a barrel; gas is 38 per megawatt-hour",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1400 UTC",
            ]),
        ],
    },
    {
        "id": "news5-008",
        "date": "2026-03-08",
        "weekday": "Sunday",
        "start_utc": "1500",
        "lang": "ru",
        "service_name": "Russian service",
        "title": "Shirare earthquake, transport, markets",
        "arcs": ["ARC-QUAKE"],
        "entities": ["日升群岛国", "白岭", "霞见", "松风", "海鸣"],
        "required_names": ["Сирарэ", "Архипелаг Жишэн"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1500 UTC, Sunday, 8 March 2026",
                "This is the Russian service",
            ]),
            seg("headlines", 40, [
                "A magnitude 6.8 earthquake strikes off Shirare in Sunrise",
                "A tsunami of up to 1.1 metres is observed; high-speed rail is suspended",
                "Sunrise stocks fall 1.8 percent",
            ]),
            seg("news", 90, [
                "A magnitude 6.8 earthquake struck off Shirare in Sunrise today",
                "The quake struck at a depth of about 18 kilometres",
                "Shirare port recorded a tsunami of up to 1.1 metres",
                "A tsunami advisory was issued and later lifted",
                "Strong shaking was felt in Shirare, Matsukaze and Uminari",
                "The Sunrise meteorological agency warns of aftershocks",
            ]),
            seg("news", 60, [
                "High-speed rail was suspended between Shirare and Matsukaze",
                "Trains are now shuttling between Kasumi and Matsukaze",
                "Shirare airport closed for runway checks",
                "A power station was shut down for inspection",
                "The utility says there is no external impact",
                "Some areas lost power; repairs are under way",
            ]),
            seg("news", 50, [
                "In markets, Sunrise stocks fell 1.8 percent",
                "The market closed lower",
                "Insurance shares rose",
            ]),
            seg("weather", 20, [
                "Snow in Shirare tonight, with a low of minus 2 degrees",
                "Cloudy in Lanjing, with a high of 18 degrees",
                "Crude oil is 78 orbis units a barrel; gas is 38 per megawatt-hour",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1500 UTC",
            ]),
        ],
    },
    {
        "id": "news5-009",
        "date": "2026-03-09",
        "weekday": "Monday",
        "start_utc": "1200",
        "lang": "zh",
        "service_name": "Chinese service",
        "title": "Copperbelt talks, spectrum conference, aftershocks",
        "arcs": ["ARC-COPPER", "ARC-ASH"],
        "entities": ["东华联邦", "南洋共同体", "海屿", "日升群岛国", "白岭"],
        "required_names": ["海屿", "铜带高原", "白岭"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1200 UTC, Monday, 9 March 2026",
                "This is the Chinese service",
            ]),
            seg("headlines", 40, [
                "Copperbelt labour talks continue; about 8,000 miners are affected",
                "The Orbis Spectrum Conference opens in Haiyu",
                "Aftershocks continue in Shirare",
            ]),
            seg("news", 90, [
                "Labour talks in the Copperbelt continue this week",
                "About 8,000 miners are affected, and output is down 40 percent",
                "The union is asking for a higher safety budget",
                "The company says the fall in copper prices limits its room",
                "Copper is at 8,900 orbis units a tonne",
            ]),
            seg("news", 60, [
                "The Orbis Spectrum Conference opened in Haiyu today",
                "42 delegations are taking part",
                "Delegations are discussing shortwave spectrum and next-generation mobile services",
                "The conference runs until 13 March",
            ]),
            seg("news", 50, [
                "In Sunrise, aftershocks continue after the 8 March earthquake",
                "A magnitude 5.1 aftershock was recorded today",
                "The 8 March earthquake was magnitude 6.8",
                "The meteorological agency warns of further shaking",
            ]),
            seg("weather", 20, [
                "Haiyu is at 31 degrees",
                "Cloudy in Nordport, with a high of 13 degrees",
                "Crude oil is 78 orbis units a barrel; copper is 8,900",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1200 UTC",
            ]),
        ],
    },
    {
        "id": "news5-010",
        "date": "2026-03-10",
        "weekday": "Tuesday",
        "start_utc": "1300",
        "lang": "en",
        "service_name": "English service",
        "title": "Collision, gas storage, grid",
        "arcs": ["ARC-GRID", "ARC-REEF"],
        "entities": ["东华联邦", "日升群岛国", "罗西亚联邦", "东沧海洋保护区", "北松城", "诺德港"],
        "required_names": ["Dongcang", "Severososk", "Rosia"],
        "segs": [
            seg("station_id", 20, [
                "IBC World Service, callsign FB-201",
                "12,095 kHz, the 25-metre band",
                "1300 UTC, Tuesday, 10 March 2026",
                "This is the English service",
            ]),
            seg("headlines", 40, [
                "A fishing boat and an Eastland research vessel collide near Dongcang; no one is hurt",
                "A gas storage facility in Severososk fails, and the grid frequency falls to 49.4 hertz",
                "Gas prices rise 12 percent",
            ]),
            seg("news", 90, [
                "A Sunrise fishing boat and the Eastland research vessel Lance One touched near Dongcang this morning",
                "The Sunrise fishing boat is the Eighth Shiomi",
                "No one was hurt",
                "Both vessels suffered light damage",
                "The two coast guards are in contact",
                "An investigation is under way",
            ]),
            seg("news", 60, [
                "A compressor at the Severososk gas storage site failed this morning",
                "The utility says equipment ageing caused the failure",
                "The Northland grid frequency fell to 49.4 hertz",
                "The outage lasted about 2 hours and affected about 3 million households",
                "Operators stabilised the grid",
                "There were no reports of injury",
            ]),
            seg("news", 50, [
                "In energy, Rosia cut gas exports after the storage failure",
                "Gas prices rose 12 percent",
                "Severososk is at minus 8 degrees",
                "Heating demand is high",
            ]),
            seg("weather", 20, [
                "Severososk is at minus 8 degrees",
                "Cloudy in Nordport, with a high of 11 degrees",
                "Crude oil is 78 orbis units a barrel; gas is up 12 percent",
            ]),
            seg("signoff", 20, [
                "This is IBC World Service, FB-201, 12,095 kHz",
                f"QSL cards go to {QSL}",
                "The next brief is tomorrow at 1300 UTC",
            ]),
        ],
    },
]


def seg_words(s: dict) -> int:
    """Target words scale with the fact count (about 9 words per fact)."""
    k = s["kind"]
    if k == "station_id":
        return 30
    if k == "signoff":
        return 28
    if k == "headlines":
        return 10 * len(s["facts"])
    if k == "weather":
        return 7 * len(s["facts"])
    return min(95, 9 * len(s["facts"]))


def main() -> None:
    for b in BRIEFS:
        b.setdefault("station", STATION)
        b.setdefault("station_name", STATION_NAME)
        b.setdefault("frequency_khz", FREQ)
        assert len(b["segs"]) == 7, b["id"]
        for s in b["segs"]:
            s["words"] = seg_words(s)
        assert sum(s["dur"] for s in b["segs"]) == 300, b["id"]
        b["target_words"] = sum(s["words"] for s in b["segs"])
        assert all(len(s["facts"]) >= 2 for s in b["segs"]), b["id"]
    OUT.write_text(json.dumps(BRIEFS, ensure_ascii=False, indent=2), encoding="utf-8")
    print("briefs", len(BRIEFS), "target words", [b["target_words"] for b in BRIEFS])


if __name__ == "__main__":
    main()
