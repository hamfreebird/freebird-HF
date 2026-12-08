#!/usr/bin/env python3
"""Parse the world bible into a machine-readable gazetteer.

Every name, coordinate and figure this tool returns comes from ``assets/world/``
at run time -- the markdown is the single source of truth, so a doc edit
propagates instead of drifting from a hard-coded copy.

Two things the docs do *not* state and this module supplies explicitly:

* ``NATIONS`` -- how the real Natural Earth polygons are assigned to the ten
  fictional polities. The world bible forbids real-world correspondence in the
  text, but its cities carry real coordinates (津渡 is Shanghai to four decimal
  places), so a geometric base has to be real; only the labels are fictional.
* ``FEATURES`` -- the mapping from the world's named mountains / rivers / lakes
  / chokepoints onto the real features whose dimensions the bible quotes
  (霞峰 3,776 m and 镜湖 1,642 m are Fuji and Baikal exactly).
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
WORLD = REPO_ROOT / "assets" / "world"

_COORD = re.compile(r"(-?\d+(?:\.\d+)?)\s*([NS])\s*,\s*(-?\d+(?:\.\d+)?)\s*([EW])?")


@dataclass(frozen=True)
class City:
    index: int
    name: str
    nation: str
    lat: float
    lon: float
    tz: str
    population_wan: float
    blurb: str


@dataclass(frozen=True)
class Station:
    callsign: str
    name: str
    nation: str
    cities: tuple[str, ...]
    power_kw: float
    freqs_khz: tuple[float, ...]
    languages: str
    utc_slots: str
    focus: str


def parse_coord(text: str) -> tuple[float, float]:
    """``34.5N, 118.2E`` / ``40.7N, -74.0`` / ``-6.2S, 106.8E`` -> (lat, lon)."""
    m = _COORD.search(text)
    if not m:
        raise ValueError(f"cannot parse coordinate: {text!r}")
    lat = float(m.group(1)) * (-1 if m.group(2).upper() == "S" else 1)
    lon = float(m.group(3))
    hemi = (m.group(4) or "").upper()
    if hemi == "W":
        lon = -abs(lon)
    elif hemi == "E":
        lon = abs(lon)
    return lat, lon


def _table_rows(path: Path, header_first_cell: str) -> list[list[str]]:
    """Return the cells of every markdown table row under the matching header."""
    rows: list[list[str]] = []
    active = False
    for line in path.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if not s.startswith("|"):
            if active and rows:
                break
            active = False
            continue
        cells = [c.strip() for c in s.strip("|").split("|")]
        if not active:
            active = cells[0].strip() == header_first_cell
            continue
        if set("".join(cells)) <= set("-: "):
            continue
        rows.append(cells)
    return rows


def load_cities() -> list[City]:
    rows = _table_rows(WORLD / "07_cities.md", "#")
    out: list[City] = []
    for cells in rows:
        if len(cells) < 6:
            continue
        try:
            idx = int(cells[0])
        except ValueError:
            continue
        lat, lon = parse_coord(cells[3])
        pop = cells[5].replace(",", "").strip()
        out.append(City(
            index=idx,
            name=cells[1],
            nation=cells[2],
            lat=lat,
            lon=lon,
            tz=cells[4],
            population_wan=float(pop) if pop else 0.0,
            blurb=cells[6] if len(cells) > 6 else "",
        ))
    return out


def load_stations() -> list[Station]:
    rows = _table_rows(WORLD / "11_stations.md", "呼号")
    out: list[Station] = []
    for cells in rows:
        if len(cells) < 7 or not cells[0].startswith("FB-"):
            continue
        nation, _, places = cells[2].partition("/")
        freqs = tuple(float(f.strip()) for f in cells[4].split(",") if f.strip())
        out.append(Station(
            callsign=cells[0],
            name=cells[1],
            nation=nation.strip(),
            cities=tuple(p.strip() for p in places.split("、") if p.strip()),
            power_kw=float(cells[3]),
            freqs_khz=freqs,
            languages=cells[5],
            utc_slots=cells[6],
            focus=cells[7] if len(cells) > 7 else "",
        ))
    return out


# --------------------------------------------------------------------------- #
# Real-geometry assignment
# --------------------------------------------------------------------------- #
#: Natural Earth polygon -> fictional polity. Keyed on NE's own attributes so
#: the partition is auditable and covers every country exactly once.
#: ``pop`` is the figure from the world bible, not a sum of real populations.
NATIONS: list[dict] = [
    {"id": "donghua", "name": "东华联邦", "short": "东华", "pop_m": 1420,
     "rule": "asia_east_except_japan"},
    {"id": "gelia", "name": "英格利亚联邦", "short": "英格利亚", "pop_m": 340,
     "rule": "north_america_except_latin"},
    {"id": "rosiya", "name": "罗西亚联邦", "short": "罗西亚", "pop_m": 150,
     "rule": "russia + cis"},
    {"id": "risheng", "name": "日升群岛国", "short": "日升", "pop_m": 120,
     "rule": "japan"},
    {"id": "europa", "name": "欧罗巴联盟", "short": "欧罗巴", "pop_m": 460,
     "rule": "europe_except_cis"},
    {"id": "nanya", "name": "南亚共和国", "short": "南亚", "pop_m": 1480,
     "rule": "southern_asia"},
    {"id": "xinyue", "name": "新月联盟", "short": "新月", "pop_m": 420,
     "rule": "western_asia + egypt"},
    {"id": "nanyang", "name": "南洋共同体", "short": "南洋", "pop_m": 680,
     "rule": "south_east_asia + oceania"},
    {"id": "afeilijia", "name": "阿非利加联盟", "short": "阿非利加", "pop_m": 1450,
     "rule": "africa_except_egypt"},
    {"id": "nanxin", "name": "南新大陆国家", "short": "南新", "pop_m": 350,
     "rule": "south_america + latin_north"},
    {"id": "nantan", "name": "南极国际科研区", "short": "南极", "pop_m": 0,
     "rule": "antarctica"},
]

CIS = {"Russia", "Belarus", "Ukraine", "Moldova", "Kazakhstan", "Uzbekistan",
       "Turkmenistan", "Kyrgyzstan", "Tajikistan", "Armenia", "Azerbaijan", "Georgia"}
LATIN_NORTH = {"Mexico", "Guatemala", "Belize", "Honduras", "El Salvador",
               "Nicaragua", "Costa Rica", "Panama", "Cuba", "Jamaica", "Haiti",
               "Dominican Republic", "Puerto Rico", "Trinidad and Tobago",
               "Bahamas", "Barbados", "Curaçao", "Aruba", "Grenada", "Saint Lucia",
               "Antigua and Barb.", "St. Vin. and Gren.", "Dominica", "St. Kitts and Nevis",
               "Cayman Is.", "Turks and Caicos Is.", "British Virgin Is.",
               "U.S. Virgin Is.", "Montserrat", "Anguilla", "Sint Maarten",
               "St. Martin", "St. Pierre and Miquelon", "Guadeloupe", "Martinique"}
CENTRAL_ASIA = {"Kazakhstan", "Uzbekistan", "Turkmenistan", "Kyrgyzstan", "Tajikistan"}

#: Natural Earth files a handful of mid-ocean islands under the pseudo-continent
#: "Seven seas (open ocean)"; without an explicit home they would fall through to
#: Antarctica. Assigned by where they actually sit.
OPEN_OCEAN_ISLANDS = {
    "South Georgia and the Islands": "nanxin",
    "British Indian Ocean Territory": "nanya",
    "Saint Helena": "afeilijia",
    "Seychelles": "afeilijia",
    "Mauritius": "afeilijia",
    "Maldives": "nanya",
    "French Southern and Antarctic Lands": "nantan",
    "Heard Island and McDonald Islands": "nantan",
}


def nation_for(admin: str, continent: str, subregion: str) -> str:
    """Map one Natural Earth country to a fictional polity id."""
    if admin in OPEN_OCEAN_ISLANDS:
        return OPEN_OCEAN_ISLANDS[admin]
    if continent == "Antarctica":
        return "nantan"
    if admin == "Japan":
        return "risheng"
    if admin == "Russia" or admin in CIS:
        return "rosiya"
    if admin == "Egypt":
        return "xinyue"
    if admin in CENTRAL_ASIA:
        return "donghua"
    if continent == "Africa":
        return "afeilijia"
    if continent == "Europe":
        return "europa"
    if continent == "Australia" or subregion in ("Australia and New Zealand", "Melanesia",
                                                 "Micronesia", "Polynesia"):
        return "nanyang"
    if subregion == "South-Eastern Asia":
        return "nanyang"
    if subregion == "Southern Asia":
        return "nanya"
    if subregion == "Western Asia":
        return "xinyue"
    if subregion == "Eastern Asia":
        return "donghua"
    if continent == "South America":
        return "nanxin"
    if continent == "North America":
        return "nanxin" if admin in LATIN_NORTH else "gelia"
    if continent == "Oceania":
        return "nanyang"
    if continent == "Asia":
        return "donghua"
    return "nantan"


NATION_BY_ID = {n["id"]: n for n in NATIONS}

#: Capital city per polity, from ``01_geography.md`` / ``07_cities.md``. Used
#: when a station has no single host city (national networks such as FB-108).
NATION_CAPITAL: dict[str, str] = {
    "东华": "澜京", "英格利亚": "诺德港", "罗西亚": "白石城", "日升": "霞见",
    "欧罗巴": "十字城", "南亚": "摩诃城", "新月": "月港", "南洋": "海屿",
    "阿非利加": "湖畔城", "南新": "银港", "南极": "极光站",
}


# --------------------------------------------------------------------------- #
# Named features of the world, mapped to the real feature the bible describes
# --------------------------------------------------------------------------- #
#: (kind, world name, real NE name to match, lat, lon, elevation_m, note)
RIVER_MAP: dict[str, str] = {
    "澜江": "Yangtze", "沧水": "Amur", "朔河": "Huang",
    "大罗河": "Volga", "白河": "Dnipro", "北流河": "Lena",
    "维尔河": "Rhine", "塞拉河": "Seine",
    "摩诃河": "Ganges", "苏摩河": "Brahmaputra",
    "绿河": "Amazonas", "大河": "Congo", "霞见川": "Ishikari",
}

LAKE_MAP: dict[str, str] = {
    "镜湖": "Lake Baikal",
    "银湖": "Lake Superior",
}

#: (world name, kind, lat, lon, elevation_m, note) -- coordinates are the real
#: peaks whose heights the bible quotes.
PEAKS: list[tuple[str, str, float, float, float, str]] = [
    ("苍梧山脉", "range", 35.50, 93.50, 6820, "东华西部；稀土、冰川"),
    ("高岭山脉", "range", 28.00, 86.90, 8611, "东华—南亚边界；高岭山口"),
    ("铁脊山脉", "range", 45.83, 6.86, 4810, "欧罗巴；滑雪、隧道"),
    ("北脊山脉", "range", 43.35, 42.44, 5642, "北陆；东西分界"),
    ("银脊山脉", "range", -32.65, -70.01, 6962, "南新；铜、锂"),
    ("南角山脉", "range", -29.30, 29.50, 2300, "阿非利加南端；葡萄酒"),
    ("霞峰", "volcano", 35.36, 138.73, 3776, "日升圣山；登山季 7–9 月"),
    ("卡瓦火山", "volcano", -6.10, 105.40, 2480, "南洋珊瑚群岛；3/12 喷发 VEI 3"),
    ("高岭山口", "pass", 28.10, 85.90, 4200, "东华—南亚唯一全年通车口岸"),
]

#: (world name, kind, lat, lon, width_km, note)
CHOKEPOINTS: list[tuple[str, str, float, float, float, str]] = [
    ("南洋海峡", "strait", 1.20, 103.60, 2.8, "大沧洋↔南沧洋；全球 28% 贸易"),
    ("新月运河", "canal", 30.50, 32.55, 193.0, "西沧洋↔南沧洋；人工"),
    ("新大陆地峡运河", "canal", 9.10, -79.70, 82.0, "大沧洋↔西沧洋；人工"),
    ("北寒航道", "route", 74.00, 110.00, 5600.0, "北寒洋沿岸；8–10 月通航"),
    ("南角航道", "route", -40.00, 20.00, 0.0, "阿非利加南端；运河替代"),
    ("珊瑚海峡", "strait", 8.00, 105.50, 60.0, "南洋海↔南沧洋；备用通道"),
]


if __name__ == "__main__":
    cities = load_cities()
    stations = load_stations()
    print(f"cities: {len(cities)}")
    for c in cities[:3]:
        print(f"  {c.name} ({c.nation}) {c.lat:.1f},{c.lon:.1f} {c.tz} pop={c.population_wan}万")
    print(f"stations: {len(stations)}")
    for s in stations[:3]:
        print(f"  {s.callsign} {s.name} {s.nation}/{s.cities} {s.power_kw}kW {s.freqs_khz}")
    print("nations:", len(NATIONS))
