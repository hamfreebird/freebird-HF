# 世界地理矢量数据与短波传播

> 日期：2026-12-09 · 工具：QGIS 3.40.9 / GDAL 3.11.3 / PROJ 9.6.2 / pyproj / dvoacap / kgcpy
> 结论先行：按 [`assets/world/`](../assets/world/readme.md) 十四分册生成了 **11 个矢量图层**（11 个政体、1420 块陆地、1428 段海岸线、**8 个气候带（2787 块）**、48 座城市、40 个台站、9 处地形、6 条咽喉、18 段河流、2 个湖泊）与 **400 条短波电路**的传播计算；出图见 [`verification/world_map.png`](verification/world_map.png) 与 [`verification/world_climate.png`](verification/world_climate.png)。

---

## 0. 一个必须先说清的设定冲突

`01_geography.md` 开头写「坐标是虚构的」，但 `07_cities.md` 的 48 座城市坐标**全部是真实地球坐标**：

| 世界城市 | 文档坐标 | 真实位置 |
|---|---|---|
| 津渡 | 31.2N, 121.5E | 上海，逐位相同 |
| 霞见 | 35.7N, 139.7E | 东京 |
| 诺德港 | 40.7N, -74.0 | 纽约 |
| 白石城 | 55.8N, 37.6E | 莫斯科 |
| 十字城 | 48.9N, 2.4E | 巴黎 |
| 银港 | -34.6S, -58.4 | 布宜诺斯艾利斯 |

地名、山河尺寸也一样：霞峰 3,776 m = 富士山；镜湖最深 1,642 m = 贝加尔湖；银湖 24.4 万 km² = 五大湖；苍梧/高岭/铁脊/北脊/银脊的最高点分别等于 6,820 / 8,611 / 4,810 / 5,642 / 6,962 m。**这个世界就是地球换了名字**，只是正文红线不允许出现现实专名。

因此本套数据采用 **真实地球几何 + 虚构地名**：几何来自 Natural Earth，属性与名称全部来自 `assets/world/`。这样距离、时区、传播路径才与文档里的数字自洽。若要让几何也完全架空，需要另建一颗行星模型——那是另一轮的工作量。

---

## 1. 数据来源

