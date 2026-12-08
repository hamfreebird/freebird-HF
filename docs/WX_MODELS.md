# 真实气候基础模型接入 · Aurora + FuXi‑2.1

> 日期：2026-12-08 · 机器：Windows 11 Insider / i5‑12490F / 32 GB / **Intel Arc A750（无 CUDA）**
> 结论先行：两个模型的权重都**下载并校验通过**、不入库；**Aurora 已在本机跑通**（调试权重与 1.3 B 正式权重，真实 ERA5 初值，物理检验通过）；**FuXi‑2.1 在本机跑不动**——加载与前向都通了，但全球 721×1440 网格在 CPU 上单步超 3 小时未完成，已停止并留档（§6.6）。QGIS 工具链验证见 [`QGIS.md`](QGIS.md)。

---

## 0. 为什么接这两个模型

游戏的根本是「用一个月的切片展示一个世界」。前一轮用本地模型批量写广播稿（见 [`P5_LOCAL_BATCH.md`](P5_LOCAL_BATCH.md)）暴露了一个更深的问题：**架空世界的新闻没有事实地基**。抽查里出现的名称漂移、利率数字前后不一致、`ロシア`、`России` 这类真实词残留，都不是提示词能修好的——它们不是措辞问题，是这个世界没有「事实」可言。

在短至一个月的尺度上，天气对人类活动是一种**高频、直接、常带骤变性**的冲击，并且它天然会落到游戏已经在做的那些系统上：

| 冲击面 | 一个月尺度上的表现 | 游戏里落点 |
|---|---|---|
| 公共健康 | 热浪/寒潮/高湿闷热窗口 | 新闻条目、收听者来信 |
| 交通与出行 | 大风、暴雨、能见度、结冰 | 轮渡/公路/航班中断事件 |
| 能源系统 | 采暖度日、制冷负荷、寡照 | 电价、限电、电网告警 |
| 农业与食品供应链 | 霜冻、暴雨、干旱、积温 | 产量预期、食品价格 |
| 劳动生产率与建筑业 | 高温停工、雨季工期 | 工期延误、事故通报 |

所以这一轮的目标不是「让模型能跑」，而是**给世界一个可核对的事实源**：真实初值 → 真实预报 → 落到具体地点的逐日天气事实 → 广播稿与社会响应。

两个模型分工：

- **Aurora（Microsoft，地球系统基础模型）** —— 通用大气基础模型，0.25° 全球场，6 h 步长，预训练权重可做多任务；本轮用作**气候/大气的全球底座**。
- **FuXi‑2.1（复旦 × SAIS）** —— 确定性全球中期天气预报，0.25°，6 h 步长，85 通道，最长 10 天；本轮用作**短期预报**。

一个月切片 ≈ 30 天。FuXi‑2.1 的 10 天滚动预报负责「这个月会发生什么」，Aurora 的全球场负责「这个月的气候背景与遥相关」。

---

## 1. 硬件与软件基线

| 项 | 值 | 影响 |
|---|---|---|
| CPU | Intel Core i5‑12490F，6 核 12 线程 | 推理主体 |
| RAM | 31.8 GB | FuXi fp16 单步峰值见 §6 |
| GPU | **Intel Arc A750，8 GB；无 CUDA** | 两个模型的官方路径都要求 CUDA，所以走 CPU |
| Python | 3.12.4（独立 venv：`local_assets/.venv-wx`） | 不污染系统 Python |
| torch | 2.15.0+cpu | 见 §6 |
| 磁盘 | D: 160 GB / H: 291 GB 可用 | 权重放 `local_assets/models/`，HF 缓存放 `H:` |

> **Arc A750 不被 PyTorch 支持**这件事在 [`TOOLS.md`](TOOLS.md) §6.4 已经记录过一次（TTS 因此只能跑 CPU）。这次同样如此：`torch.cuda.is_available()` 为 `False`，Aurora 的 `forward` 会自动落到 `device_type="cpu"` 的 autocast 分支，FuXi 的官方 `inference.py` 则硬编码了 CUDA，必须另写 runner（§5）。

---

## 2. 模型概况

