# 真实气候基础模型接入 · Aurora

> 日期：2026-12-08（2026-12-09 收敛为 Aurora 单模型）· 机器：Windows 11 Insider / i5‑12490F / 32 GB / **Intel Arc A750（无 CUDA）**
> 结论先行：Aurora 的权重**下载并逐字节校验**、不入库；**已在真实 ERA5 初值上跑通**两个权重（112.8 M 调试权重与 1.3 B + LoRA 正式权重），并用物理量做检验。QGIS 工具链验证见 [`QGIS.md`](QGIS.md)。

---

## 0. 为什么要接真实气候模型

游戏的根本是「用一个月的切片展示一个世界」。前一轮用本地模型批量写广播稿（见 [`P5_LOCAL_BATCH.md`](P5_LOCAL_BATCH.md)）暴露了一个更深的问题：**架空世界的新闻没有事实地基**。抽查里出现的名称漂移、利率数字前后不一致、`ロシア`、`России` 这类真实词残留，都不是提示词能修好的——它们不是措辞问题，是这个世界没有「事实」可言。

在短至一个月的尺度上，天气对人类活动是一种**高频、直接、常带骤变性**的冲击，并且它天然会落到游戏已经在做的那些系统上：

| 冲击面 | 一个月尺度上的表现 | 游戏里落点 |
|---|---|---|
| 公共健康 | 热浪/寒潮/高湿闷热窗口 | 新闻条目、收听者来信 |
| 交通与出行 | 大风、暴雨、能见度、结冰 | 轮渡/公路/航班中断事件 |
| 能源系统 | 采暖度日、制冷负荷、寡照 | 电价、限电、电网告警 |
| 农业与食品供应链 | 霜冻、暴雨、干旱、积温 | 产量预期、食品价格 |
| 劳动生产率与建筑业 | 高温停工、雨季工期 | 工期延误、事故通报 |

所以目标不是「让模型能跑」，而是**给世界一个可核对的事实源**：真实初值 → 真实预报 → 落到具体地点的逐日天气事实 → 广播稿与社会响应。

**Aurora 是地球系统基础模型**（Microsoft）：0.25° 全球场、6 h 步长、多任务（预报/污染/海浪）。它承担这个世界的**气候底座**。

> **范围调整（2026-12-09）**：FuXi‑2.1 已从本仓库移除。它的 `.pt2` 只能吃 721×1440 全球网格（图内写死形状守卫），在本机 CPU 上单步超过 3 小时未完成（实测 2.96 小时 CPU、0 步）。详见 §9。

---

## 1. 硬件与软件基线

| 项 | 值 | 影响 |
|---|---|---|
| CPU | Intel Core i5‑12490F，6 核 12 线程 | 推理主体 |
| RAM | 31.8 GB | 1.3 B 在 0.45° 上峰值 13.8 GB，见 §6 |
| GPU | **Intel Arc A750，8 GB；无 CUDA** | Aurora 官方路径按 GPU 写，本机走 CPU |
| Python | 3.12.4（独立 venv：`local_assets/.venv-wx`） | 不污染系统 Python |
| torch | 2.15.0+cpu | `torch.cuda.is_available()` 为假 |
| 磁盘 | D: 160 GB / H: 291 GB | 权重放 `local_assets/models/`，HF 缓存放 `H:` |

> **Arc A750 不被 PyTorch 支持**这件事在 [`TOOLS.md`](TOOLS.md) §6.4 已记录过一次（TTS 因此只能跑 CPU）。Aurora 的 `forward` 会自动落到 `device_type="cpu"` 的 autocast 分支，所以 CPU 是一条被支持、但很慢的路径。

---

## 2. 模型概况

| 项 | microsoft/aurora |
|---|---|
| 类型 | 地球系统基础模型（预报 / 污染 / 海浪等多任务） |
| 分辨率 | 0.25°（721×1440），13 层 |
| 时间步 | 6 h |
| 规模 | 1.3 B 参数（正式权重 1259.2 M） |
| 权重格式 | `.ckpt`（PyTorch state_dict），正式权重**带 LoRA** |
| 仓库体积 | **25.8 GB**（14 个体积件） |
| 许可 | **MIT** |
| 官方推理代码 | `pip install microsoft-aurora`，本机装的是 2.0.1 |