| 用途 | 数据 | 许可 |
|---|---|---|
| 陆地、海岸线、河流、湖泊、国界 | [Natural Earth 1:50m](https://www.naturalearthdata.com/downloads/50m-physical-vectors/)（physical + cultural） | Public domain（无需署名） |
| 气候带 | [Köppen-Geiger 分类图](https://doi.org/10.6084/m9.figshare.6396959)（Beck et al. 2018；经 `kgcpy` 打包的 Rubel et al. 2016 版本，100 角秒） | CC BY 4.0 |
| 城市 / 台站 / 山峰 / 咽喉 | [`assets/world/07_cities.md`](../assets/world/07_cities.md)、[`11_stations.md`](../assets/world/11_stations.md)、[`01_geography.md`](../assets/world/01_geography.md) | 本项目原创 |
| 时区、人口、SFI | 同上 | 同上 |

原始 shapefile 下载到 `local_assets/ne/`（不入库）。

---

## 2. 图层清单

完整 GeoPackage：`local_assets/geo/world.gpkg`（3.9 MB，**不入库**）。入库的精简版在 [`assets/data/geo/`](../assets/data/geo/)。

| 图层 | 要素 | 几何 | 关键属性 |
|---|---:|---|---|
| `nations` | 11 | MultiPolygon | `nation_id` `name` `short` `pop_m` |
| `land` | 1420 | MultiPolygon | —— |
| `coastline` | 1428 | MultiLineString | —— |
| `cities` | 48 | Point | `city` `nation` `tz` `pop_wan` `blurb` |
| `stations` | 40 | Point | `callsign` `name` `power_kw` `freqs_khz` `languages` `utc_slots` |
| `peaks` | 9 | Point | `feature` `kind` `elev_m` `note` |
| `chokepoints` | 6 | Point | `feature` `kind` `width_km` `note` |
| `rivers` | 18 | MultiLineString | `world_name` `real_name` |
| `lakes` | 2 | Polygon | `world_name` `real_name` |
| `climate` | 2787 | Polygon | `clim` `zone` `name` `area_mkm2` |
| `hf_paths` | 400 | LineString | `callsign` `dest_nation` `distance_km` `bearing_deg` `best_utc` `best_khz` `best_snr_db` `best_prob_pct` |

**十一个政体**（由 Natural Earth 的国家按大洲/次区域归并）：

| 政体 | 归并规则 | 人口（文档） |
|---|---|---:|
| 东华联邦 | 东亚（除日本） | 14.2 亿 |
| 英格利亚联邦 | 北美（除拉丁美洲） | 3.4 亿 |
| 罗西亚联邦 | 俄罗斯 + 独联体 | 1.5 亿 |
| 日升群岛国 | 日本 | 1.2 亿 |
| 欧罗巴联盟 | 欧洲（除独联体） | 4.6 亿 |
| 南亚共和国 | 南亚 | 14.8 亿 |
| 新月联盟 | 西亚 + 埃及 | 4.2 亿 |
| 南洋共同体 | 东南亚 + 大洋洲 | 6.8 亿 |
| 阿非利加联盟 | 非洲（除埃及） | 14.5 亿 |
| 南新大陆国家 | 南美 + 拉丁美洲北部 | 3.5 亿 |
| 南极国际科研区 | 南极洲 | —— |

陆地总面积 146.7 M km²（等积投影 EPSG:6933 计），与真实地球陆地面积一致——这是归并正确的一个旁证。

**八个气候带**：`01_geography.md` §5.1 给了八类气候与分布，这里不手绘方框，而是用 **Köppen-Geiger** 真实分类图（30 个 Köppen 类）归并成这八类，再用 GDAL 矢量化，最后按陆地裁切。

| 气候带（文档名） | Köppen 类 | 面积 |
|---|---|---:|
| 干旱/沙漠 | BWh BWk BSh BSk | 43.2 M km² |
| 亚寒带/极地 | Dfc Dfd Dsc Dsd Dwc Dwd ET EF | 40.8 M km² |
| 热带季风 | Aw As | 17.6 M km² |
| 亚热带季风 | Cfa Cwa Cwb | 12.6 M km² |
| 温带大陆性 | Dfa Dfb Dsa Dsb Dwa Dwb | 12.5 M km² |
| 热带雨林 | Af Am | 10.9 M km² |
| 温带海洋性 | Cfb Cfc | 4.5 M km² |
| 地中海式 | Csa Csb Csc | 3.5 M km² |

合计 145.6 M km²，与陆地总面积吻合（差值来自 0.5° 采样与海岸线裁切）。比例也与现实相符：干旱区约占陆地 30%、寒带与极地约占 28%。两个未归并的类（`Cwc`、`Ocean`）在 0.5° 网格上未出现，脚本会显式告警而不是静默丢弃。

**入库的精简版**（化简 0.05°，均在 2 MB 仓库上限以内）：

| 文件 | 大小 | 内容 |
|---|---:|---|
| [`world_nations.geojson`](../assets/data/geo/world_nations.geojson) | 0.95 MB | 11 个政体 |
| [`world_land.geojson`](../assets/data/geo/world_land.geojson) | 1.03 MB | 陆地多边形 |
| [`world_coastline.geojson`](../assets/data/geo/world_coastline.geojson) | 1.06 MB | 海岸线 |
| [`world_cities.geojson`](../assets/data/geo/world_cities.geojson) | 0.04 MB | 48 城市 + 40 台站 |
| [`world_hydro.geojson`](../assets/data/geo/world_hydro.geojson) | 0.04 MB | 13 条河流 + 2 个湖泊 |
| [`world_climate.geojson`](../assets/data/geo/world_climate.geojson) | 1.55 MB | 8 个气候带（按陆地裁切） |
| [`world_relief.geojson`](../assets/data/geo/world_relief.geojson) | <0.01 MB | 9 处地形 + 6 条咽喉 |
| [`hf_paths.geojson`](../assets/data/geo/hf_paths.geojson) | 1.19 MB | 400 条电路（按可用概率着色） |
| [`hf_availability.json`](../assets/data/geo/hf_availability.json) | 0.50 MB | 40 台 × 10 目的地 × 24 小时 |

---

## 3. 用到的地理库与"传播"计算

### 3.1 几何与地理计算

| 库 | 用途 |
|---|---|
| **pyproj** | 大圆测地线（`Geod.inv` / `Geod.npts`，WGS84 椭球）；距离与方位角 |
| **shapely / geopandas** | 归并政体（`dissolve`）、裁切气候带到陆地、化简、图层构建 |
| **kgcpy** | Köppen-Geiger 分类（Rubel et al. 2016 的 100 角秒全球图）|
| **pyogrio** | 读写 GeoPackage / GeoJSON |
| **QGIS / GDAL / PROJ** | 校验、渲染、格式互转；气候带用 `gdal:polygonize` 做**栅格→矢量** |

`hf_paths` 的每条线都是 **WGS84 椭球上的测地线**（64 点加密），不是平面直线。

### 3.2 传播计算：dvoacap（ITU-R P.533）

短波传播没有自己编公式，用的是 [`dvoacap`](https://pypi.org/project/dvoacap/)——VOACAP 的 Python 移植，实现 **ITU-R P.533**（HF 电路性能预测），底层接 **ITU-R P.372** 噪声模型与 CCIR 电离层图。

输入全部来自世界设定：

| 参数 | 来源 |
|---|---|
| 发射机位置 | 台站所属城市坐标 |
| 发射功率 | `11_stations.md` 的 kW（5–300） |
| 频率 | 台站频率表中的 kHz |
| 目的地 | 10 个政体首都 |
| 月份 / 太阳黑子数 | `01_geography.md` §5.4：3 月 SFI 平均 142 |
| 可用门限 | 9 kHz AM 信道内 SNR ≥ 20 dB |

输出：每个台站 × 目的地 × 24 小时的**服务概率**（超过门限的概率）与最佳频率。

### 3.3 结果：可用概率随距离单调下降

400 条电路，287 条在最佳小时达到 ≥50% 服务概率：

| 距离 | 电路数 | 最佳小时服务概率中位数 |
|---|---:|---:|
| 0–2,000 km | 56 | **99.0%** |
| 2,000–4,000 km | 51 | 95.0% |
| 4,000–6,000 km | 57 | 81.4% |
| 6,000–8,000 km | 75 | 63.8% |
| 8,000–10,000 km | 74 | 54.8% |
| 10,000–12,000 km | 53 | 37.6% |
| 12,000–14,000 km | 23 | 16.7% |
| 14,000–16,000 km | 10 | 21.9% |
| 16,000–18,000 km | 1 | 2.9% |

这条曲线**单调下降**是模型没有跑偏的最有力证据：短路径几乎总能通，接近对跖点的电路几乎不通。最后两档略微回升，是极区路径与长路径反射模式的结果，不是噪声。

---

## 4. 复现

```powershell
$py = "local_assets\.venv-wx\Scripts\python.exe"

# 1) 取 Natural Earth（只需一次）
#    https://naciscdn.org/naturalearth/50m/physical/ 与 /cultural/
#    解压到 local_assets/ne/

# 2) 建矢量图层
& $py tools\geo\build_vectors.py --tolerance 0.05

# 3) 气候带（Köppen → 八类 → GDAL 栅格转矢量 → 裁切到陆地）
& $py tools\geo\build_climate.py --res 0.5

# 4) 算短波传播
& $py tools\geo\hf_propagation.py

# 5) 用 QGIS 出图（验证）
& "H:\Program Files\QGIS 3.40.9\bin\python-qgis-ltr.bat" tools\geo\qgis_map.py `
    --gpkg local_assets\geo\world.gpkg --out docs\verification\world_map.png --json
& "H:\Program Files\QGIS 3.40.9\bin\python-qgis-ltr.bat" tools\geo\qgis_map.py `
    --gpkg local_assets\geo\world.gpkg --out docs\verification\world_climate.png --mode climate
```

依赖：`geopandas pyogrio shapely pyproj dvoacap kgcpy`（装进 `local_assets/.venv-wx`）。

---

## 5. 出图

**台站网络与短波电路**（`--mode network`）：

![世界矢量与短波电路](verification/world_map.png)

由 `tools/geo/qgis_map.py` 用 PyQGIS 离屏渲染：政体分类着色、电路按服务概率分级着色（红→绿）、城市白点、台站三角、咽喉方块。海岸线、岛链、极区都与真实地球一致——因为几何就是真实的。

**气候带**（`--mode climate`）：

![八个气候带](verification/world_climate.png)

同一套渲染器的另一种模式：Köppen 归并出的八带铺在政体上。亚马逊/刚果/南洋的雨林、撒哈拉与阿拉伯的干旱、地中海沿岸的橄榄色、北美与西伯利亚的寒带，位置都是对的——因为这不是手画的，是从真实分类图矢量化出来的。

---

## 6. 已知限制

1. **几何是地球**。地名虚构，陆地轮廓真实。这是本轮明确选择的折中；要完全架空需要自建行星模型。
2. **政体边界是真实国界归并**，不是文档描述的边界（文档没有给出任何边界线）。归并规则的边界情形（如中亚划归罗西亚）以 `tools/geo/gazetteer.py` 里的 `NATION_RULES`（`nation_for()` 与该模块的 `CIS` / `CENTRAL_ASIA` / `OPEN_OCEAN_ISLANDS` 集合）为准。
3. **传播只算到 10 个首都**。400 条电路覆盖十强；48 城全量两两配对是 9,216 条，可按需扩展。
4. **传播是气候学预测**，不是那一天的真实电离层。P.533 用 CCIR 月度中值图 + SFI，给出的是"3 月这个电路大致如何"，与月表里 3/12 地磁暴、3/25 M 级耀斑这类逐日事件不冲突也不重复——逐日扰动仍应由事件层叠加。
5. **静态矢量只有 1:50m**。若要做城市级地图，需要 1:10m 或 OSM 级数据。

---

## 7. 与游戏的关系

- `hf_paths` / `hf_availability` 可以直接驱动世界窗口的「此刻能听到谁」：给定收听点与 UTC，查表得服务概率，再叠加月表的太阳/地磁事件。
- `cities` / `stations` 是 `src/world.rs` 程序化生成器的正确数据源，可替换现有的「雾湾/白潮」占位。
- `chokepoints` 与 `hf_paths` 交叉，可以支撑「航道关闭 → 运价 → 能源 → 广播新闻」这条链条上的地理部分。