| 项 | microsoft/aurora | tpys/fuxi-2.1 |
|---|---|---|
| 类型 | 地球系统基础模型（预报/污染/海浪等多任务） | 确定性全球中期天气预报 |
| 分辨率 | 0.25°（721×1440），13 层 | 0.25°（721×1440），85 通道（65 层 + 20 地面） |
| 时间步 | 6 h（另有 12 h 版本） | 6 h，自回归 |
| 规模 | 1.3 B 参数（默认配置） | ~3.8 GB `torch.export` 归档 |
| 权重格式 | `.ckpt`（PyTorch state_dict） | `.pt2`（`torch.export`） |
| 仓库体积 | **25.8 GB**（14 个体积件） | 4.66 GB |
| 许可 | **MIT** | **CC‑BY‑4.0** |
| 官方推理代码 | `pip install microsoft-aurora` | 仓库内 `inference.py`（CUDA） |

两个许可都允许商用与二次分发，条件是保留署名。**权重本身不入库**，仓库里只有获取脚本、runner 和文档；这与 `assets/musics/`、`local_assets/` 的既有隔离口径一致。

---

## 3. 权重获取：为什么不能直接用 `hf download`

这是本轮花时间最多的一段，记录在这里避免下次重踩。

### 3.1 三个坑

1. **环境变量里的坏 CA**。本机 `SSL_CERT_FILE` / `REQUESTS_CA_BUNDLE` 指向 VoiceStudio 运行时的旧 `cacert.pem`，导致所有 Python HTTPS 请求报 `CERTIFICATE_VERIFY_FAILED`。而这里 TLS 是**被私有根证书重签的**，只有 Windows 证书存储认它——`curl.exe` 和 `Invoke-WebRequest` 正常，certifi 不行。
   解法：`truststore.inject_into_ssl()`，让 Python 用 Windows 存储。

2. **Xet 存储 + 直连极慢**。两个仓库的大文件都是 Hugging Face *Xet* 存储，`hf download` 走 `cas-server.xethub.hf.co`，在本机**直接卡死在 0 字节**。关掉 Xet 后会 302 到 `cas-bridge.xethub.hf.co`。

3. **镜像会 429**。`hf-mirror.com` 在并发过高时返回 `429 Too Many Requests`——这也是第一次下载"莫名其妙停住"的真因。

### 3.2 实测速率（2026‑12‑08 晚，同一时段）

| 路径 | 实测 |
|---|---|
| `hf download`（Xet 客户端） | **0 B/s**，卡死 |
| `huggingface.co` 单流 | 21–52 KB/s |
| `hf-mirror.com` 单流 | 563 KB/s |
| `hf-mirror.com` × 6 连接 | **826 KB/s** |
| `hf-mirror.com` × 24 连接 | 触发 429，反而降至 0 |

结论：**镜像 + 6~8 连接**是这条线路上的最优点；连接数再多只会换来限流。

### 3.3 `tools/wx/fetch_models.py`

按上面的结论写的下载器，特点：

- 走 Hub API 拿文件树与 **LFS sha256**，逐文件校验；
- 用 **8 MB 分片 + 多段 range 并发**，每片独立重试，断点续传（`*.chunkNNNN` 留在盘上）；
- 每段有**硬性墙钟上限**：镜像会把某一段喂到 3 KB/s，`--speed-time` 抓不住，只有 `--max-time` 能破；
- 遇到 429/5xx 指数退避；
- **token 只发给 `huggingface.co`**，绝不发给第三方镜像（两个仓库都是公开的，凭据在那儿没用，只会泄露给不受控的运营方）。

```powershell
# 列出（不下载）
python tools/wx/fetch_models.py list microsoft/aurora --include "aurora-0.25-*"

# 取 Aurora 调试用小模型 + 官方测试输入输出
python tools/wx/fetch_models.py get microsoft/aurora `
  --include "aurora-0.25-small-pretrained.ckpt" `
  --include "aurora-0.25-small-pretrained-test-input.pickle" `
  --include "aurora-0.25-small-pretrained-test-output.pickle" `
  --dest local_assets/models/aurora --workers 8

# 取 FuXi-2.1 全部
python tools/wx/fetch_models.py get tpys/fuxi-2.1 --dest local_assets/models/fuxi-2.1 --workers 8
```

