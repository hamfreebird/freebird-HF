#!/usr/bin/env python3
"""Render the canonical 2026-03 weather fact document from month_slice JSON.

Input : assets/data/wx/weather_2026-03.json
Output: assets/world/14_weather_2026-03.md

The comparison anchors below are transcribed from the canonical month slice
(assets/world/10_month_2026-03.md) and geography volume
(assets/world/01_geography.md).  Per the project decision, the month table wins
on conflict: the new document records the model baseline and lists every
disagreement explicitly instead of overwriting canonical numbers.

Usage
-----
    python tools/wx/render_weather_doc.py
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]

#: (date, city, anchor temperature C, source, note).  Only entries that name one
#: of the 48 cities can be compared numerically against the model.
ANCHORS = [
    ("2026-03-03", "澜京", 12.0, "10_month §1", "晴"),
    ("2026-03-07", "霞见", 15.0, "10_month §1", ""),
    ("2026-03-08", "白岭", -2.0, "10_month §1", ""),
    ("2026-03-09", "海屿", 31.0, "10_month §1", ""),
    ("2026-03-10", "北松城", -8.0, "10_month §1", ""),
    ("2026-03-11", "诺德港", 8.0, "10_month §1", "雨"),
    ("2026-03-14", "十字城", 11.0, "10_month §1", "雨"),
    ("2026-03-16", "海屿", 32.0, "10_month §1", ""),
    ("2026-03-19", "霞见", 16.0, "10_month §1", "樱花初开"),
    ("2026-03-21", "月港", 28.0, "10_month §1", ""),
    ("2026-03-22", "摩诃城", 44.6, "10_month §1; 01 §5.2", ""),
    ("2026-03-22", "卡维港", 41.0, "01_geography §5.2", ""),
    ("2026-03-23", "鹭汀", 22.0, "10_month §1", ""),
    ("2026-03-24", "海屿", 31.0, "10_month §1", "雷暴"),
    ("2026-03-26", "银港", 24.0, "10_month §1", ""),
    ("2026-03-27", "北松城", -2.0, "10_month §1", ""),
    ("2026-03-29", "霞见", 18.0, "10_month §1", "樱花满开"),
    ("2026-03-30", "澜京", 16.0, "10_month §1", ""),
]

NON_CITY_ANCHORS = [
    ("2026-03-02", "南亚", "36 °C", "10_month §1"),
    ("2026-03-05", "东沧海", "24 °C", "10_month §1"),
    ("2026-03-17", "高岭", "4 °C 雨", "10_month §1"),
    ("2026-03-28", "银原", "30 °C 晴", "10_month §1"),
]

QUALITATIVE_EVENTS = [
    "3/1–3/7 东华春雨；欧罗巴大风；南亚干热；北陆寒潮（10_month §4）",
    "3/6、3/9–3/11、3/23–3/25 南洋雷暴（10_month §1/§4）",
    "3/15 东华朔北沙尘暴，PM10 800、能见度 500 m（10_month §1/§4、01 §5.2）",
    "3/16–3/17 高岭降雨，冰湖溃决（10_month §4、01 §5.2）",
    "3/18 欧罗巴维尔河洪水，十字城水位 +1.8 m（10_month §1/§4、01 §5.2）",
    "3/19–3/21 新月沙尘（10_month §4）",
    "3/22 南亚热浪；3/26–3/28 南亚热浪持续（10_month §4）",
    "3/28 南新银原干旱，降水仅为常年 35%（10_month §4、01 §5.2）",
    "3/1–3/31 火山灰（3/12–3/18）、樱花前线、春分等非气象或物候事件（10_month §4）",
]


def fmt(v, nd=1):
    if v is None:
        return "—"
    return f"{v:.{nd}f}" if isinstance(v, float) else str(v)


def day_table_lines(days: list[dict], with_impacts: bool = True) -> list[str]:
    head = "| 日期 | 最高 °C | 最低 °C | 均温 °C | 最大风 m/s | 均风 m/s | 气压 hPa |"
    sep = "|---|---:|---:|---:|---:|---:|---:|"
    if with_impacts:
        head += " 标记 |"
        sep += "---|"
    lines = [head, sep]
    for d in days:
        row = (
            f"| {d['date'][5:]} | {fmt(d['t2m_max_degc'])} | {fmt(d['t2m_min_degc'])} | "
            f"{fmt(d['t2m_mean_degc'])} | {fmt(d['ws10m_max_ms'])} | {fmt(d['ws10m_mean_ms'])} | "
            f"{fmt(d['msl_mean_hpa'])} |"
        )
        if with_impacts:
            tags = ",".join(i["id"] for i in d.get("impacts", []))
            row += f" {tags} |"
        lines.append(row)
    return lines


def summary_row(obj: dict, first_col: str) -> str:
    ms = obj["month_summary"]
    return (
        f"| {first_col} | {fmt(ms['t2m_mean_degc'])} | {fmt(ms['t2m_max_degc'])} | "
        f"{fmt(ms['t2m_min_degc'])} | {fmt(ms['ws10m_mean_ms'])} | {fmt(ms['ws10m_max_ms'])} | "
        f"{fmt(ms['msl_mean_hpa'])} |"
    )


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--json", type=Path, default=REPO_ROOT / "assets" / "data" / "wx" / "weather_2026-03.json")
    ap.add_argument("--out", type=Path, default=REPO_ROOT / "assets" / "world" / "14_weather_2026-03.md")
    ap.add_argument("--manifest", type=Path,
                    default=REPO_ROOT / "local_assets" / "wx_runs" / "aurora_virtual_2026-03" / "manifest.json")
    args = ap.parse_args(list(argv) if argv is not None else None)

    doc = json.loads(args.json.read_text(encoding="utf-8"))
    cities = doc["cities"]
    nations = doc["nations"]
    zones = doc["climate_zones"]
    city_by_name = {c["name"]: c for c in cities}

    manifest = {}
    if args.manifest.exists():
        manifest = json.loads(args.manifest.read_text(encoding="utf-8"))

    # ---- anchor comparison ----
    anchor_rows = []
    in_range = 0
    above = 0
    below = 0
    for date_s, city, val, src, note in ANCHORS:
        c = city_by_name[city]
        day = next(d for d in c["days"] if d["date"] == date_s)
        tmin, tmax, tmean = day["t2m_min_degc"], day["t2m_max_degc"], day["t2m_mean_degc"]
        if val > tmax + 1.0:
            status = "高于模型最高"
            delta = f"高 {val - tmax:.1f} °C"
            above += 1
        elif val < tmin - 1.0:
            status = "低于模型最低"
            delta = f"低 {tmin - val:.1f} °C"
            below += 1
        else:
            status = "落在模型日内区间"
            delta = "—"
            in_range += 1
        anchor_rows.append((date_s[5:], city, f"{val:g} °C", f"{tmin:.1f} ~ {tmax:.1f}", f"{tmean:.1f}",
                            delta, status, src + (f"（{note}）" if note else "")))

    # ---- headline stats ----
    warmest = max(cities, key=lambda c: c["month_summary"]["t2m_mean_degc"])
    coldest = min(cities, key=lambda c: c["month_summary"]["t2m_mean_degc"])
    windiest = max(cities, key=lambda c: c["month_summary"]["ws10m_mean_ms"])
    heat_days = sum(1 for c in cities for d in c["days"] if any(i["id"] == "heat_stress" for i in d["impacts"]))
    freeze_days = sum(1 for c in cities for d in c["days"] if any(i["id"] == "freeze" for i in d["impacts"]))
    gale_days = sum(1 for c in cities for d in c["days"] if any(i["id"] == "gale" for i in d["impacts"]))
    city_mean = sum(c["month_summary"]["t2m_mean_degc"] for c in cities) / len(cities)

    L: list[str] = []
    L.append("# 14 · 2026 年 3 月全球天气事实（虚拟切片 · Aurora 整月演算）")
    L.append("")
    L.append("> 用途：本世界的逐日天气**事实底座**。城市/政体/气候带的逐日气温、风、气压等数字直接引自 "
             "[`assets/data/wx/weather_2026-03.json`](../data/wx/weather_2026-03.json)（schema `freebird-weather-facts/2`）；"
             "稿件里的天气数字查本册即可，不要另行编造。")
    L.append("> **优先级**：本册是模型基线；与 [`10_month_2026-03.md`](10_month_2026-03.md) 和 "
             "[`01_geography.md`](01_geography.md) 已有的天气锚点冲突时，**以月表/地理册为准**（见 §3 与 §7）。")
    L.append("> 生成日期：2026-12-28（世界时）。模型：Microsoft **Aurora** 1.3B（`aurora-0.25-finetuned.ckpt` + LoRA），"
             "0.45° 网格，CPU 推理。")
    L.append("")
    L.append("## 0. 关键数字")
    L.append("")
    L.append(f"- 48 城月均温（算术平均）：**{city_mean:.1f} °C**；最暖 **{warmest['name']}**"
             f"（{warmest['month_summary']['t2m_mean_degc']:.1f} °C），最冷 **{coldest['name']}**"
             f"（{coldest['month_summary']['t2m_mean_degc']:.1f} °C），平均风最大 **{windiest['name']}**"
             f"（{windiest['month_summary']['ws10m_mean_ms']:.1f} m/s）。")
    L.append(f"- 48 城 × 31 天中：`heat_stress`（日最高 ≥ 35 °C）**{heat_days}** 个城市-日；"
             f"`freeze`（日最低 ≤ 0 °C）**{freeze_days}** 个城市-日；`gale`（日最大风 ≥ 10.8 m/s）**{gale_days}** 个城市-日。")
    L.append(f"- 月表 18 条城市温度锚点对照：**{in_range}** 条落在模型日内最低–最高区间，"
             f"**{above}** 条高于模型最高（月表优先，保留锚点），**{below}** 条低于模型最低。逐条见 §3。")
    L.append("- 模型没有降水、湿度（露点）、辐射、能见度、气溶胶通道：这些字段**标为不可用，不编造**；"
             "月表里的雨、雷暴、沙尘、干旱、洪水、火山灰、樱花等事件仍以月表为准（§7）。")
    L.append("")
    L.append("## 1. 数据来源与生成方法")
    L.append("")
    L.append("### 1.1 虚拟气候切片（2026-03-01 00Z）")
    L.append("")
    L.append("- 底本：真实 ERA5 **2024-09-29 00Z** 分析场（`local_assets/wx_runs/init_2024092900.nc`，721×1440、13 层、2 帧历史）。"
             "CDS 的 ERA5 数据集许可未被接受（403），真实 2026-03 分析场不可得；且本世界是架空世界，"
             "需要的是一份**呈现 3 月气候态**的虚拟初值，而不是真实日期重放。")
    L.append("- 方法（`tools/wx/make_virtual_slice.py`）：")
    L.append("  1. **太阳辐射差**：用 Cooper 赤纬公式算 9 月 29 日与 3 月 1 日的日均大气顶辐射，"
             "ΔQ = Q(3/1) − Q(9/29)，北半球为负、南半球为正（±38 W/m² 截断）。")
    L.append("  2. **温度季节订正**：ΔT = k(半球, 陆/海) × ΔQ，k = 北半球陆地 0.42、北半球海洋 0.22、"
             "南半球陆地 0.25、南半球海洋 0.16 K/(W/m²)；15°S–15°N 平滑过渡；13 层气温按固定层权重同步订正"
             "（1000–700 hPa 1.0 → 50 hPa 0.30）。")
    L.append("  3. **湿度订正**：保持相对湿度大致不变，q_new = q_old × es(T_new)/es(T_old)（Magnus 公式）。")
    L.append("  4. **位势订正**：自 1000 hPa 向上按静力关系积分 Δz = (Rd/g)·ΔT层·ln(p下/p上)。")
    L.append("  5. **保持不变**：10 m 风、海平面气压、静态场（z/lsm/slt）沿用真实分析场的环流型——"
             "这是“真实的 9 月末环流 + 3 月热力学”的折中。")
    L.append("- 订正后初值统计：2 m 气温均值 280.13 → **278.65 K**，范围 **216.9–315.9 K**；"
             "850 hPa 比湿 0–0.0244 kg/kg；500 hPa 位势 46 103–58 195 m²/s²；无 NaN。"
             "完整参数见 `local_assets/wx_runs/virtual_2026-03-01/virtual_slice.json`（本地，不入库）。")
    L.append("- 两帧历史（2026-02-28 18Z、2026-03-01 00Z）由 2024-09-28 18Z、2024-09-29 00Z 同法订正，仅把时间元数据改为 2026-03-01 00Z。")
    L.append("")
    L.append("### 1.2 Aurora 整月演算")
    L.append("")
    steps = doc["provenance"]["steps_simulated"]
    line = f"- 自 2026-03-01 00Z 起，6 小时步长自回归 **{steps}** 步（覆盖 3/1 00Z → 4/1 00Z；"
    line += "第 124 步为 4/1 00Z 边界步，不计入 3 月逐日统计）。"
    if manifest:
        hrs = manifest.get("rollout_seconds", 0) / 3600.0
        line += (f" 实测 **{manifest.get('seconds_per_step', 0):.1f} s/步**、总时长 **{hrs:.2f} 小时**、"
                 f"峰值内存 **{manifest.get('peak_rss_mb', 0) / 1024:.1f} GB**（CPU {manifest.get('threads', '?')} 线程）。")
    L.append(line)
    L.append("- 分辨率 0.45°（400×800，纬度 90° 至 −89.55°）；每步落盘 7 个 2D 场：`2t`、`10u`、`10v`、`msl`、`z500`、`t850`、`q850`。"
             "共 124 个 NetCDF 文件（本地 `local_assets/wx_runs/aurora_virtual_2026-03/`，不入库）。")
    L.append("")
    L.append("## 2. 字段、单位与统计口径")
    L.append("")
    L.append("| 字段 | 单位 | 来源/换算 | 说明 |")
    L.append("|---|---|---|---|")
    L.append("| `t2m_max_degc` / `t2m_min_degc` / `t2m_mean_degc` | °C | 2 m 气温 K − 273.15；当日 00/06/12/18 UTC 四次的最高/最低/平均 | **6 小时采样极值**，真实日极值可能更极端 |")
    L.append("| `ws10m_max_ms` / `ws10m_mean_ms` | m/s | √(10u²+10v²) 的最高/平均 | 10 m 风速 |")
    L.append("| `msl_mean_hpa` | hPa | 海平面气压 Pa / 100，四次平均 | — |")
    L.append("| `t850_mean_degc` | °C | 850 hPa 温度四次平均 | 仅 JSON（城市/政体/气候带逐日记录都含） |")
    L.append("| `z500_gpm_mean` | 位势米 | 500 hPa 位势 m²/s² / 9.80665，四次平均 | 仅 JSON（同上） |")
    L.append("| `q850_mean_gkg` | g/kg | 850 hPa 比湿 × 1000，四次平均（负值截为 0） | 仅 JSON（同上） |")
    L.append("")
    L.append("**模型不提供的字段（不编造）**：`precip_mm_day`（无降水通道）、`rh_mean_pct`（无露点/湿度）、"
             "`ssr_mj_m2_day`（无辐射）、`visibility_km`（未建模）、气溶胶/PM10（未建模）。")
    L.append("")
    L.append("**采样与聚合**：")
    L.append("- 日期为 **UTC 日**；每日 4 个采样（00/06/12/18 UTC）；3/1 00Z 取自重网格后的虚拟初值，"
             "3/1 06Z–3/31 18Z 取自 rollout 第 1–123 步。")
    L.append("- **48 城**：按 [`07_cities.md`](07_cities.md) 的坐标，在 0.45° 格点上做双线性插值后按日聚合；"
             "城市时区仅作参考，不改变 UTC 日口径。")
    L.append("- **11 政体 / 8 气候带**（区域统计）：用 `assets/data/geo/world_nations.geojson` 与 "
             "`world_climate.geojson` 的多边形圈出格点；均值按 **cos(纬度) 面积加权**；政体/气候带的"
             "“最高/最低”是区域内格点日最高/日最低的极值（不是面积平均的极值）。")
    L.append("- 区域覆盖格点数：" + "、".join(f"{n['short']} {n['cells']}" for n in nations) +
             "；" + "、".join(f"{z['name']} {z['cells']}" for z in zones) + "。")
    L.append("")
    L.append("**影响标记（只列模型可算的）**：")
    L.append("")
    L.append("| 标记 | 规则 | 依据 |")
    L.append("|---|---|---|")
    L.append("| `heat_stress` | 日最高气温 ≥ 35 °C | 人体热应激 |")
    L.append("| `freeze` | 日最低气温 ≤ 0 °C | 霜冻/道路结冰 |")
    L.append("| `gale` | 10 m 风速 ≥ 10.8 m/s | 蒲福 6 级下限 |")
    L.append("")
    L.append("不可计算的标记（`heavy_rain`、`humid_stress`、`low_insolation`）因缺少降水/湿度/辐射通道而省略，"
             "不写进 JSON 的 `impacts`。")
    L.append("")
    L.append("**优先级**：本册逐日表是模型基线事实；凡与 `10_month_2026-03.md` / `01_geography.md` 冲突，以月表/地理册为准，"
             "本册保留模型值并在 §3/§7 标注“月表锚点覆盖”。")
    L.append("")
    L.append("## 3. 月表温度锚点对照（月表优先）")
    L.append("")
    L.append("锚点语义是月表当日代表温度（多为白天/体感值），与四采样统计不是同一口径；这里只检查量级与排序。"
             f"**{in_range}/18** 落在模型日内最低–最高区间；**{above}** 条高于模型最高；**{below}** 条低于模型最低。")
    L.append("")
    L.append("| 日期 | 城市 | 月表锚点 | 模型 最低–最高 °C | 模型均温 °C | 与模型区间 | 判定 | 出处 |")
    L.append("|---|---|---:|---|---:|---|---|---|")
    for row in anchor_rows:
        L.append("| " + " | ".join(row) + " |")
    L.append("")
    L.append("模型区间外的锚点，按约定**以月表锚点为准**（保留原数字，不回改）；模型值只作为逐日基线，"
             "在写稿需要“当天其他时段/其他城市”的数字时使用。")
    L.append("")
    L.append("**非 48 城锚点（不与城市逐日表比对，保持月表原文）**：")
    L.append("")
    L.append("| 日期 | 地点 | 月表值 | 出处 |")
    L.append("|---|---|---|---|")
    for d, place, val, src in NON_CITY_ANCHORS:
        L.append(f"| {d[5:]} | {place} | {val} | {src} |")
    L.append("")
    L.append("## 4. 11 政体逐日汇总")
    L.append("")
    L.append("### 4.1 月度概览")
    L.append("")
    L.append("| 政体 | 月均温 °C | 月最高 °C | 月最低 °C | 月均风 m/s | 月最大风 m/s | 月均气压 hPa |")
    L.append("|---|---:|---:|---:|---:|---:|---:|")
    for n in nations:
        L.append(summary_row(n, n["name"]))
    L.append("")
    L.append("### 4.2 逐日表")
    L.append("")
    for n in nations:
        L.append(f"#### {n['name']}（{n['short']} · {n['cells']} 格点）")
        L.append("")
        L.extend(day_table_lines(n["days"]))
        L.append("")
    L.append("## 5. 8 气候带逐日汇总")
    L.append("")
    L.append("### 5.1 月度概览")
    L.append("")
    L.append("| 气候带 | 月均温 °C | 月最高 °C | 月最低 °C | 月均风 m/s | 月最大风 m/s | 月均气压 hPa |")
    L.append("|---|---:|---:|---:|---:|---:|---:|")
    for z in zones:
        L.append(summary_row(z, z["name"]))
    L.append("")
    L.append("### 5.2 逐日表")
    L.append("")
    for z in zones:
        L.append(f"#### {z['name']}（{z['cells']} 格点）")
        L.append("")
        L.extend(day_table_lines(z["days"]))
        L.append("")
    L.append("## 6. 48 城逐日明细")
    L.append("")
    L.append("### 6.1 月度概览")
    L.append("")
    L.append("| # | 城市 | 政体 | 时区 | 月均温 °C | 月最高 °C | 月最低 °C | 月均风 m/s | 月最大风 m/s | 月均气压 hPa |")
    L.append("|---:|---|---|---|---:|---:|---:|---:|---:|---:|")
    for c in cities:
        ms = c["month_summary"]
        L.append(f"| {c['index']} | {c['name']} | {c['nation']} | {c['tz']} | {ms['t2m_mean_degc']:.1f} | "
                 f"{ms['t2m_max_degc']:.1f} | {ms['t2m_min_degc']:.1f} | {ms['ws10m_mean_ms']:.1f} | "
                 f"{ms['ws10m_max_ms']:.1f} | {ms['msl_mean_hpa']:.1f} |")
    L.append("")
    L.append("### 6.2 逐日表（按政体分组）")
    L.append("")
    for n in nations:
        nc = [c for c in cities if c["nation"] == n["short"]]
        if not nc:
            continue
        L.append(f"### {n['name']}")
        L.append("")
        for c in nc:
            L.append(f"#### {c['index']:02d} {c['name']}（{c['tz']} · {c['lat']:.1f}, {c['lon']:.1f}）")
            L.append("")
            L.extend(day_table_lines(c["days"]))
            L.append("")
    L.append("## 7. 偏差与缺口清单")
    L.append("")
    L.append("### 7.1 月表锚点覆盖（模型算不到 / 对不上，以月表为准）")
    L.append("")
    for row in anchor_rows:
        if row[6] != "落在模型日内区间":
            L.append(f"- **{row[0]} {row[1]}**：月表 {row[2]}，模型日内 {row[3]} °C（均温 {row[4]} °C），"
                     f"判定：{row[6]}（{row[5]}）→ **保留月表锚点**。")
    L.append("")
    L.append("### 7.2 模型无法核验的定性天气事件（保留月表原文）")
    L.append("")
    for e in QUALITATIVE_EVENTS:
        L.append(f"- {e}")
    L.append("")
    L.append("### 7.3 已知限制")
    L.append("")
    L.append("1. **虚拟初值**不是真实的 2026-03-01 分析场：是 2024-09-29 真实 ERA5 经太阳辐射驱动的季节订正；"
             "环流型（风、气压）仍带 9 月末特征。")
    L.append("2. **长 rollout 漂移**：Aurora 为中期预报模型，31 天自回归会逐渐向气候态平滑、损失逐日天气细节；"
             "全格点未加权平均 2 m 气温从 3/1 的 5.8 °C 升至 3/3 的 6.0 °C，回落至 3/18 的 4.0 °C，月末回到 5.0 °C"
             "（月内漂移约 2 K）。逐日数字应作为“世界自己的天气”使用，不应作为真实天气预报。")
    L.append("3. **6 小时采样极值**：日最高/最低只取 00/06/12/18 UTC 四个瞬时值，真实极值可能更极端（如白天最高温被低估）。")
    L.append("4. **缺失通道**：降水、相对湿度、太阳辐射、能见度、PM10 不可用；依赖这些量的月表事件（春雨、雷暴、沙尘、干旱、洪水）"
             "无法用本模型核验，仍以月表为准。")
    L.append("5. **区域聚合**：政体/气候带是格点面积加权统计，边界格点近似；小区域（如日升群岛 190 格点）代表性弱于大区域。")
    L.append("")
    L.append("## 8. 数据文件与复现")
    L.append("")
    L.append("- 机器可读数据：[`assets/data/wx/weather_2026-03.json`](../data/wx/weather_2026-03.json)（schema `freebird-weather-facts/2`；"
             "含 48 城 / 11 政体 / 8 气候带的 31 天逐日记录、月汇总、影响标记、不可用字段说明）。")
    L.append("- 本地中间产物（gitignored，不入库）：`local_assets/wx_runs/virtual_2026-03-01/init_2026030100.nc`（349 MB 虚拟初值）、"
             "`local_assets/wx_runs/aurora_virtual_2026-03/001.nc … 124.nc`（124 步场，约 1.1 GB）、`manifest.json`。")
    L.append("- 复现：")
    L.append("")
    L.append("```powershell")
    L.append('$py = "local_assets\\.venv-wx\\Scripts\\python.exe"')
    L.append("& $py tools\\wx\\make_virtual_slice.py")
    L.append("& $py tools\\wx\\run_aurora.py --model finetuned --input local_assets\\wx_runs\\virtual_2026-03-01\\init_2026030100.nc `")
    L.append("    --regrid 0.45 --steps 124 --out local_assets\\wx_runs\\aurora_virtual_2026-03 --threads 12")
    L.append("& $py tools\\wx\\month_slice.py")
    L.append("& $py tools\\wx\\render_weather_doc.py")
    L.append("```")
    L.append("")
    L.append("## 修订记录")
    L.append("")
    L.append("| 版本 | 日期 | 变更 |")
    L.append("|---|---|---|")
    L.append("| v1.0 | 2026-12-28 | 首版：虚拟 3 月 1 日气候切片 → Aurora 1.3B 124 步整月演算 → 48 城 / 11 政体 / 8 气候带逐日事实 |")
    L.append("")

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text("\n".join(L), encoding="utf-8")
    print(f"[doc] wrote {args.out} ({args.out.stat().st_size / 1024:.0f} KB, {len(L)} lines)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())