许可允许商用与二次分发，条件是保留署名。**权重本身不入库**，仓库里只有获取脚本、runner 和文档；这与 `assets/musics/`、`local_assets/` 的既有隔离口径一致。

---

## 3. 权重获取：为什么不能直接用 `hf download`

这是本轮花时间最多的一段，记录在这里避免下次重踩。

### 3.1 三个坑

1. **环境变量里的坏 CA**。本机 `SSL_CERT_FILE` / `REQUESTS_CA_BUNDLE` 指向 VoiceStudio 运行时的旧 `cacert.pem`，导致所有 Python HTTPS 请求报 `CERTIFICATE_VERIFY_FAILED`。而这里 TLS 是**被私有根证书重签的**，只有 Windows 证书存储认它——`curl.exe` 和 `Invoke-WebRequest` 正常，certifi 不行。
   解法：`truststore.inject_into_ssl()`，让 Python 用 Windows 存储。

2. **Xet 存储 + 直连极慢**。大文件都是 Hugging Face *Xet* 存储，`hf download` 走 `cas-server.xethub.hf.co`，在本机**直接卡死在 0 字节**。关掉 Xet 后会 302 到 `cas-bridge.xethub.hf.co`。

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
- 每段有**墙钟上限**，但上限必须给足（`min(3600, len/8KB)`）：早期设成 `min(420, len/32KB)`，而 25 MB 的分片在 60 KB/s 下要 7 分钟，于是健康分片超时被删、下一轮从头再来，带宽大半浪费在重下同一批字节上；
- 遇到 429/5xx 指数退避；
- **token 只发给 `huggingface.co`**，绝不发给第三方镜像（仓库是公开的，凭据在那儿没用，只会泄露给不受控的运营方）。

```powershell
# 列出（不下载）
python tools/wx/fetch_models.py list microsoft/aurora --include "aurora-0.25-*"

# 取正式权重 + 静态场
python tools/wx/fetch_models.py get microsoft/aurora `
  --include "aurora-0.25-finetuned.ckpt" `
  --include "aurora-0.25-static.pickle" `
  --dest local_assets/models/aurora --workers 8