### 3.4 无人值守：`tools/wx/fetch_all.ps1`

这条线路会长时间掉到几 KB/s，不能用单次调用去赌。`fetch_all.ps1` 把"We 需要的全部体积件 + 精确字节数"写死，循环重调 `fetch_models.py` 直到每个文件大小与 Hub 公布值**逐字节相等**；`fetch_models.py` 从磁盘上的分片续跑，所以每轮都不会白费。

```powershell
# 脱shell运行（会话关了也在下），日志写到 local_assets/wx_download.log
pwsh -NoProfile -File tools/wx/fetch_all.ps1 -Detach
Get-Content local_assets/wx_download.log -Tail 20 -Wait
```

2026‑12‑08 夜间实测：20:00 起单连接跌到 30 KB/s，`fuxi-2.1.pt2` 停在 27%；同一时段偶发短暂回升到 ~800 KB/s。**这是线路问题，不是脚本问题**，续传日志留在 `local_assets/wx_download.log`。

### 3.5 实际取了哪些体积件

Aurora 仓库 25.8 GB，但一个月切片用不到全部：

| 文件 | 大小 | 用途 |
|---|---|---|
| `aurora-0.25-small-pretrained.ckpt` | 451 MB | 调试用小模型，冒烟与工具链验证 |
| `aurora-0.25-small-pretrained-test-input.pickle` | 164 MB | 官方测试输入（`Batch`） |
| `aurora-0.25-small-pretrained-test-output.pickle` | 82 MB | 官方测试输出，用于比对 |
| `aurora-0.25-finetuned.ckpt` | 5.0 GB | 正式 1.3 B 模型（预报质量用） |
| `aurora-0.25-static.pickle` | 12 MB | 静态场 |

| 文件 | 大小 | 用途 |
|---|---|---|
| `fuxi-2.1.pt2` | 3.9 GB | 模型本体 |
| `input.nc` | 706 MB | 官方样例初值（2024‑09‑29 00Z，2 帧，已归一化） |
| `mean.nc` / `std.nc` | 各 8 KB | 反归一化 |
| `variables.py` / `data_util.py` / `inference.py` / `plot.py` | 小 | 官方代码，`variables.py` 复用为通道表单一来源 |

---

## 4. 数据集从哪来

| 模型 | 输入 | 来源与说明 |
|---|---|---|
| Aurora | `Batch`（`surf_vars` 2t/10u/10v/msl，`static_vars` z/lsm/slt，`atmos_vars` z/u/v/t/q × 13 层） | 官方 test-input pickle，**真实 ERA5 初值**，由微软随权重发布；这是本轮可离线复现的最小真值样本 |
| FuXi‑2.1 | `(2, 85, 721, 1440)` 预归一化 | 官方 `input.nc`，真实 ERA5 双帧初值（2024‑09‑29 00Z） |

两个模型都要求**真实初值网格**，不是随便造一个就能跑。官方样例是唯一无需注册即可复现的入口，所以本轮以它作为"真实数据集"。

> **下一轮的数据升级路径**：本机没有 CDS API key（`~/.cdsapirc` 不存在），所以暂时拿不到任意日期的 ERA5。可选方案按代价排序：
> 1. **ECMWF 开放数据**（`data.ecmwf.int`，CC‑BY‑4.0，无需注册，本机已连通）——0.25° IFS 分析/预报，可作初值也可作**真值检验**；
> 2. NOAA NOMADS GFS（已验证连通）——0.25°，变量齐全但层集与 ERA5 不同；
> 3. 申请 CDS key，直接取 ERA5/ERA5T。
>
> 关键约束：游戏 canonical 月份是 **2026-03**，到今天（2026‑12‑08）已经是过去时，ERA5T 覆盖该月——**只要拿到 key，就能把 2026-03 换成真值**。这是目前离"真实世界"最近的一步，代价只是注册一个 CDS 账号。

---

## 5. 运行方法

两个 runner 都在 `tools/wx/`，都用 `local_assets/.venv-wx` 的解释器。

### 5.1 Aurora

