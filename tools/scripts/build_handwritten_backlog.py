#!/usr/bin/env python3
"""Build the hand-written Chinese broadcast backlog for 2026-03.

This script writes *planning metadata only*. It does not generate, assemble,
or edit any script text. The 1,520 slots are the Chinese-language quota of
the five non-teaching categories in BROADCAST_SCRIPTS_PLAN.md §1.1:

    news 650, cult 300, life 300, rel 120, serv 150

Durations follow the §1.2 matrix. Slot timestamps are constrained to each
station's UTC on-air windows from assets/world/11_stations.md.

Output: assets/scripts/_meta/handwritten_zh_backlog.json
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from collections import defaultdict
from datetime import date, timedelta
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "assets" / "scripts"
OUT = SCRIPTS / "_meta" / "handwritten_zh_backlog.json"
ID_RE = re.compile(r'"id"\s*:\s*"([^"]+)"')

MONTH_START = date(2026, 3, 1)
DAYS = 31

# category -> exact quota and duration mix (BROADCAST_SCRIPTS_PLAN §1.1/§1.2)
CATEGORIES = {
    "news": {
        "count": 650,
        "mixes": {15: 260, 30: 228, 45: 130, 60: 32},
        "subcategory": "bulletin",
        "stations": ["FB-101", "FB-102", "FB-104", "FB-105", "FB-106",
                     "FB-107", "FB-201", "FB-301", "FB-401", "FB-801"],
        "shard_size": 2,
    },
    "cult": {
        "count": 300,
        "mixes": {15: 75, 30: 120, 45: 75, 60: 30},
        "subcategory": "culture",
        "stations": ["FB-103", "FB-101", "FB-201", "FB-301", "FB-401", "FB-801"],
        "shard_size": 2,
    },
    "life": {
        "count": 300,
        "mixes": {15: 90, 30: 135, 45: 75},
        "subcategory": "feature",
        "stations": ["FB-103", "FB-101", "FB-105", "FB-107",
                     "FB-201", "FB-401", "FB-801"],
        "shard_size": 2,
    },
    "rel": {
        "count": 120,
        "mixes": {15: 24, 30: 48, 45: 36, 60: 12},
        "subcategory": "religion",
        "stations": ["FB-711", "FB-714"],
        "shard_size": 1,
    },
    "serv": {
        "count": 150,
        "mixes": {5: 60, 10: 45, 15: 30, 30: 15},
        "subcategory": "practical",
        "stations": ["FB-881", "FB-882", "FB-883", "FB-884", "FB-885", "FB-802"],
        "shard_size": 3,
    },
}

# First-batch slots (b01), 4 per category, chosen to cover the duration matrix.
# (category, date, station, start_utc, duration_min)
SHOWCASE = [
    ("news", "2026-03-02", "FB-101", "0600", 15),
    ("news", "2026-03-08", "FB-401", "1200", 30),
    ("news", "2026-03-12", "FB-201", "1300", 45),
    ("news", "2026-03-17", "FB-102", "0600", 60),
    ("cult", "2026-03-04", "FB-103", "1400", 15),
    ("cult", "2026-03-10", "FB-101", "1100", 30),
    ("cult", "2026-03-14", "FB-201", "1400", 45),
    ("cult", "2026-03-21", "FB-301", "1400", 60),
    ("life", "2026-03-06", "FB-103", "1000", 15),
    ("life", "2026-03-11", "FB-105", "2200", 30),
    ("life", "2026-03-20", "FB-801", "1100", 30),
    ("life", "2026-03-26", "FB-201", "1600", 45),
    ("rel", "2026-03-06", "FB-711", "0500", 15),
    ("rel", "2026-03-13", "FB-711", "1200", 30),
    ("rel", "2026-03-20", "FB-714", "0900", 45),
    ("rel", "2026-03-29", "FB-711", "0500", 60),
    ("serv", "2026-03-13", "FB-882", "0900", 5),
    ("serv", "2026-03-20", "FB-884", "1000", 10),
    ("serv", "2026-03-25", "FB-885", "2100", 15),
    ("serv", "2026-03-18", "FB-881", "0600", 30),
]

# UTC windows in minutes from midnight; end is exclusive, 1440 = 24:00.
WINDOWS = {
    "FB-101": [(0, 120), (360, 600), (660, 1020), (1320, 1440)],
    "FB-102": [(0, 120), (360, 600), (1320, 1440)],
    "FB-103": [(600, 960), (1200, 1440)],
    "FB-104": [(60, 240), (540, 720)],
    "FB-105": [(0, 960), (1320, 1440)],
    "FB-106": [(0, 120), (360, 600), (1320, 1440)],
    "FB-107": [(240, 360), (1200, 1440)],
    "FB-201": [(0, 360), (540, 660), (720, 1080)],
    "FB-301": [(180, 420), (600, 780), (780, 1020)],
    "FB-401": [(0, 180), (360, 480), (540, 720), (720, 960)],
    "FB-801": [(0, 360), (660, 840)],
    "FB-802": [(0, 1440)],
    "FB-711": [(300, 360), (720, 780), (1140, 1200)],
    "FB-714": [(540, 600), (1200, 1320)],
    "FB-881": [(0, 1440)],
    "FB-882": [(0, 1440)],
    "FB-883": [(0, 1440)],
    "FB-884": [(540, 720), (1200, 1380)],
    "FB-885": [(0, 1440)],
    "FB-802": [(0, 1440)],
}

# Stations with 24h / every-three-hour rolling blocks use three-hour starts.
ROLLING_3H = {"FB-802", "FB-881", "FB-882", "FB-883", "FB-885"}


def candidate_starts(station: str) -> list[int]:
    """Return candidate start minutes (UTC) for one station/day."""
    if station in ROLLING_3H:
        return [h * 60 for h in range(0, 24, 3)]
    starts: list[int] = []
    for start, end in WINDOWS[station]:
        minute = start
        while minute < end:
            if minute + 5 <= end:  # at least a 5-minute block
                starts.append(minute)
            minute += 60
    return sorted(set(starts))


def fmt_hhmm(minute: int) -> str:
    return f"{minute // 60:02d}{minute % 60:02d}"


def slot_path(category: str, script_id: str) -> str:
    if category == "news":
        return f"assets/scripts/news/2026-03/zh/{script_id}.md"
    return f"assets/scripts/{category}/2026-03/{script_id}.md"


def known_ids() -> set[str]:
    ids: set[str] = set()
    for path in SCRIPTS.rglob("*.md"):
        try:
            text = path.read_text(encoding="utf-8", errors="ignore")[:2000]
        except OSError:
            continue
        for found in ID_RE.findall(text):
            ids.add(found)
    return ids


def spread_durations(mixes: dict[int, int], count: int) -> list[int]:
    """Deterministically spread a multiset of durations across `count` slots."""
    tiers = sorted(mixes.items())
    used = {d: 0 for d, _ in tiers}
    out: list[int] = []
    for pos in range(count):
        best = None
        best_key = None
        for dur, total in tiers:
            key = (total * (pos + 1) / count) - used[dur]
            if best_key is None or key > best_key:
                best_key = key
                best = dur
        used[best] += 1
        out.append(best)
    # Guarantee exact counts despite floating point ordering.
    assert all(used[d] == total for d, total in tiers), (used, mixes)
    return out


def build() -> dict:
    occupied_ids = known_ids()
    slots: list[dict] = []
    intervals: dict[tuple[str, str], list[tuple[int, int]]] = defaultdict(list)

    def try_place(cat: str, day_idx: int, station: str, start_min: int, dur: int) -> tuple[str, int] | None:
        day = MONTH_START + timedelta(days=day_idx)
        if station not in CATEGORIES[cat]["stations"]:
            return None
        end = start_min + dur
        # The start must be a legal station start and fit inside one window.
        if start_min not in candidate_starts(station):
            return None
        fits = any(w_start <= start_min and end <= w_end
                   for w_start, w_end in WINDOWS[station])
        if not fits:
            return None
        station_code = station.replace("-", "")
        script_id = f"{cat}-{station_code}-zh-{day.strftime('%Y%m%d')}-{fmt_hhmm(start_min)}"
        if script_id in occupied_ids:
            return None
        for s, e in intervals[(day.isoformat(), station)]:
            if not (end <= s or start_min >= e):
                return None
        occupied_ids.add(script_id)
        intervals[(day.isoformat(), station)].append((start_min, end))
        return script_id, start_min

    def make_slot(cat: str, day_idx: int, station: str, start_min: int,
                  dur: int, script_id: str, batch: str, shard_idx: int) -> dict:
        day = MONTH_START + timedelta(days=day_idx)
        return {
            "id": script_id,
            "category": cat,
            "subcategory": CATEGORIES[cat]["subcategory"],
            "station": station,
            "service": "zh",
            "date": day.isoformat(),
            "start_utc": fmt_hhmm(start_min),
            "duration_min": dur,
            "shard": f"{cat}-{shard_idx + 1:02d}",
            "batch": batch,
            "status": "queued",
            "path": slot_path(cat, script_id),
        }

    # Reserve showcase slots first.
    showcase_by_cat: dict[str, list[tuple[date, str, str, int]]] = defaultdict(list)
    for cat, date_s, station, hhmm, dur in SHOWCASE:
        d = date.fromisoformat(date_s)
        day_idx = (d - MONTH_START).days
        start_min = int(hhmm[:2]) * 60 + int(hhmm[2:])
        placed = try_place(cat, day_idx, station, start_min, dur)
        if placed is None:
            raise SystemExit(f"showcase slot cannot be placed: {cat} {date_s} {station} {hhmm} {dur}")
        script_id, _ = placed
        showcase_by_cat[cat].append((d, station, hhmm, dur))
        shard_idx = CATEGORIES[cat]["stations"].index(station) // CATEGORIES[cat]["shard_size"]
        slots.append(make_slot(cat, day_idx, station, start_min, dur, script_id, "b01", shard_idx))

    # Fill remaining slots day by day, spreading each category across the month.
    for cat, conf in CATEGORIES.items():
        total = conf["count"]
        remaining_mixes = dict(conf["mixes"])
        for _, _, _, dur in showcase_by_cat[cat]:
            remaining_mixes[dur] -= 1
            if remaining_mixes[dur] < 0:
                raise SystemExit(f"showcase exceeds mix for {cat} {dur}min")
        remaining_count = total - len(showcase_by_cat[cat])
        remaining_durs = spread_durations(
            {d: c for d, c in remaining_mixes.items() if c > 0}, remaining_count
        )
        # Per-day quotas include showcase slots on that day.
        showcase_days = defaultdict(int)
        for d, _, _, _ in showcase_by_cat[cat]:
            showcase_days[d.isoformat()] += 1
        base = total // DAYS
        extra = total % DAYS
        day_quotas = {}
        for day_idx in range(DAYS):
            d = (MONTH_START + timedelta(days=day_idx)).isoformat()
            quota = base + (1 if day_idx < extra else 0)
            day_quotas[d] = max(0, quota - showcase_days.get(d, 0))
        dur_iter = iter(remaining_durs)
        station_cursor = 0
        stations = conf["stations"]
        for day_idx in range(DAYS):
            day_s = (MONTH_START + timedelta(days=day_idx)).isoformat()
            need = day_quotas[day_s]
            attempts = 0
            while need > 0 and attempts < 2000:
                attempts += 1
                station = stations[station_cursor % len(stations)]
                station_cursor += 1
                dur = next(dur_iter, None)
                if dur is None:
                    break
                placed = None
                for start_min in candidate_starts(station):
                    res = try_place(cat, day_idx, station, start_min, dur)
                    if res is not None:
                        placed = res
                        break
                if placed is None:
                    # Try the next station with the same duration by rotating;
                    # put the duration back by re-inserting via a wrapper.
                    # Simple approach: try every other station directly.
                    for offset in range(1, len(stations)):
                        alt = stations[(station_cursor + offset) % len(stations)]
                        for start_min in candidate_starts(alt):
                            res = try_place(cat, day_idx, alt, start_min, dur)
                            if res is not None:
                                placed = res
                                station = alt
                                break
                        if placed is not None:
                            break
                if placed is None:
                    raise SystemExit(
                        f"cannot place remaining slot: {cat} {day_s} dur={dur} station={station}"
                    )
                script_id, start_min = placed
                shard_idx = stations.index(station) // conf["shard_size"]
                slots.append(make_slot(cat, day_idx, station, start_min, dur, script_id, "queued", shard_idx))
                need -= 1
            if need > 0:
                raise SystemExit(f"day quota not met: {cat} {day_s} need={need}")
        leftover = list(dur_iter)
        if leftover:
            raise SystemExit(f"duration iterator not exhausted for {cat}: {len(leftover)} left")

    # Sort: showcase first? Keep chronological within category, b01 first useful.
    order = {"news": 0, "cult": 1, "life": 2, "rel": 3, "serv": 4}
    slots.sort(key=lambda s: (s["batch"] != "b01", order[s["category"]], s["date"], s["start_utc"], s["station"]))
    for i, slot in enumerate(slots, 1):
        slot["seq"] = i
        full = ROOT / slot["path"]
        slot["status"] = "written" if full.exists() else "queued"

    by_cat = defaultdict(int)
    by_dur = defaultdict(lambda: defaultdict(int))
    by_status = defaultdict(int)
    by_batch = defaultdict(int)
    for s in slots:
        by_cat[s["category"]] += 1
        by_dur[s["category"]][s["duration_min"]] += 1
        by_status[s["status"]] += 1
        by_batch[s["batch"]] += 1

    return {
        "schema": "freebird-handwritten-backlog/1",
        "name": "2026-03 中文手写广播稿全量队列（五类，不含语言教学）",
        "month": "2026-03",
        "language": "zh",
        "note": "只含排期元数据，不含稿件正文；所有稿件须人工/代理手写，禁止本地 LLM 或模板拼接。",
        "source": "docs/BROADCAST_SCRIPTS_PLAN.md §1.1/§1.2 + assets/world/11_stations.md",
        "generated_by": "tools/scripts/build_handwritten_backlog.py",
        "counts": {
            "total": len(slots),
            "by_category": dict(by_cat),
            "by_duration": {k: dict(v) for k, v in by_dur.items()},
            "by_status": dict(by_status),
            "by_batch": dict(by_batch),
        },
        "first_batch": [s["id"] for s in slots if s["batch"] == "b01"],
        "slots": slots,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="check existing backlog instead of writing")
    parser.add_argument("--refresh-status", action="store_true",
                        help="re-read disk and update status only (no re-scheduling)")
    args = parser.parse_args()

    if args.check or args.refresh_status:
        if not OUT.exists():
            print(f"missing {OUT}", file=sys.stderr)
            return 2
        data = json.loads(OUT.read_text(encoding="utf-8"))
        if args.refresh_status:
            for slot in data["slots"]:
                slot["status"] = "written" if (ROOT / slot["path"]).exists() else "queued"
            counts = defaultdict(int)
            for slot in data["slots"]:
                counts[slot["status"]] += 1
            data["counts"]["by_status"] = dict(counts)
            OUT.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
            print("refreshed", OUT.relative_to(ROOT), dict(counts))
            return 0
        errs = []
        if data.get("counts", {}).get("total") != sum(c["count"] for c in CATEGORIES.values()):
            errs.append("total mismatch")
        if data.get("counts", {}).get("by_category") != {k: v["count"] for k, v in CATEGORIES.items()}:
            errs.append("category mismatch")
        seen = set()
        for slot in data.get("slots", []):
            if slot["id"] in seen:
                errs.append(f"duplicate id {slot['id']}")
            seen.add(slot["id"])
        if errs:
            print("\n".join(errs), file=sys.stderr)
            return 1
        print(f"ok: {len(data['slots'])} slots, {data['counts']['by_category']}")
        return 0

    data = build()
    OUT.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {OUT.relative_to(ROOT)}: {data['counts']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())