```

### 3.4 无人值守：`tools/wx/fetch_all.ps1`

这条线路会长时间掉到几 KB/s，不能用单次调用去赌。`fetch_all.ps1` 把需要的体积件与**精确字节数**写死，循环重调 `fetch_models.py` 直到每个文件大小与 Hub 公布值逐字节相等；`fetch_models.py` 从磁盘上的分片续跑，所以每轮都不会白费。

```powershell
# 脱 shell 运行（会话关了也在下），日志写到 local_assets/wx_download.log
pwsh -NoProfile -File tools/wx/fetch_all.ps1 -Detach
Get-Content local_assets/wx_download.log -Tail 20 -Wait
```

最终完成时日志里是 `fetch_all finished ok`。

### 3.5 实际取了哪些体积件

Aurora 仓库 25.8 GB，但一个月切片用不到全部：

| 文件 | 大小 | 用途 |
|---|---|---|
| `aurora-0.25-finetuned.ckpt` | 5.0 GB | 正式 1.3 B 模型（**带 LoRA**），预报质量用 |
| `aurora-0.25-small-pretrained.ckpt` | 451 MB | 调试用小模型，工具链验证与快速迭代 |
| `aurora-0.25-small-pretrained-test-input.pickle` | 164 MB | 官方测试输入（`Batch`） |
| `aurora-0.25-small-pretrained-test-output.pickle` | 82 MB | 官方测试输出 |
| `aurora-0.25-static.pickle` | 12 MB | 静态场（`z`/`lsm`/`slt`） |

---

## 4. 数据集从哪来

Aurora 需要 `Batch`：`surf_vars`（2t/10u/10v/msl）、`static_vars`（z/lsm/slt）、`atmos_vars`（z/u/v/t/q × 13 层）。

| 来源 | 说明 |
|---|---|
| `local_assets/wx_runs/init_2024092900.nc` | **当前使用的真实初值**：2024‑09‑29 00Z 的 ERA5 分析场，已转成完整 Aurora `Batch`（721×1440×13 层，2 帧历史） |
| `tools/wx/fetch_era5.py` | 重新生成它的工具：从 Copernicus CDS 直接取 ERA5 并组装成 `Batch` |
| 静态场 | Aurora 官方 `aurora-0.25-static.pickle`（`z`/`lsm`/`slt`，0.25°） |

**这个初值不是编的**：数值范围在文件里就能核对——2 m 气温 207.4–318.6 K、海平面气压 95 246–104 397 Pa、850 hPa 比湿 0–0.018 kg/kg、500 hPa 位势 45 982–58 309 m²/s²。任一项越界，脚本会直接报错退出。

> **数据升级只差一次点击**：游戏 canonical 月份是 **2026-03**，到今天已是过去时，ERA5T 覆盖该月。CDS key 已配置在仓库外的 `~/.cdsapirc`（`.gitignore` 拦截 `.cdsapirc` 与 `.hf_token`），认证已通过；剩下的只是**在 CDS 网站接受 ERA5 数据集许可**——否则请求会被 `403 required licences not accepted` 拒绝。接受后：
>
> ```powershell
> python tools/wx/fetch_era5.py --init 2026030100 --out local_assets/era5/init_2026030100.nc
> python tools/wx/run_aurora.py --model finetuned --input local_assets/era5/init_2026030100.nc --regrid 0.45
> ```
>
> 许可链接：`reanalysis-era5-pressure-levels` 与 `reanalysis-era5-single-levels` 两个数据集的 download 页。

---

## 5. 运行方法

runner 都在 `tools/wx/`，都用 `local_assets/.venv-wx` 的解释器。

```powershell
$py = "local_assets\.venv-wx\Scripts\python.exe"

# 调试权重：官方测试输入，1 步（6 h）
& $py tools\wx\run_aurora.py --model small --steps 1 `
    --out local_assets/wx_runs/aurora_small

# 正式权重：真实初值，0.45° 网格跑 1 步
& $py tools\wx\run_aurora.py --model finetuned `
    --input local_assets\wx_runs\init_2024092900.nc --regrid 0.45 --steps 1 `
    --out local_assets\wx_runs\aurora_1p3b
```

`run_aurora.py` 只做四件事：选 checkpoint、把 `Batch` 放到 CPU、调 `aurora.rollout`（归一化/clip/自回归窗口由 Aurora 自己管）、把**每步只留 6 个 2D 场**写成小 NetCDF（`2t`、`10u`、`10v`、`msl`、`z500`、`t850`、`q850`）。整步全量落盘是 ~200 MB/步，没必要。

两个让它能吃下不同权重的设计：

- **变量表从权重反推**。官方 small 权重的嵌入是**分组**的（`encoder.surf_token_embeds.weight` 形状 `(embed, 7, 2, 4, 4)`），键里没有变量名，只能拿到通道数；脚本用通道数校验默认变量表（4 地面 + 3 静态 = 7，层结 5），对不上就带着双方数字报错，而不是在编码器深处抛 `KeyError`。
- **LoRA 自动识别**。`aurora-0.25-finetuned.ckpt` 里有 160 组 `lora_proj`/`lora_qkv` 适配器，按默认 `use_lora=False` 构模型会报几百行 `Unexpected key(s)`。脚本扫描 `lora_` 键自动打开 LoRA，所以同一套命令既能跑调试权重也能跑正式权重。

---

## 6. 验证结果

### 6.1 数据通路

`local_assets/wx_runs/init_2024092900.nc` 是一份完整 Aurora `Batch`：721×1440、13 层、2 帧、含 4 地面 + 3 静态 + 5 层结变量。

```text
2t_K              207.363 ..      318.580
msl_Pa          95245.547 ..   104397.328
t850_K            227.432 ..      306.584
q850_kgkg           0.000 ..        0.018
z500_m2s2       45982.430 ..    58309.477
```