```powershell
$py = "local_assets\.venv-wx\Scripts\python.exe"

# 冒烟：0.25° 小模型，官方测试输入，跑 1 步（6 h）
& $py tools\wx\run_aurora.py --model small --steps 1 `
    --out local_assets/wx_runs/aurora_small

# 正式：1.3 B finetuned，需要 --input 指定真实初值 Batch
& $py tools\wx\run_aurora.py --model finetuned --steps 1 `
    --input <batch.pickle|batch.nc> --out local_assets/wx_runs/aurora
```

`run_aurora.py` 只做四件事：选 checkpoint、把 `Batch` 放到 CPU、调 `aurora.rollout`（归一化/clip/自回归窗口由 Aurora 自己管）、把**每步只留 6 个 2D 场**写成小 NetCDF（`2t`、`10u`、`10v`、`msl`、`z500`、`t850`、`q850`）。整步全量落盘是 ~200 MB/步，没必要。

### 5.2 FuXi‑2.1

```powershell
& $py tools\wx\run_fuxi.py --steps 1 --device cpu --dtype keep `
    --out local_assets/wx_runs/fuxi
```

> **本机结论**：这段命令能在本机**加载模型并启动前向**，但跑不出一步（实测 **2.96 h CPU、0 步**，见 §6.6）。在 CUDA 主机上同样的命令应当可直接使用。

官方 `inference.py` 在本机跑不起来（`with torch.cuda.device(device)` 对 CPU 设备抛错，且默认 `--device cuda`）。`run_fuxi.py` 复刻同一段循环，保持模型数学不变：

```
state = (1, 2, 85, 721, 1440)          # 归一化
out   = module(state, step, hour, doy) # (1, 2, 85, 721, 1440)
next state = out ; 本次预报 = out[:, -1]
```

**`torch.export` 归档的三个坑**（官方 CUDA 代码碰不到，CPU 移植必踩）：

| 行为 | 结果 |
|---|---|
| `module.eval()` | **抛 `NotImplementedError`**——导出图本身就是推理态，调它反而崩 |
| `module.to(torch.float32)` | **可用**，所以 fp16 checkpoint 能在 CPU 上以 fp32 跑 |
| fp16 原生执行 | **可用**（用 tiny 导出模型验证过），省一半内存 |

这条对 3.9 GB 的归档很关键：权重约 19 亿参数，fp32 要 ~7.8 GB，而本机空闲内存只有 ~11.7 GB。所以 `--dtype keep` 是内存不够时的退路，不是将就。

另外 `variables.py` 现在不是硬依赖：缺失时回退到用 `input.nc` 里的通道名（模型真正消费的就是这个顺序），只是少了一层交叉校验。

同样只落 12 个通道，而不是整步 353 MB。

**但跑不完**：以上都把"能不能加载/启动"解决了，"能不能在合理时间内算完"是另一回事。实测结论见 §6.6——本机 CPU 单步 >3 小时未完成，已停止并留档。

---

## 6. 验证结果

<!-- VERIFY-RESULTS -->
本轮验证分三块：**数据通路**已全部跑通并有实测数字；**模型推理**仍在等权重（§3.2 的线路问题，见下方"进度"）；**QGIS** 已在真实 ERA5 场上通过，见 [`QGIS.md`](QGIS.md)。

### 6.1 数据通路（已验证）

`tools/wx/build_aurora_batch.py` 把 FuXi 的官方初值（真实 ERA5，2024‑09‑29 00Z）翻译成完整 Aurora `Batch`，输出 721×1440、13 层、2 帧、含 4 地面 + 3 静态 + 5 层结变量：

```text
[batch] input.nc: (2, 85, 721, 1440) -> physical units
  2t_K              207.363 ..      318.580
  msl_Pa          95245.547 ..   104397.328
  t850_K            227.432 ..      306.584
  q850_kgkg           0.000 ..        0.018
  z500_m2s2       45982.430 ..    58309.477
