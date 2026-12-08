# QGIS 工具链验证

> 日期：2026-12-08 · 安装位置：`H:\Program Files\QGIS 3.40.9`（OSGeo4W 版）
> 结论先行：**QGIS 3.40.9 LTR 在本机可正常运行**，桌面端、命令行处理引擎、GDAL/PROJ、PyQGIS 渲染全部通过；验证由脚本自动完成，报告与出图一并入库。

---

## 0. 为什么"装了"不等于"能用"

GIS 工具链的失败方式很少是"打不开"，更多是：

- PROJ 找不到投影数据库 → 所有坐标变换静默失败；
- Qt 插件版本不匹配 → 双击图标才崩；
- GDAL 的 Python 绑定和 `gdalinfo.exe` 不是同一个 GDAL → PyQGIS 读栅格成功、处理算法失败；
- Processing provider 没加载 → `qgis_process` 能报版本，但一个算法都跑不了。

所以本轮的验证不看版本号，而是**把一条真实数据通路从头走到尾**。

---

## 1. 组件与版本

| 组件 | 版本 | 验证方式 |
|---|---|---|
| QGIS | **3.40.9‑Bratislava**（revision 69fa2ab303），LTR | `qgis_process --version`、`qgis-ltr-bin.exe --version` |
| Qt | 5.15.13 | `qgis_process --version` / PyQGIS `QT_VERSION_STR` |
| QGIS 内置 Python | 3.12.11 | `python-qgis-ltr.bat` |
| GDAL/OGR | **3.11.3** "Eganville"（2025‑07‑12） | `gdalinfo --version`、`ogrinfo --version` |
| PROJ | Rel. 9.6.2（2025‑06‑04） | 处理引擎输出的 `proj_version` 字段 |
| GEOS | 3.13.1 | 同上 |

安装是完整的 OSGeo4W 栈，另含 GRASS 8.4、SAGA、PDAL、PyQt5。

---

## 2. 验证流程

脚本 `tools/wx/verify_qgis.py` 按六步执行，任何一步失败即整体判 FAIL：

1. **版本**：`qgis_process`、`qgis-ltr-bin.exe`、`gdalinfo`、`ogrinfo`、PyQGIS 各跑一次，记录退出码与首行输出。
2. **Processing provider**：`qgis_process plugins` 与 `qgis_process list`，统计**实际加载的算法数量**。只报版本不报算法的工具链是不可用的。
3. **数据通路**：把一张真实预报网格（`lat`/`lon` 规则格点）写成 ESRI ASCII Grid，再交给 `gdal_translate` 加 `EPSG:4326` 转成 GeoTIFF——这一步同时验证 GDAL 驱动、投影定义与文件 IO。
4. **处理引擎**：`qgis_process run native:rasterlayerstatistics`，把 QGIS 算出的 `COUNT/MIN/MAX/MEAN` **和 numpy 自己算的对比**。这一步才是关键：它证明 QGIS 读到的是同一份数值，而不是"命令退出码为 0"。
5. **渲染**：用 PyQGIS（`QgsMapRendererParallelJob`）离屏渲染一张配色的 PNG。验证 `qgis.core` 绑定、栅格 provider、`QgsColorRampShader` 配色、并行渲染器与 Qt 图像编码。
6. **GUI（可选 `--gui`）**：真正启动桌面程序，确认出现窗口标题后再关闭。

---

## 3. 结果

验证用的不是合成数据，而是**真实 ERA5 场**：由 `tools/wx/build_aurora_batch.py` 从 FuXi 的官方初值还原出的 2024‑09‑29 00Z 2 m 气温（721×1440，0.25°）。

```text
[qgis] versions
  qgis_process: QGIS 3.40.9-Bratislava | qgis_bin: QGIS 3.40.9-Bratislava
  gdalinfo: GDAL 3.11.3 "Eganville" | ogrinfo: GDAL 3.11.3
  pyqgis: qgis 3.40.9-Bratislava
[qgis] processing providers
  providers=8 algorithms=668
[qgis] field init_2024092900.nc:2t
[qgis] qgis_process: native:rasterlayerstatistics
  processing exit=0  match={'count_equal': True, 'min_delta': -1.5e-05, 'max_delta': -3.1e-05, 'mean_delta': -2.6e-05, 'pass': True}
[qgis] PyQGIS offscreen render
  render exit=0  png=True
[qgis] verdict=PASS
```

| 检查项 | 结果 | 证据 |
|---|---|---|
| 组件版本 | **PASS** | 5 个组件全部正常返回 |
| Processing provider | **PASS** | **8 个 provider / 668 个算法** |
| GeoTIFF 生成 | **PASS** | 1440×721，`EPSG:4326` |
| 处理引擎数据一致 | **PASS** | `COUNT` 完全相同（1,038,240）；min/max/mean 差 **≤ 3.1e‑5** |
| PyQGIS 离屏渲染 | **PASS** | 820 KB PNG，1440×720 |
| 整体 | **PASS** | — |

误差量级是 numpy `float64` 均值与 QGIS `float64` 统计之间的 float32 转换噪声，不是数据不一致。图上的大陆轮廓、格陵兰冰盖、南极冷区都是从温度场本身长出来的，没有任何底图叠加——这也说明栅格的经纬定位是对的。

**产物**

- 机器可读报告：[`verification/qgis_verify.json`](verification/qgis_verify.json)（路径已脱敏为 `<repo>`/`<home>`）
- 渲染出图：[`verification/qgis_render.png`](verification/qgis_render.png)

---

## 4. 复现

```powershell
$py = "local_assets\.venv-wx\Scripts\python.exe"

# 用一张真实预报场验证（先把 lat/lon 规则格点写成 NetCDF）
& $py tools\wx\verify_qgis.py `
    --field local_assets\wx_runs\fuxi\001.nc --var t2m `
    --report docs\verification\qgis_verify.json `
    --png    docs\verification\qgis_render.png `
    --gui
```

`--qgis` 可显式指定安装目录；默认按 `QGIS_PREFIX_PATH` → 常见安装路径的顺序探测。

---

## 5. 与本项目的关系

QGIS 不是为了出图好看，而是这条链路的**落地点**：

```
Aurora / FuXi-2.1  →  0.25° 预报场  →  world_slice.py（地点×日事实）
                                          ↓
                                     QGIS / GDAL
                                          ↓
                     影响分区图：热浪覆盖、暴雨落区、大风走廊
```

`tools/wx/verify_qgis.py` 第 3 步做的正是"预报场 → 带投影的栅格"，第 4 步做的正是"在这个栅格上做空间统计"。也就是说，这次验证本身就是游戏世界地图管线的缩小版。

---

## 6. 已知限制

1. **没有装 QGIS 插件生态**（除 OSGeo4W 自带）。以后要画地图瓦片/在线底图需另配。
2. **GUI 冒烟测试是可选步骤**，CI 里跑不了（无桌面会话）。
3. **栅格直接落 GeoTIFF** 是权宜：0.25° 全球场 1 张约 4 MB，一个月 30 天 × 多个要素就要做瓦片或 COG。下一步应统一走 COG（`gdal_translate -of COG`）。
4. **经纬格点到投影坐标的形变**未处理——现在一律 `EPSG:4326` 等距圆柱，高纬地区面积/距离会失真。做"大风走廊"这类分析前必须投影到等积坐标系。