回读验证（`Batch.from_netcdf` → `describe()`）：

```json
{"spatial_shape": [721, 1440], "atmos_levels": [50, 100, 150, 200, 250, 300, 400, 500, 600, 700, 850, 925, 1000],
 "surf_vars": ["10u", "10v", "2t", "msl"], "atmos_vars": ["q", "t", "u", "v", "z"],
 "static_vars": ["lsm", "slt", "z"], "tensor_shape": [1, 2, 721, 1440], "dtype": "torch.float32"}
```

### 6.2 QGIS

用同一份真实 ERA5 2 m 气温做工具链验证：**PASS**，处理引擎统计与 numpy 相差 ≤ 3.1e‑5。详见 [`QGIS.md`](QGIS.md)。

### 6.3 上游样例与权重对不上

`aurora-0.25-small-pretrained.ckpt` 与同目录的 `aurora-0.25-small-pretrained-test-input.pickle` **对不上**：

| | checkpoint 期望 | 官方 test-input |
|---|---|---|
| 地面 + 静态通道数 | `surf_token_embeds.weight` 第 2 维 = **7**（4 地面 + 3 静态 lsm/z/slt） | 只有 4 个地面量，**无静态场** |
| 层结通道数 | `atmos_token_embeds.weight` 第 2 维 = **5**（z/u/v/t/q） | 只有 **4**（u/v/t/q，缺 z） |
| 网格 | 0.25°（721×1440） | **0.45°（400×800）**，7 层 |

所以那份调试样例不能直接喂给那份调试权重。绕开的办法不是"改造样例"，而是**用真实数据重建一份完整 Batch**（§6.1）：真实 ERA5 提供 4 个地面量 + 5 个层结量（含 `z`），官方静态场补上 3 个静态量。这样小权重就能在它期望的 400×800 网格上跑起来——§6.4 就是这么做的。

### 6.4 调试权重（112.8 M）✅

真实初值、`--regrid 0.45`（`Batch.crop(4)` 把 401 行削到 400）：

```text
[aurora] checkpoint aurora-0.25-small-pretrained.ckpt (451 MB)
[aurora] regridded to 0.45 deg
[aurora] checkpoint layout: grouped, 7 surface+static / 5 atmos channels -> using default variable table
[aurora] model ready on cpu in 8.1s, 112.8M params
[aurora] step 1/2 valid=2024-09-29 06:00:00 t2m=280.28 K (13.1s elapsed)
[aurora] step 2/2 valid=2024-09-29 12:00:00 t2m=280.50 K (26.3s elapsed)
[aurora] done: 2 step(s) in 26.3s (13.2s/step), peak RSS 5532.0 MB
```

### 6.5 正式权重（1.3 B + LoRA）✅

```text
[aurora] checkpoint aurora-0.25-finetuned.ckpt (5038 MB)
[aurora] regridded to 0.45 deg
[aurora] model ready on cpu in 24.9s, 1259.2M params
[aurora] step 1/1 valid=2024-09-29 06:00:00 t2m=280.22 K (91.7s elapsed)
[aurora] done: 1 step(s) in 91.7s (91.7s/step), peak RSS 13817.7 MB
```

### 6.6 物理合理性检验

`tools/wx/check_forecast.py` 把 6 h 预报与它自己的初值比——预报必须贴着分析场，否则就是归一化或变量顺序错了。

| 字段 | 权重 | 偏差 | RMSE | 最大局地变化 | 空间相关 |
|---|---|---:|---:|---:|---:|
| `2t` 2 m 气温 | 1.3 B | +0.138 K | **2.379 K** | 19.3 K | **0.99338** |
| `2t` 2 m 气温 | 112.8 M | +0.199 K | 2.441 K | 21.8 K | 0.99305 |
| `msl` 海平面气压 | 1.3 B | +3.413 Pa | 300.7 Pa | 2517.5 Pa | 0.96737 |
| `z500` 位势高度 | 1.3 B | −0.082 m²/s² | —— | 1583.8 m²/s² | 0.99728 |
| `t850` 850 hPa 温度 | 1.3 B | −0.047 K | —— | 16.1 K | 0.99473 |