[batch] wrote local_assets\wx_runs\init_2024092900.nc (336 MB)
```

这些区间是物理合理性判据，脚本里是硬断言：2 m 气温 207–319 K（−66 … +45 °C）、海平面气压 952–1044 hPa、850 hPa 比湿 0–18 g/kg。任一项越界就报错退出——单位写错时最典型的症状就是比湿大 1000 倍，这种错误不能靠"看着像"放过。

回读验证（`Batch.from_netcdf` → `describe()`）：

```json
{"spatial_shape": [721, 1440], "atmos_levels": [50, 100, 150, 200, 250, 300, 400, 500, 600, 700, 850, 925, 1000],
 "surf_vars": ["10u", "10v", "2t", "msl"], "atmos_vars": ["q", "t", "u", "v", "z"],
 "static_vars": ["lsm", "slt", "z"], "tensor_shape": [1, 2, 721, 1440], "dtype": "torch.float32"}
```

### 6.2 QGIS（已验证）

用同一份真实 ERA5 2 m 气温做工具链验证：**PASS**，处理引擎统计与 numpy 相差 ≤ 3.1e‑5。详见 [`QGIS.md`](QGIS.md)。

### 6.3 顺手发现的上游问题

`aurora-0.25-small-pretrained.ckpt` 与同目录的 `aurora-0.25-small-pretrained-test-input.pickle` **对不上**：

| | checkpoint 期望 | 官方 test-input |
|---|---|---|
| 地面 + 静态通道数 | `surf_token_embeds.weight` 第 2 维 = **7**（4 地面 + 3 静态 lsm/z/slt） | 只有 4 个地面量，**无静态场** |
| 层结通道数 | `atmos_token_embeds.weight` 第 2 维 = **5**（z/u/v/t/q） | 只有 **4**（u/v/t/q，缺 z） |
| 网格 | 0.25°（721×1440） | **0.45°（400×800）**，7 层 |

也就是说这份调试样例**不能直接**喂给这份调试权重。`run_aurora.py` 现在会从 checkpoint 的嵌入张量反推通道数与变量表（分组嵌入只能拿到数量，逐变量嵌入才能拿到名字），数量对不上时直接报错并打印双方数字，而不是在编码器深处抛 `KeyError`。

绕开的办法不是"改造样例"，而是**用真实数据重建一份完整 Batch**（§6.1）：真实 ERA5 提供 4 个地面量 + 5 个层结量（含 `z`），`aurora-0.25-static.pickle` 提供 3 个静态场（`z`/`lsm`/`slt`）。这样小权重就能在它期望的 400×800 网格上跑起来——§6.4 就是这么做的。1.3 B finetuned 权重仍然要单独下（5.0 GB），它才是 0.25° 的正式模型。

### 6.4 Aurora（已跑通 ✅）

用 §6.1 的真实初值跑 1.3 B 之前的调试权重 `aurora-0.25-small-pretrained.ckpt`（112.8 M 参数）。因为这份权重是分组嵌入、且官方样例只覆盖 400×800 网格，运行方式是**把真实初值重采样到 0.45°**（`--regrid 0.45`，`Batch.crop(4)` 再把 401 行削到 400）。

```text
[aurora] torch 2.15.0+cpu | threads=6 | cuda=False
[aurora] checkpoint aurora-0.25-small-pretrained.ckpt (451 MB)
[aurora] regridded to 0.45 deg
[aurora] input init_2024092900.nc: [1, 2, 401, 800] torch.float32 grid=[401, 800] levels=13
[aurora] valid time ['2024-09-29 00:00:00']
[aurora] checkpoint layout: grouped, 7 surface+static / 5 atmos channels -> using default variable table
[aurora] model ready on cpu in 8.1s, 112.8M params
[aurora] step 1/2 valid=2024-09-29 06:00:00 t2m=280.28 K (13.1s elapsed)
[aurora] step 2/2 valid=2024-09-29 12:00:00 t2m=280.50 K (26.3s elapsed)
[aurora] done: 2 step(s) in 26.3s (13.2s/step), peak RSS 5532.0 MB
```

**物理合理性检验**（`tools/wx/check_forecast.py`，6 h 预报 vs 自身初值；预报必须贴着分析场，否则就是归一化或变量顺序错了）：

| 字段 | 偏差 | RMSE | 最大局地变化 | 空间相关 |
|---|---:|---:|---:|---:|
| `2t` 2 m 气温 | +0.199 K | **2.441 K** | 21.8 K | **0.99305** |
| `msl` 海平面气压 | −12.4 Pa | 288.3 Pa | 2282.5 Pa | 0.97008 |
| `z500` 位势高度 | −1.51 m²/s² | —— | 1677.0 m²/s² | 0.99744 |
| `t850` 850 hPa 温度 | −0.056 K | —— | 16.3 K | 0.99535 |

2 m 气温 6 小时 RMSE **2.4 K**、相关 0.993，对一份"只能用于调试"的权重来说是合理量级；气压的最大局地差 2282 Pa 来自一个正在加深/移动的低压中心，属于 6 h 尺度的正常演变，不是数值漂移。第 2 步（12:00Z）气温 208.4–316.4 K，仍在物理范围内。

**代价**：0.45° 网格、112.8 M 参数下 **13.2 s/步**、峰值内存 **5.5 GB**。按这个比例，1.3 B 参数在 0.25°（4 倍格点、12 倍参数）上单步会显著更重，这也是 §5.1 默认 `--steps 1` 且提供 `--regrid` 的原因。

### 6.4b 正式权重 1.3 B（finetuned）✅

`aurora-0.25-finetuned.ckpt` 到位后（5.0 GB，`fetch_all.ps1` 逐字节校验通过）跑同一份真实初值：

```text
[aurora] checkpoint aurora-0.25-finetuned.ckpt (5038 MB)
[aurora] regridded to 0.45 deg
[aurora] checkpoint layout: grouped, 7 surface+static / 5 atmos channels -> using default variable table
[aurora] model ready on cpu in 24.9s, 1259.2M params
[aurora] step 1/1 valid=2024-09-29 06:00:00 t2m=280.22 K (91.7s elapsed)
[aurora] done: 1 step(s) in 91.7s (91.7s/step), peak RSS 13817.7 MB
```

| 字段 | 偏差 | RMSE | 空间相关 | 对比调试权重 |
|---|---:|---:|---:|---|
| `2t` 2 m 气温 | +0.138 K | **2.379 K** | **0.99338** | 略优于 2.441 K / 0.99305 |
| `msl` 海平面气压 | +3.413 Pa | 300.7 Pa | 0.96737 | 同量级 |
| `z500` 位势高度 | −0.082 m²/s² | —— | 0.99728 | 同量级 |
| `t850` 850 hPa 温度 | −0.047 K | —— | 0.99473 | 同量级 |

**这个 checkpoint 带 LoRA**：`backbone.*.attn.lora_proj/lora_qkv` 有 160 组适配器，直接按默认配置构模型会报几百行 `Unexpected key(s)`。`run_aurora.py` 现在从权重里检测 `lora_` 键并自动打开 `use_lora`，所以同一套命令能同时吃调试权重和正式权重。

**代价**：1259 M 参数在 0.45° 上 **91.7 s/步**、峰值内存 **13.8 GB**。本机 32 GB 里其余应用占约 10 GB，所以 1.3 B 在**原生 0.25°**（4 倍格点 + 2 帧历史）会接近或超过物理内存上限；`--regrid 0.45` 是这台机器上能跑通的分辨率，不是模型的上限。要出正式 0.25° 预报，需要一块有 CUDA 的卡或至少 64 GB 内存。

### 6.5 进度

| 项 | 状态 |
|---|---|
| 权重下载器（`fetch_models.py` / `fetch_all.ps1`） | ✅ 全部目标逐字节校验完成：`fetch_all finished ok` |
| 真实 ERA5 → Aurora Batch | ✅ §6.1 |
| QGIS 工具链 | ✅ §6.2 |
| Aurora 调试权重（112.8 M） | ✅ §6.4，真实初值，物理检验通过 |
| **Aurora 正式权重（1.3 B / LoRA）** | ✅ §6.4b，真实初值，物理检验通过 |
| FuXi‑2.1 权重 | ✅ 3,949,938,963 字节，校验通过 |
| **FuXi‑2.1 推理** | ❌ **本机无法运行**，见 §6.6 |

### 6.6 FuXi‑2.1 在本机无法运行（已停止，结论留档）

不是没试通，是试通之后发现**跑不完**。过程与证据如下。

**已经解决的（否则连加载都不行）**

`torch.export` 归档在本机遇到三个 CUDA 绑定的坑，`run_fuxi.py` 全部处理掉了：

| 坑 | 症状 | 处理 |
|---|---|---|
| 归档元数据把 `cuda:0` 烧进每个张量 | 加载时 `Torch not compiled with CUDA enabled` | 重定向 `deserialize_device` |
| 张量反序列化校验设备 | `_validate_device` 抛错 | 重定向 `default_restore_location` |
| 计算图里内嵌 `_assert_tensor_metadata(device=cuda:0)` 与 `_to_copy(device=cuda:0)` | 前向时 `Tensor device mismatch! Expected: cuda:0, Got: cpu` | 遍历 FX 图，删设备断言、把搬运目标改成 cpu |

三个都修完后，**模型确实加载成功并开始前向**（无报错，持续计算）。

**跑不完的实测数据**

| 指标 | 实测 |
|---|---|
| 权重 | 3,949,938,963 字节（sha256 校验通过） |
| 累计 CPU 时间 | **10,655 s ≈ 2.96 小时** |
| 完成的前向步数 | **0** |
| 并发核数 | ≈ 1 核（fp16 CPU 算子基本不并行） |
| 内存 | Private 7.1 GB，Working Set 只有 0.8–0.9 GB（权重被系统换出，每次前向重新缺页） |
| 对照：同机 Aurora 1.3 B | 91.7 s/步 |

按 19 亿参数 × 65,160 个 patch token 估算，单步量级是 **10 小时以上**。这是硬件条件，不是脚本问题。

**降低网格这条路也堵死了**

想用子采样（`--stride`）把网格降到原来的 1/64 换速度，实测被归档自身拦住：

```
AssertionError: Guard failed: args_0.size()[3] == 721
```

导出的图里既有对训练网格的**形状守卫**，也有写死的 reshape。也就是说 `.pt2` 只能吃 721×1440 的全球网格；要跑区域/降分辨率版本，必须有原始模型重新导出，而原始模型与导出流程都在需要 GPU 的环境里。

**结论**：FuXi‑2.1 在这台机器上无法产出预报。三种可行路径按代价排序：

1. **一块有 CUDA 的卡**（哪怕 8 GB）：仓库自带的 `infer_log.txt` 显示 GPU 上 0.19 s/步，10 天 40 步不到 10 秒。`run_fuxi.py` 在 CUDA 主机上会自动跳过全部 CPU 补丁，行为与官方 `inference.py` 一致。
2. **重新导出小网格版本**：需要 FuXi 的原始模型定义与权重（非 `.pt2`），在能导出时以目标网格重新 `torch.export`。
3. **等大内存机器**：需要 64 GB 以上，且单步仍需数小时——不划算。

`run_fuxi.py` 保留在仓库里，它在 CUDA 主机上应当可直接工作；本机的 CPU 补丁只在 `torch.cuda.is_available()` 为假时安装，GPU 主机上一行都不生效。

---

## 7. 与游戏的接口：`world_slice.py`

模型输出是 721×1440 的场，广播稿、排期、"今天轮渡开不开"都用不了。中间需要一层把场变成**地点 × 日**的事实。

```powershell
& $py tools\wx\world_slice.py --run local_assets\wx_runs\fuxi `
    --sites tools\wx\sites.json --out local_assets\wx_runs\weather_facts.json
```

