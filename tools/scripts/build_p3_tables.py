#!/usr/bin/env python3
"""Build machine-readable P3 station and schedule tables.

The prose scripts are hand-written; this tool only turns the fixed P3
schedule into RON/TSV/JSON so game and theme tooling can consume it.
"""
from __future__ import annotations

import datetime as dt
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "assets" / "data"
SCRIPTS = ROOT / "assets" / "scripts" / "p3"

STATION = {
    "id": "FB-101",
    "name": "东华之声",
    "name_en": "Voice of Eastland",
    "callsign": "FB-101",
    "kind": "Broadcast",
    "kind_id": "broadcast",
    "country": "东华联邦",
    "country_code": "EH",
    "city": "澜京",
    "tx_sites": [
        {"name": "澜京", "lat": 34.5, "lon": 118.2},
        {"name": "明港", "lat": 38.9, "lon": 121.6},
        {"name": "榕川", "lat": 23.1, "lon": 113.3},
    ],
    "power_kw": 300.0,
    "antenna_gain_db": 12.0,
    "modulation": "Am",
    "bandwidth_hz": 9000.0,
    "languages": ["zh", "en", "ja", "ru"],
    "interval_signal": "三声钟 + 澜江号子 8 秒",
    "qsl": "澜京邮政 101 信箱",
    "tags": ["news", "public_service", "international"],
}

SERVICES = [
    {
        "language": "zh",
        "service": "zh",
        "frequency_khz": 7215,
        "band": "49m",
        "start_utc": "1200",
        "start_min": 720,
        "end_min": 725,
        "duration_min": 5,
        "target": "东华、南洋、全球华人",
        "program": "五点简报",
        "program_en": "Five-Minute Brief",
        "host": "林晚舟",
    },
    {
        "language": "en",
        "service": "en",
        "frequency_khz": 9580,
        "band": "31m",
        "start_utc": "1300",
        "start_min": 780,
        "end_min": 785,
        "duration_min": 5,
        "target": "全球",
        "program": "Five-Minute Brief",
        "program_en": "Five-Minute Brief",
        "host": "Daniel Fox",
    },
    {
        "language": "ja",
        "service": "ja",
        "frequency_khz": 11640,
        "band": "25m",
        "start_utc": "1400",
        "start_min": 840,
        "end_min": 845,
        "duration_min": 5,
        "target": "日升、日侨",
        "program": "五分間ニュース",
        "program_en": "Five-Minute News",
        "host": "森川葵",
    },
    {
        "language": "ru",
        "service": "ru",
        "frequency_khz": 15180,
        "band": "19m",
        "start_utc": "1500",
        "start_min": 900,
        "end_min": 905,
        "duration_min": 5,
        "target": "罗西亚、北陆",
        "program": "Пятиминутный выпуск",
        "program_en": "Five-Minute Bulletin",
        "host": "Ольга Петрова",
    },
]


def arcs_for(day: int) -> list[str]:
    if day <= 4:
        return ["ARC-DROUGHT"]
    if day <= 8:
        return ["ARC-REEF"]
    if day == 9:
        return ["ARC-COPPER", "ARC-ASH"]
    if day <= 11:
        return ["ARC-GRID", "ARC-ASH"]
    if day <= 16:
        return ["ARC-ASH", "ARC-REEF", "ARC-GRID"]
    if day == 17:
        return ["ARC-LAKE", "ARC-ASH", "ARC-GRID"]
    if day == 18:
        return ["ARC-LAKE", "ARC-ASH"]
    if day <= 25:
        return ["ARC-LAKE", "ARC-RATE", "ARC-WATER"]
    if day <= 27:
        return ["ARC-RATE", "ARC-GRID"]
    return ["ARC-RATE", "ARC-DROUGHT"]


def script_path(lang: str, date: str, hhmm: str) -> str:
    return f"assets/scripts/p3/{lang}/news-FB101-{lang}-{date.replace('-', '')}-{hhmm}.md"


