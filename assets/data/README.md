# 世界生成数据

M6.5 起世界不再依赖固定台站表。`World::new()` 在启动时程序化生成：

- 15 个波段 × **240 个事件/波段/24h** = 3600 个台/通联事件；
- 每个事件有虚构台名/呼号、架空地区、频率、模式、UTC 开始/结束、功率、节目类型；
- 电台日程以 24h 为周期；QSO 出现时间随机；
- 台站/地区/呼号/语言/节目全部虚构，不使用现实地名、人名、机构或真实呼号前缀。

## 生成规则

- 地区：`雾湾/白潮`、`北岸/赤岭`、`青岬/远星`、`霜原/镜湖`、`南礁/风港`。
- 广播台名：地区 + `之声/广播/信标/电台/短波`。
- 通联：`FB-### · <虚构操作者代号>`；操作者代号为 Aster/Morrow/Kestrel/Lumen/Vela/Orin。
- 频率：落在各波段频率范围内；模式为 AM/USB/LSB/CW。
- 每个事件持续 10–180 分钟；跨午夜时按 UTC 循环。
- 节目音频：本地内容库或合成回退；不含现实新闻/音乐版权内容。

## 校准保留

- 噪声底：`antenna-survey-20261130` 的 12 个频点插值；7.2 MHz 归一化为 1.0。
- 衰落：按 40m 实测的 4–14 dB 峰谷差建模，每台独立慢衰落。
- 干扰：受扰台 SNR −14 dB，并叠加 850 Hz 差拍与约 100 Hz 蜂鸣。
- SNR：以 7300 kHz / 50 kW / 950 km / 夜间实测约 36 dB 为锚点（物理锚点，不对应现实台站）。

## 旧数据

旧 `world_stations.tsv` 已移除；它包含现实国家/城市/台名，不符合 M6.5 的架空世界规则。

---

## P3 台站/日程表（FB-101 单台月）

供游戏主流程、世界页、QSL 卡面、主题开发直接消费。**这是数据表，不是剧本**；剧本仍在 `assets/scripts/p3/`。

| 文件 | 用途 |
|---|---|
| [`p3_stations.ron`](p3_stations.ron) | Rust/RON：台站静态信息 + 四个语言服务 |
| [`p3_schedule.ron`](p3_schedule.ron) | Rust/RON：124 个 UTC 时段 |
| [`p3_stations.json`](p3_stations.json) | Web/工具：同上 |
| [`p3_schedule.json`](p3_schedule.json) | Web/工具：同上 |
| [`p3_stations.tsv`](p3_stations.tsv) | 表格：一行一个语言服务 |
| [`p3_schedule.tsv`](p3_schedule.tsv) | 表格：一行一个时段 |

生成器：[`tools/scripts/build_p3_tables.py`](../../tools/scripts/build_p3_tables.py)。新增剧本后重跑，`status` 会自动从 `planned` 变为 `written`。

### 台站字段（`p3_stations`）

| 字段 | 说明 |
|---|---|
| `id` / `callsign` | `FB-101` |
| `name` / `name_en` | 东华之声 / Voice of Eastland |
| `country` / `country_code` | 东华联邦 / `EH` |
| `city` | 澜京 |
| `tx_sites` | 澜京、明港、榕川（lat/lon） |
| `power_kw` / `antenna_gain_db` | 300 kW / 12 dB |
| `modulation` / `bandwidth_hz` | `Am` / 9000 Hz |
| `languages` | `zh`、`en`、`ja`、`ru` |
| `interval_signal` | 三声钟 + 澜江号子 8 秒 |
| `qsl` | 澜京邮政 101 信箱 |
| `services[]` | 每个语言服务的频率、UTC、时长、目标区、节目名、主持人、`script_id_template` |

### 日程字段（`p3_schedule`）

| 字段 | 说明 |
|---|---|
| `date` / `weekday` | 2026-03-01–31；英文星期 |
| `station` | `FB-101` |
| `language` / `service` | `zh` / `en` / `ja` / `ru` |
| `start_utc` | `1200` / `1300` / `1400` / `1500` |
| `start_min` / `end_min` | UTC 分钟数（720/725 等），便于 Rust `Schedule` 直接比较 |
| `duration_min` | 5 |
| `frequency_khz` / `band` | 7215/49m、9580/31m、11640/25m、15180/19m |
| `program` | 节目名（各语言） |
| `script_id` | 与稿件元数据 `id` 完全一致 |
| `script_path` | 仓库相对路径；可直接检查文件是否存在 |
| `status` | `written` / `planned`；**计划中的时段不要当成已播出** |
| `arcs` | 本月弧线 ID，用于世界页/专题筛选 |

### 接入建议

1. 启动时先读 `p3_stations.ron`，把四个服务注册为台站/节目块。
2. 读 `p3_schedule.ron`，按 `start_min`/`end_min` 判断当前是否在播。
3. 只有 `status == "written"` 且文件存在时才加载文本/TTS；否则回退到台标/音乐/合成内容。
4. QSL 卡面用 `station`、`frequency_khz`、`start_utc`、`program`、`language`。
5. 世界页按 `language`、`date`、`arcs` 筛选；不要一次渲染 124 行。