产物 `weather_facts.json`（schema `freebird-weather-facts/1`）每个站点每天一条。下面这段是**真实产物**的片段（`aurora_small` 那次 2 步预报，12 个真实站点，见 [`verification/weather_facts_sample.json`](verification/weather_facts_sample.json)）：

```json
{
  "date": "2024-09-29",
  "steps": 2,
  "t2m_max_degc": 24.65, "t2m_min_degc": 20.76, "t2m_mean_degc": 22.7,
  "ws10m_max_ms": 3.59, "ws10m_mean_ms": 2.47,
  "rh_mean_pct": null, "precip_mm_day": null, "ssr_mj_m2_day": null,
  "impacts": []
}
```

对应北京 2024‑09‑29。同一次运行里 12 个站点全部落在合理区间：新加坡 27.2–29.1 °C（热带、日较差小）、开罗 24.5–33.0 °C、伦敦 9.1–13.0 °C（秋）、悉尼 17.1–18.8 °C（南半球春）。这次没有触发任何影响标记——九月底的普通一天本来就该是空的；**`null` 表示该模型这次没提供这个通道**（Aurora 只给了 4 地面 + 3 层结量，没有 `tp`/`d2m`/`ssr`），而不是"算出来是 0"。FuXi 跑完才会补齐降水、湿度和辐射。

