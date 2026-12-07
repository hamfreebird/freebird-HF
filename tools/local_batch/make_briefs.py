#!/usr/bin/env python3
"""Build the first 250 news briefs from 25 curated topics x 10 variants."""
from __future__ import annotations

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets" / "scripts" / "_briefs" / "p5news_01.json"

TOPICS = [
    ("Reservoir limits", "3月{d}日，摩诃城及周边水库蓄水降至{28}%，限水继续；市政府把供水车增加到每天{3}次，医院和学校优先。写居民排队、农业用水和气象预报三条线。"),
    ("Copperbelt talks", "3月{d}日，铜带高原劳资谈判进入关键一周；工会要求提高安全预算，公司说铜价下跌压缩空间。写谈判、铜价波动和矿区商店恢复三条线。"),
    ("Kava ash", "3月{d}日，卡瓦火山灰云变薄，珊瑚港机场恢复{40}架次；渔业评估仍在进行。写航空、渔业和居民健康三条线。"),
    ("Shirare recovery", "3月{d}日，白岭地震后第{3}天，山区安置点仍缺取暖设备；工程队抢修公路。写安置、交通和学校复课三条线。"),
    ("Gaoling water", "3月{d}日，高岭冰湖溃决后第三周，三个供水点恢复，山区公路仍限行；气温回升，融雪加快。写供水、道路和河道安全。"),
    ("Coral reef", "3月{d}日，东沧海洋保护区珊瑚白化范围扩大到{12}%；科研船完成新一轮水温测量。写生态、渔业和旅游三条线。"),
    ("Strait shipping", "3月{d}日，南洋海峡通行量恢复到正常水平的{70}%；航运公司仍保留绕行预案。写航运、保险和港口效率。"),
    ("Trade talks", "3月{d}日，东华与英格利亚经贸对话进入第二天，关税、航运和芯片是重点；双方同意再设工作组。写谈判、企业和市场反应。"),
    ("Sunrise rates", "3月{d}日，日升央行加息后第一周，房贷利率上升，中小企业贷款成本增加；央行说将观察数据。写利率、家庭和银行三条线。"),
    ("Europa floods", "3月{d}日，欧罗巴西部洪水进入第{2}周，十字城部分街区仍停电；保险理赔排队，农民要求补贴。写灾情、理赔和农业。"),
    ("Water summit", "3月{d}日，新月联盟供水峰会在月港闭幕，成员同意共享干旱预警，但资金分摊仍待谈。写峰会、城市限水和农业用水。"),
    ("Nanya heat", "3月{d}日，南亚高温持续，摩诃城最高{34}度；医院说中暑患者增加，学校调整上课时间。写高温、健康和供水。"),
    ("Lanjing film", "3月{d}日，澜京电影节公布入围名单，{12}部本地影片入选；影院说票房恢复。写电影、旅游业和青年创作。"),
    ("Cricket", "3月{d}日，南亚板球联赛进入季后赛，摩诃城队主场获胜；球迷交通和安保成为焦点。写比赛、球迷和城市服务。"),
    ("Spring festival", "3月{d}日，东华春分庆祝活动在澜京开幕，公园开放夜场；铁路增加{8}趟临时列车。写节庆、交通和消费。"),
    ("Port backlog", "3月{d}日，珊瑚港集装箱积压降到{2}天，岸桥维修完成；船公司恢复准班。写港口、卡车司机和出口商。"),
    ("Chip supply", "3月{d}日，东华与英格利亚芯片工作组首次开会，讨论供应链透明和人才交流；企业欢迎但要求时间表。写芯片、投资和就业。"),
    ("Food aid", "3月{d}日，UNO 人道事务办公室说三月粮援资金到位{60}%，缺口仍大；火山灰和洪水地区需求上升。写援助、物流和灾区。"),
    ("Fisheries", "3月{d}日，南亚渔业配额谈判恢复，小渔民要求更多近海配额；罐头厂说原料不足。写渔业、市场和社区。"),
    ("Rail extra", "3月{d}日，东华铁路部门增开{4}对临时列车，缓解春分出行；公路客运也说客流上升。写铁路、公路和安全。"),
    ("Power grid", "3月{d}日，南亚电网负荷创新高，局部停电{20}分钟；电力公司说备用机组已启动。写电网、医院和居民。"),
    ("Vaccines", "3月{d}日，澜京市医院启动春季疫苗计划，首批覆盖{5}万名老人；社区诊所延长服务时间。写疫苗、社区和供应链。"),
    ("Language school", "3月{d}日，东华语言学校推出面向新移民的免费课程，首批{200}个名额；教师说需求超出预期。写教育、融入和就业。"),
    ("Tourism", "3月{d}日，珊瑚港旅游季提前升温，酒店入住率达到{65}%；地方政府提醒保护珊瑚。写旅游、生态和就业。"),
    ("Dust", "3月{d}日，澜京出现沙尘天气，能见度降到{2}公里；机场延误，学校减少户外活动。写天气、交通和健康。"),
]

STATIONS = [
    ("FB-101", "Voice of Eastland", "5985 kHz"),
    ("FB-301", "Voice of Rosia", "5900 kHz"),
    ("FB-401", "JBA World", "6055 kHz"),
    ("FB-711", "Mingguang Radio", "5905 kHz"),
]
TIMES = ["0000", "0300", "0600", "0900", "1200", "1500", "1800", "2100"]


def main() -> None:
    briefs = []
    for i in range(250):
        day = 1 + i // 8
        slot = i % 8
        if day > 31:
            day = 31
            slot = 8 + (i - 248)
        date = f"2026-03-{day:02d}"
        station, name, freq = STATIONS[i % 4]
        title, tpl = TOPICS[i % 25]
        n = (i * 7) % 20
        tpl = re.sub(r"\{(\d+)\}", r"\1", tpl)
        syn = tpl.replace("{d}", str(day)).replace("{n}", str(n))
        if len(syn) < 100:
            syn += "要求事实清楚、语气冷静，包含现场、官方回应、一句背景，并给出一个可核实的时间点；不要使用真实国家、城市、人物或品牌。"
        if len(syn) > 200:
            syn = syn[:197] + "。"
        briefs.append({
            "id": f"news01-{i+1:03d}",
            "date": date,
            "start_utc": TIMES[slot] if slot < 8 else ("2200" if slot == 8 else "2300"),
            "station": station,
            "station_name": name,
            "frequency": freq,
            "title": f"{title} update {i//25+1}",
            "synopsis": syn,
        })
    OUT.write_text(json.dumps(briefs, ensure_ascii=False, indent=2), encoding="utf-8")
    lens = [len(x["synopsis"]) for x in briefs]
    print(f"briefs={len(briefs)} min={min(lens)} max={max(lens)} avg={sum(lens)//len(lens)}")


if __name__ == "__main__":
    main()