def main() -> None:
    start = dt.date(2026, 3, 1)
    rows = []
    for offset in range(31):
        day = start + dt.timedelta(days=offset)
        date = day.isoformat()
        for svc in SERVICES:
            sid = f"news-FB101-{svc['language']}-{day.strftime('%Y%m%d')}-{svc['start_utc']}"
            path = script_path(svc["language"], date, svc["start_utc"])
            rows.append(
                {
                    "date": date,
                    "weekday": day.strftime("%A"),
                    "station": STATION["id"],
                    "language": svc["language"],
                    "service": svc["service"],
                    "start_utc": svc["start_utc"],
                    "start_min": svc["start_min"],
                    "end_min": svc["end_min"],
                    "duration_min": svc["duration_min"],
                    "frequency_khz": svc["frequency_khz"],
                    "band": svc["band"],
                    "program": svc["program"],
                    "script_id": sid,
                    "script_path": path,
                    "status": "written" if (ROOT / path).exists() else "planned",
                    "arcs": arcs_for(day.day),
                }
            )

    OUT.mkdir(parents=True, exist_ok=True)
    # TSV schedule
    fields = [
        "date", "weekday", "station", "language", "service", "start_utc",
        "start_min", "end_min", "duration_min", "frequency_khz", "band",
        "program", "script_id", "script_path", "status", "arcs",
    ]
    with (OUT / "p3_schedule.tsv").open("w", encoding="utf-8", newline="") as f:
        f.write("\t".join(fields) + "\n")
        for r in rows:
            vals = []
            for k in fields:
                v = r[k]
                vals.append(",".join(v) if isinstance(v, list) else str(v))
            f.write("\t".join(vals) + "\n")

    # TSV station services
    sf = [
        "station_id", "station_name", "name_en", "country", "country_code",
        "city", "power_kw", "language", "frequency_khz", "band", "start_utc",
        "start_min", "end_min", "duration_min", "target", "program",
        "program_en", "host", "interval_signal", "qsl", "script_id_template",
    ]
    with (OUT / "p3_stations.tsv").open("w", encoding="utf-8", newline="") as f:
        f.write("\t".join(sf) + "\n")
        for svc in SERVICES:
            f.write(
                "\t".join(
                    [
                        STATION["id"], STATION["name"], STATION["name_en"],
                        STATION["country"], STATION["country_code"], STATION["city"],
                        str(STATION["power_kw"]), svc["language"],
                        str(svc["frequency_khz"]), svc["band"], svc["start_utc"],
                        str(svc["start_min"]), str(svc["end_min"]),
                        str(svc["duration_min"]), svc["target"], svc["program"],
                        svc["program_en"], svc["host"], STATION["interval_signal"],
                        STATION["qsl"],
                        f"news-FB101-{svc['language']}-{{date}}-{svc['start_utc']}",
                    ]
                )
                + "\n"
            )

    # JSON
    (OUT / "p3_stations.json").write_text(
        json.dumps({**STATION, "services": SERVICES}, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    (OUT / "p3_schedule.json").write_text(
        json.dumps(rows, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )

    # RON station
    lines = ["("]
    for k in ["id", "name", "name_en", "callsign", "country", "country_code", "city"]:
        lines.append(f'  {k}: "{STATION[k]}",')
    lines.append("  kind: Broadcast,")
    lines.append('  kind_id: "broadcast",')
    lines.append("  tx_sites: [")
    for tx in STATION["tx_sites"]:
        lines.append(f'    (name: "{tx["name"]}", lat: {tx["lat"]}, lon: {tx["lon"]}),')
    lines.append("  ],")
    lines.append(f'  power_kw: {STATION["power_kw"]},')
    lines.append(f'  antenna_gain_db: {STATION["antenna_gain_db"]},')
    lines.append(f'  modulation: {STATION["modulation"]},')
    lines.append(f'  bandwidth_hz: {STATION["bandwidth_hz"]},')
    langs = ", ".join(f'"{x}"' for x in STATION["languages"])
    lines.append(f"  languages: [{langs}],")
    lines.append(f'  interval_signal: "{STATION["interval_signal"]}",')
    lines.append(f'  qsl: "{STATION["qsl"]}",')
    tags = ", ".join(f'"{x}"' for x in STATION["tags"])
    lines.append(f"  tags: [{tags}],")
    lines.append("  services: [")
    for s in SERVICES:
        lines.append("    (")
        lines.append(f'      language: "{s["language"]}",')
        lines.append(f'      service: "{s["service"]}",')
        lines.append(f'      frequency_khz: {s["frequency_khz"]},')
        lines.append(f'      band: "{s["band"]}",')
        lines.append(f'      start_utc: "{s["start_utc"]}",')
        lines.append(f'      start_min: {s["start_min"]},')
        lines.append(f'      end_min: {s["end_min"]},')
        lines.append(f'      duration_min: {s["duration_min"]},')
        lines.append(f'      target: "{s["target"]}",')
        lines.append(f'      program: "{s["program"]}",')
        lines.append(f'      program_en: "{s["program_en"]}",')
        lines.append(f'      host: "{s["host"]}",')
        lines.append(
            f'      script_id_template: "news-FB101-{s["language"]}-{{date}}-{s["start_utc"]}",'
        )
        lines.append("    ),")
    lines.append("  ],")
    lines.append(")")
    (OUT / "p3_stations.ron").write_text("\n".join(lines) + "\n", encoding="utf-8")

    # RON schedule
    sl = ["["]
    for r in rows:
        sl.append("  (")
        for k in ["date", "weekday", "station", "language", "service", "start_utc"]:
            sl.append(f'    {k}: "{r[k]}",')
        for k in ["start_min", "end_min", "duration_min", "frequency_khz"]:
            sl.append(f"    {k}: {r[k]},")
        sl.append(f'    band: "{r["band"]}",')
        sl.append(f'    program: "{r["program"]}",')
        sl.append(f'    script_id: "{r["script_id"]}",')
        sl.append(f'    script_path: "{r["script_path"]}",')
        sl.append(f'    status: "{r["status"]}",')
        arcs = ", ".join(f'"{a}"' for a in r["arcs"])
        sl.append(f"    arcs: [{arcs}],")
        sl.append("  ),")
    sl.append("]")
    (OUT / "p3_schedule.ron").write_text("\n".join(sl) + "\n", encoding="utf-8")

    written = sum(1 for r in rows if r["status"] == "written")
    print(f"P3 tables: {len(rows)} slots, {written} written, {len(rows)-written} planned")
    print("wrote assets/data/p3_{stations,schedule}.{tsv,json,ron}")


if __name__ == "__main__":
    main()