设计上的两个决定：

1. **单位说出声**：字段名自带单位（`_degc`/`_ms`/`_mm`/`_pct`/`_mj_m2`），不支持"我们约定用开尔文"这种隐性契约。
2. **影响标记必须带规则**：`impacts` 里每条都带 `rule` 字符串，阈值和理由集中在 `IMPACT_RULES` 里。一条不写清理由的游戏规则，将来一定会悄悄腐烂。

默认阈值（都可核对）：

| 标记 | 规则 | 依据 |
|---|---|---|
| `heat_stress` | 日最高气温 ≥ 35 °C | 人体热应激 |
| `freeze` | 日最低气温 ≤ 0 °C | 霜冻/道路结冰 |
| `gale` | 10 m 风速 ≥ 10.8 m/s | 蒲福 6 级下限 |
| `heavy_rain` | 24 h 降水 ≥ 50 mm | 中国气象局暴雨量级 |
| `humid_stress` | 日均相对湿度 ≥ 85 % | 高湿闷热 |
| `low_insolation` | 日总辐射 < 5 MJ/m² | 寡照 |

`sites.json` 里是 12 个**真实地点**，刻意覆盖不同气候区（赤道、季风、沙漠、高纬、南半球），一次预报就能同时触发热应激、霜冻、大风、暴雨。