两个独立权重给出量级一致、且互相印证的结果：2 m 气温 6 小时 RMSE 约 2.4 K、相关 0.993，对 6 h 尺度是合理量级。气压的最大局地差 2.5 kPa 来自一个正在加深/移动的低压中心，属于 6 h 尺度的正常演变，不是数值漂移。

**代价**：1.3 B 参数在 0.45° 上 **91.7 s/步**、峰值 **13.8 GB**。本机 32 GB 里其余应用占约 10 GB，所以正式权重在**原生 0.25°**（4 倍格点 + 2 帧历史）会接近或超过物理内存上限；`--regrid 0.45` 是这台机器上能跑通的分辨率，**不是模型的上限**。要出正式 0.25° 预报，需要一块有 CUDA 的卡或至少 64 GB 内存。

---

## 7. 与游戏的接口：`world_slice.py`

模型输出是 721×1440 的场，广播稿、排期、"今天轮渡开不开"都用不了。中间需要一层把场变成**地点 × 日**的事实。

```powershell
& $py tools\wx\world_slice.py --run local_assets\wx_runs\aurora_1p3b `
    --sites tools\wx\sites.json --out local_assets\wx_runs\weather_facts.json
```

产物 `weather_facts.json`（schema `freebird-weather-facts/1`）每个站点每天一条。下面这段是**真实产物**的片段（见 [`verification/weather_facts_sample.json`](verification/weather_facts_sample.json)）：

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

`sites.json` 里是 12 个**真实地点**，刻意覆盖不同气候区（赤道、季风、沙漠、高纬、南半球）。

> **`null` 的含义**：表示**这个模型这次没提供这个通道**，不是"算出来是 0"。Aurora 的地面输出只有 `2t`/`10u`/`10v`/`msl`，没有降水、露点与辐射，所以 `precip_mm_day`、`rh_mean_pct`、`ssr_mj_m2_day` 目前恒为 `null`。要补齐降水与辐射，需要换个模型或换一条输出路径。

---

## 8. 许可与合规

| 资产 | 许可 | 处理 |
|---|---|---|
| `microsoft/aurora` 权重 | **MIT** | 可自由使用，保留版权声明 |
| 权重文件本体 | —— | **不入库**；`.gitignore` 拦截 `*.ckpt`/`*.pt2`/`*.pth`/`*.onnx`/`*.safetensors` 与分片 |
| 凭据 | —— | `.hf_token` 与 `.cdsapirc` 均不入库；CDS key 存放在仓库外的 `~/.cdsapirc` |
| `tools/wx/*.py` | Apache‑2.0 | 与本仓库一致 |

`tools/check_repo_assets.py --strict` 会额外拦截 >2 MB 的入库文件和本机绝对路径，因此本轮新增的验证产物都做了**路径脱敏**（`<repo>`/`<home>` 占位）。

---

## 9. 已知限制与下一步

**限制**

1. **CPU 推理慢**：Arc A750 用不上。1.3 B 在 0.45° 上 91.7 s/步；原生 0.25° 在这台机器上放不下（§6.6）。
2. **只有一个初值样本**：真实初值是 2024‑09‑29，不是游戏的 2026‑03。
3. **地面要素不全**：Aurora 的 `surf_vars` 只有 2t/10u/10v/msl，没有降水/辐射/露点，所以天气事实里这三项为 `null`。
4. **Aurora 全量仓库 25.8 GB**：只取了需要的体积件，换任务（海浪/空气污染）时要补。

**为什么移除了 FuXi‑2.1（2026-12-09）**

FuXi‑2.1 曾是第二来源。它的 `.pt2` 在本机把三个 CUDA 绑定坑都修通了（设备元数据、反序列化设备校验、图内 `_assert_tensor_metadata`/`_to_copy`），模型能加载并开始前向；但全球 721×1440 网格在 CPU 上**累计 2.96 小时 CPU、0 步**，只有约 1 个核在动且权重被系统换出。子采样降网格也被归档自身的形状守卫挡住（`Guard failed: args_0.size()[3] == 721`），因为导出图里写死了训练网格。

结论：FuXi 在这台机器上无法产出预报，需要一块 CUDA 卡（官方日志 0.19 s/步）或重新导出小网格版本。按此，权重、`input.nc`、runner 与相关文档已全部移除，只保留 Aurora。

**下一步（按性价比排序）**

1. **接受 CDS 的 ERA5 许可**，把游戏自己的 canonical 月份 2026-03 接进来——这是"真实世界"的最后一块拼图，也正是 [`BROADCAST_SCRIPTS_PLAN.md`](BROADCAST_SCRIPTS_PLAN.md) 里 canonical 月份的定义。
2. **接 ECMWF 开放数据做真值检验**：把预报和事后分析对比，给世界一个 `error_bars` 字段，而不是让玩家相信模型永远是对的。
3. **把 `weather_facts.json` 接进 P5 事实卡**：广播稿的天气条目直接引用事实卡，从根上消灭"模型自由补细节"。
4. **换一张能用的 GPU**：Aurora 可回到原生 0.25°，一步从 92 s 降到亚秒级，才有条件做整月 × 多成员的批产。

---

## 10. 2026-12-28 · 虚拟 2026-03 切片与整月天气事实

**目标**：给 canonical 月份 2026-03 一份可查、可复现的逐日天气事实底座。CDS 的 ERA5 许可仍未接受（探测请求返回 403），所以按飞鸟确认的方案走**虚拟切片**：

| 决策 | 结论 |
|---|---|
| 3 月 1 日 00Z 初值 | **季节订正合成**（以真实 ERA5 2024-09-29 00Z 分析场为底本，太阳辐射驱动的温度/湿度/位势订正） |
| 模型 | Aurora 1.3B `aurora-0.25-finetuned.ckpt` + LoRA，0.45°（400×800），CPU 12 线程 |
| 步数 | 124 步 × 6 h：3/1 00Z → 4/1 00Z（第 124 步为边界，不计入 3 月逐日统计） |
| 地区口径 | 48 城逐日 + 11 政体日汇总 + 8 气候带日汇总 |
| 冲突裁决 | **月表/地理册优先**：`10_month_2026-03.md`、`01_geography.md` 的既有锚点保留权威，模型作逐日基线并列出偏差 |

### 10.1 虚拟切片（`tools/wx/make_virtual_slice.py`）

- 底本 `local_assets/wx_runs/init_2024092900.nc`（真实 ERA5 2024-09-29 00Z，721×1440×13 层，两帧历史 9/28 18Z + 9/29 00Z）。
- **太阳辐射差**：Cooper 赤纬公式；δ(9/29) = −3.82°、δ(3/1) = −8.29°；ΔQ = Q(3/1) − Q(9/29)，±38 W/m² 截断。北半球 40–70° ΔQ ≈ −35…−42 W/m²，南半球 40–60° ≈ +33…+49 W/m²。
- **温度**：ΔT = k × ΔQ；k = 北半球陆地 0.42、北半球海洋 0.22、南半球陆地 0.25、南半球海洋 0.16 K/(W/m²)，15°S–15°N 平滑过渡，陆海权重用 `static_lsm`。13 层气温按层权重同幅度订正（1000–700 hPa 1.0 → 50 hPa 0.30）。
- **湿度**：q_new = q_old × es(T_new)/es(T_old)（Magnus，保持 RH 近似不变，截断 0–0.06 kg/kg）。
- **位势**：自 1000 hPa 向上静力积分 Δz = (Rd/g)·ΔT层·ln(p下/p上)。
- **保持不变**：10 m 风、海平面气压、静态场（z/lsm/slt）沿用真实分析场——即“9 月末真实环流 + 3 月热力学”的折中。
- 输出：`local_assets/wx_runs/virtual_2026-03-01/init_2026030100.nc`（349 MB，时间元数据 2026-03-01 00Z，本地不入库）与 `virtual_slice.json`。
- 订正后初值：2 m 气温均值 **280.13 → 278.65 K**，范围 **216.9–315.9 K**；850 hPa 比湿 0–0.0244 kg/kg；500 hPa 位势 46 103–58 195 m²/s²；无 NaN。

### 10.2 整月 rollout（`tools/wx/run_aurora.py`）

- `--model finetuned --regrid 0.45 --steps 124 --threads 12`；实测 **86.9 s/步**、总 **10 779.8 s（2.99 h）**、峰值 RSS **13 819 MB**；输出 `local_assets/wx_runs/aurora_virtual_2026-03/001.nc … 124.nc`（约 1.1 GB）+ `manifest.json`。
- 稳定性：124 步全部无 NaN；2 m 气温全球日均值范围 **276.79–279.47 K**；单步全球均值最大跳变 0.438 K（3/11 00Z）。
- 漂移（如实记录）：全格点未加权日平均 2 m 气温 3/1 **5.76 °C** → 3/3 峰值 **6.01 °C** → 3/18 谷值 **3.98 °C** → 3/31 **5.01 °C**，月内约 **2 K** 的漂移。逐日数字是“世界自己的天气”，不是真实天气预报。

### 10.3 切片与事实文档（`tools/wx/month_slice.py`、`render_weather_doc.py`）

- 采样：UTC 日 00/06/12/18 UTC 四次；3/1 00Z 取重网格后的虚拟初值，其余取第 1–123 步。
- **48 城**：`assets/world/07_cities.md` 坐标在 0.45° 格点双线性插值。
- **11 政体 / 8 气候带**：`world_nations.geojson` / `world_climate.geojson` 多边形圈格点，均值 cos(纬度) 面积加权；“最高/最低”是区域内格点极值。最小区域日升群岛 190 格点，最大南极 29 433 格点。
- 字段：`t2m_max/min/mean`、`ws10m_max/mean`、`msl_mean`、`t850_mean`、`z500_gpm_mean`、`q850_mean_gkg`；影响标记只算 `heat_stress`（≥35 °C）、`freeze`（≤0 °C）、`gale`（≥10.8 m/s）。降水、相对湿度、辐射、能见度、PM10 **模型不提供，标为不可用、不编造**。
- 产物：
  - `assets/data/wx/weather_2026-03.json`（791 KB，schema `freebird-weather-facts/2`；文档中 48 城 / 11 政体 / 8 气候带 × 31 天逐日）
  - `assets/world/14_weather_2026-03.md`（155 KB，2680 行；含口径、月表锚点对照、逐日表、偏差与缺口、复现命令）
- 月表锚点对照（18 条城市温度锚点）：**9 条**落在模型日内最低–最高区间、**6 条**高于模型最高（3/22 摩诃城 44.6 °C 高 9.5 °C；3/22 卡维港 41 °C 高 8.2 °C；3/9、3/16、3/24 海屿 31/32/31 °C；3/26 银港 24 °C）、**3 条**低于模型最低（3/8 白岭 −2 °C；3/10 北松城 −8 °C；3/11 诺德港 8 °C）。按约定**月表优先**，旧文档不改，偏差逐条列在 `14_weather` §3/§7。
- 模型无降水/湿度/辐射/PM10，月表里的春雨、雷暴、沙尘、干旱、洪水、火山灰、樱花等定性事件保持月表原文。

### 10.4 复现

```powershell
$py = "local_assets\.venv-wx\Scripts\python.exe"
& $py tools\wx\make_virtual_slice.py
& $py tools\wx\run_aurora.py --model finetuned --input local_assets\wx_runs\virtual_2026-03-01\init_2026030100.nc `
    --regrid 0.45 --steps 124 --out local_assets\wx_runs\aurora_virtual_2026-03 --threads 12
& $py tools\wx\month_slice.py
& $py tools\wx\render_weather_doc.py
```

**局限**：虚拟初值不是真实 2026-03-01 分析场（环流带 9 月末特征）；31 天自回归向气候态平滑、全球均温漂移约 2 K；6 小时采样极值低估真实极值；区域边界格点近似；缺降水/湿度/辐射通道。上游下一步仍是接受 CDS ERA5 许可，用真实 2026-03 分析场替换虚拟切片。