---

## 8. 许可与合规

| 资产 | 许可 | 处理 |
|---|---|---|
| `microsoft/aurora` 权重 | MIT | 可自由使用，保留版权声明 |
| `tpys/fuxi-2.1` 权重 | CC‑BY‑4.0 | 使用时署名复旦 × SAIS |
| 权重文件本体 | —— | **不入库**；`.gitignore` 拦截 `*.ckpt`/`*.pt2`/`*.pth`/`*.onnx`/`*.safetensors` 与分片 |
| `tools/wx/*.py` | Apache‑2.0 | 与本仓库一致 |

`tools/check_repo_assets.py --strict` 会额外拦截 >2 MB 的入库文件和本机绝对路径，因此本轮新增的验证产物都做了**路径脱敏**（`<repo>`/`<home>` 占位）。

---

## 9. 已知限制与下一步

**限制**

1. **CPU 推理慢**：Arc A750 用不上，一次 6 h 步的代价见 §6。做 30 天 × 4 次的批产需要排队跑，不能交互。
2. **只有一个初值样本**：官方样例是 2024‑09‑29，不是游戏的 2026‑03。
3. **FuXi 官方代码 CUDA-only**：本仓库用 runner 绕开，但没有改官方文件，升级模型时要重新对齐签名。
4. **Aurora 全量仓库 25.8 GB**：只取了需要的体积件，换任务（海浪/空气污染）时要补。

**下一步（按性价比排序）**

1. **拿 CDS key，把 2026-03 换成真值**——这是"真实世界"的最后一块拼图，也正是 [`BROADCAST_SCRIPTS_PLAN.md`](BROADCAST_SCRIPTS_PLAN.md) 里 canonical 月份的定义。
2. **接 ECMWF 开放数据做真值检验**：把预报和事后分析对比，给世界一个 `error_bars` 字段，而不是让玩家相信模型永远是对的。
3. **把 `weather_facts.json` 接进 P5 事实卡**：广播稿的天气条目直接引用事实卡，从根上消灭"模型自由补细节"。
4. **FuXi 40 步全量跑一次**：10 天滚动，看一个月的切片需要几次滚动。
