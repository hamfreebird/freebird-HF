# Freebird HF — 工具与环境验证报告

> 日期：2026-12-03 · 机器：Windows 11 Insider 28020 · i5-12490F / 32 GB / Intel Arc A750
> 结论先行：**M1–M4 所需工具齐全**；内容管线可跑通，但 TTS 吞吐与 MCP 超时是已知瓶颈（见 §7）。

---

## 1. 验证矩阵

| 类别 | 项目 | 结论 | 证据 |
|---|---|---|---|
| 语言 | Rust 1.99.1 / Cargo 1.99.1 / MSVC | ✅ | `rustc --version` |
| 引擎 | Bevy 0.20.1（MSRV 1.97.1） | ✅ 编译 + 运行 | 探针构建、窗口截图 |
| UI | bevy_egui 0.43.1 / egui 0.36.2 | ✅ | 探针窗口、中文、动态纹理 |
| 音频 | cpal 0.17.3 | ✅ 设备枚举 + 开流 | `STREAM: opened OK` |
| DSP | rustfft 6.4.1 | ✅ | 2048 点 FFT |
| GPU | Intel Arc A750 / DX12 + Vulkan | ✅（DX12 无报错） | `AdapterInfo`、截图 |
| 中文字体 | simhei.ttf / msyh.ttc | ✅ | `CJK font loaded`、截图 |
| 媒体 | ffmpeg/ffprobe 8.1.2 | ✅ | 转码、拉流、探测 |
| 脚本 | Python 3.12.4 / venv 3.11.16 | ✅ | 内容探针、MCP 客户端 |
| 音乐素材 | 325 首 / 22.5 h / 2.95 GiB | ✅ 全部可解码 | `content_report.summary.json` |
| 新闻音频 | 央广《新闻和报纸摘要》 | ✅ m3u8 可拉流 | 15 s 采样 |
| 新闻文本 | 中新网 6 频道 / IT之家 / wttr | ✅ | RSS 探测 |
| 传播数据 | hamqsl solarxml | ✅ | SFI 108 / K2 / A3 |
| TTS | VoiceStudio 1.30.0 MCP | ✅（有超时限制） | 9 工具、6 音色、生成样本 |
| 打包 | git / node / pnpm | ✅ | 版本命令 |
| 不需要 | cl.exe / 7z | — | 未安装，不影响 |

---

## 2. 环境基线

| 项 | 值 |
|---|---|
| OS | Microsoft Windows 11 家庭版 Insider Preview，10.0.28020 |
| CPU | 12th Gen Intel Core i5-12490F，6 核 12 线程 |
| RAM | 31.8 GB |
| GPU | Intel Arc A750，驱动 32.0.101.8864 |
| 磁盘 | C: 41.8 GB 可用；D: 106.6 GB；H: 288.3 GB |
| 默认音频输出 | “耳机”，F32 / 48000 Hz / 2 ch |
| 其他输出设备 | Realtek Digital Output、HP24QI、扬声器 ×2 |

> 构建产物建议放 H:（仓库所在盘），避免 C: 空间不足。Bevy debug 构建 `target/` 约 4–6 GB。

---

## 3. Rust / Bevy 探针

### 3.1 版本

```
rustc 1.99.1 (58cf8f9c3 2026-10-13)
cargo 1.99.1 (5f94df478 2026-08-27)
rustup 1.29.3
toolchain: stable-x86_64-pc-windows-msvc
targets: x86_64-pc-windows-msvc, x86_64-pc-windows-gnu
```

Bevy 0.20.1 `Cargo.toml`：`edition = 2024`，`rust-version = "1.97.1"` → 满足。

### 3.2 依赖解析与编译

探针工程（仓库外临时目录，例如 `%TEMP%\sdr-probe`，避免污染游戏仓库）：

```toml
bevy = { version = "0.20.1", default-features = false, features = ["2d", "ui"] }
bevy_egui = "0.43.1"
cpal = "0.17.3"
rustfft = "6.4.1"
num-complex = "0.4.6"
rand = "0.9.5"
rand_distr = "0.6.0"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
anyhow = "1"
```

结果：

- `Updating crates.io index` 成功，`Locking 610 packages`，全部下载并编译。
- 首次 debug 构建约 12 分钟；增量构建 25–43 秒。
- 唯一 API 变更：cpal 0.17 的 `SupportedStreamConfig::sample_rate()` 直接返回 `u32`（旧版是 `SampleRate` 元组）；`DeviceTrait::name()` 已废弃，建议 `description()`。
- 探针源码里 `WindowResolution` 只接受 `(u32,u32)`，不接受浮点元组。

### 3.3 运行结果

```
AUDIO out: Ok("耳机")
AUDIO cfg: F32 48000 Hz 2 ch
STREAM cfg: F32 48000 Hz 2 ch
STREAM: opened OK
STREAM: closed
FFT ok, peak=764.977
CJK font loaded
```

- DX12 后端：`AdapterInfo { name: "Intel(R) Arc(TM) A750 Graphics", backend: Dx12, driver: "32.0.101.8864" }`，**0 条错误**。
- Vulkan 后端：同样渲染成功，但启动时 4 条 `VUID-VkSwapchainCreateInfoKHR-imageFormat-01778` 校验错误（wgpu 请求 STORAGE 用途，驱动不支持，随后回退）。
- 截图：[`docs/verification/bevy_probe_ui.png`](verification/bevy_probe_ui.png)（中文 + 动态噪声纹理 + egui 面板）。
- 帧号 444（约 9 秒）→ 约 49 FPS（含启动），满足 M1 的 60 FPS 目标需再测。

**结论**：Bevy + egui + cpal + rustfft 在本机可用；**建议游戏默认 `WGPU_BACKEND=dx12`**，并在启动参数/设置中暴露后端选择。

### 3.4 中文字体

- 系统有 `msyh.ttc`、`simhei.ttf`、`Deng.ttf`、`simsun.ttc` 等。
- 探针用 `simhei.ttf` 注入 egui `FontDefinitions`，中文标题/标签正常显示，无豆腐块。
- `msyh.ttc` 为 TrueType Collection，egui/ab_glyph 对 TTC 支持需验证；首期用 TTF（simhei/Deng）或打包 Noto Sans SC 子集。

### 3.5 动态纹理

- 每帧生成 256×256 `ColorImage` 并通过 `TextureHandle::set` 上传，UI 实时更新。
- egui 0.36 提供 `set_partial(pos, image, options)` → 瀑布可只上传一行，避免每帧 2 MB 全量上传。

---

## 4. 音频设备

| 项 | 结果 |
|---|---|
| 默认输出 | “耳机” |
| 默认格式 | F32，48000 Hz，2 ch |
| 开流 | 成功，700 ms 静音回调无错误 |
| 其他设备 | Realtek Digital Output、HP24QI、扬声器 ×2 |

> 采集设备未验证（游戏不需要麦克风）。

---

## 5. 内容源

### 5.1 音乐

`python tools/probe_content.py`：

```
music files: 325
decodable: 325/325  duration: 22.5 h  size: 2.95 GiB
sample rates: [44100, 48000]
codecs: ['mp3', 'vorbis']
channels: [2]
```

- 全部可解码；完整逐文件清单保留在本地 `docs/content_report.json`（gitignored，含版权元数据），公开摘要见 `content_report.summary.json`。
- 预处理实测：6 分钟曲目 → 26.3 s，输出 8.55 MB（12 kHz mono s16）。
- 全量约 1.81 GiB；单线程约 2.4 h，4 并行约 40 min。

### 5.2 新闻音频（央广）

- 列表页 `https://china.cnr.cn/news/yphf/`：HTTP 200，GBK 编码。
- 文章页：`https://www.cnr.cn/china/news/yphf/20261202/t20261202_527889434.shtml`。
- 音频地址在 `<div class="HiRadioPlayer" data-url="...m3u8?auth=...">`。
- `ffmpeg -t 15 -i "<m3u8>" -ac 1 -ar 24000 out.wav` → 15.0 s / 720 KB，成功。
- 正文页只有编辑/版权信息，**没有文字稿**；新闻抄收题需 ASR 或人工摘要。

### 5.3 文本新闻源

| 源 | 结果 |
|---|---|
| 中新网 即时/时政/国际/财经/体育/健康 | ✅ 各 30 条（健康 26） |
| IT之家 | ✅ 60 条 |
| 36氪 | ⚠️ 200 但无 RSS item（需另解析 JSON/HTML） |
| 联合早报 | ⚠️ 200 但无 item |
| BBC 中文 | ❌ 超时 |
| wttr.in 北京 | ✅ JSON |
| 中新网 科技/娱乐 | ❌ 404（频道名变了） |

> 首期用中新网 6 频道 + IT之家 + wttr 足够；36氪/联合早报后续再适配。

### 5.4 传播数据（hamqsl）

`https://www.hamqsl.com/solarxml.php`：

```xml
<updated> 02 Dec 2026 1752 GMT</updated>
<solarflux>108</solarflux>
<aindex>3</aindex>
<kindex>2</kindex>
<sunspots>80</sunspots>
<xray>B8.0</xray>
<calculatedconditions>
  <band name="80m-40m" time="day">Fair</band>
  <band name="30m-20m" time="day">Good</band>
  ...
</calculatedconditions>
```

- 字段齐全：SFI/A/K/SSN/Xray/太阳风/磁场/Bz/极光/波段条件。
- `solar.html` 同源 HTML 页面亦可解析。
- 建议 15 min 缓存，失败回退上次数据 → 气候学模型。

---

## 6. VoiceStudio TTS（MCP）

### 6.1 服务

| 项 | 值 |
|---|---|
| 后端 | VoiceStudio 1.30.0（health 0.5.7-beta.3） |
| 地址 | `http://127.0.0.1:3900` |
| MCP | `http://127.0.0.1:3900/mcp/`（Streamable HTTP） |
| 引擎 | OmniVoice（k2-fsa/OmniVoice），CPU（Intel Arc 不被 PyTorch 支持） |
| 模型状态 | ready（`loaded_at 2026-12-02T17:56:56Z`） |
| MCP 工具 | 9 个：`generate_speech`、`list_voices`、`list_personalities`、`list_languages`、`transcribe`、`check_health`、`clone_voice`、`describe_voice`、`design_voice` |
| 音色 | 6 个中文 clone（动漫角色，仅彩蛋）+ 4 个自建主力（M5 用 `design_voice` 生成） |

### 6.2 可用的 MCP 配置（替换 `assets/mcp.txt` 模板里的占位符）

```json
{
  "mcpServers": {
    "voicestudio": {
      "command": "C:\\Users\\freebird\\AppData\\Roaming\\VoiceStudio\\runtime\\project\\.venv\\Scripts\\python.exe",
      "args": ["-m", "backend.mcp_shim"],
      "cwd": "C:\\Users\\freebird\\AppData\\Roaming\\VoiceStudio\\runtime\\project",
      "env": {
        "OMNIVOICE_URL": "http://127.0.0.1:3900",
        "OMNIVOICE_CLIENT_ID": "freebird-hf-game"
      }
    }
  }
}
```

> 注意：必须用项目 `.venv` 的 Python；VoiceStudio 自带的 `runtime\.python` 没有 `httpx`，`python -m backend.mcp_shim` 会直接 `ModuleNotFoundError`。

### 6.3 生成实测

| 文本 | 音频 | 耗时 | RTF |
|---|---|---|---|
| “你好，这里是测试广播。”（13 字） | 1.71 s | 36.2 s（含首次预热） | 21× |
| 41 字新闻句 | 7.42 s | 23.1 s | **3.1× 实时** |
| MCP 路径 42 字 | 6.59 s | 38.7 s | 5.9× |

- 输出：24 kHz mono WAV（`/v1/audio/speech`），TTS 质量可懂。
- 短句的固定开销占比高；**长句吞吐约 3× 实时**，即 1 分钟音频约 3 分钟生成。
- 直接 HTTP 与 MCP 都能出音频；MCP 返回 JSON（`audio_id`、`generation_time_s`、`audio_duration_s`、`wav_base64`）。
- 样本：本地 `assets/test_tts/tts_mcp_*.wav`（6.59 s，有效 WAV；gitignored，不随仓库分发）。

### 6.4 已知问题

1. **模型加载卡死**：首次加载若超时，会进入 `ModelLoadAbandoned`，之后所有请求 500，必须重启后端（Settings → Logs → Restart backend）。
2. **MCP 代理 300 s 读超时**：`backend/mcp_shim` 硬编码 `httpx.Timeout(300.0)`；首次加载模型或长句会触发 `ReadError`，代理退出。
3. **CPU 推理慢**：Arc A750 无法用于 PyTorch（CPU-only build）；批量生成需按 3–6× 实时规划。
4. **音色偏二次元**：6 个克隆音色是动漫角色；已确定仅作彩蛋，主力用 `design_voice` 自建 4 个音色（M5 执行）。
5. **`effect_preset` 默认 broadcast**：直连 API 输出自带广播效果；需要干声时显式关闭。

### 6.5 复现命令

```bash
# 1. 确认服务与模型
curl http://127.0.0.1:3900/health
curl http://127.0.0.1:3900/model/status

# 2. MCP 握手 + 工具列表
python tools/mcp_client.py

# 3. 生成一段中文并落盘
python tools/verify_tts.py
```

---

## 7. 缺口与对策

| # | 缺口 | 影响 | 对策 | 优先级 |
|---|---|---|---|---|
| 1 | MCP 300 s 超时 | 首次/长句失败 | 预热模型；单句 < 30 字；批量走直连 HTTP（1800 s） | 高 |
| 2 | TTS 3–6× 实时 | 30 个 QSO ≈ 8–15 h | 夜间批处理；先做 6 个验证；`num_step=4` | 高 |
| 3 | 无新闻文字稿 | 抄收题难自动生成 | ASR（VoiceStudio `transcribe`）或人工 20 条 | 中 |
| 4 | 自建音色尚未生成 | 沉浸感/内容 | M5 用 `design_voice` 建 4 个主力音色；动漫仅彩蛋 | 中 |
| 5 | Vulkan 校验报错 | 日志噪音/潜在崩溃 | 默认 DX12；保留 Vulkan 回退 | 中 |
| 6 | 36氪/联合早报/BBC 源不可用 | 新闻多样性 | 用中新网 + IT之家 + 天气；后续补源 | 低 |
| 7 | 央广 m3u8 auth 过期 | 抓取失败 | 每次现取；失败用缓存 | 低 |
| 8 | 无 cl.exe/7z | 无 | 不影响（Rust MSVC 用 link.exe；zip 用 PowerShell） | — |

---

## 8. 依赖版本锁定建议

```toml
bevy = { version = "=0.20.1", default-features = false, features = ["2d", "ui"] }
bevy_egui = "=0.43.1"
cpal = "=0.17.3"
rustfft = "=6.4.1"
rand = "0.9"
rand_distr = "0.6"
serde = { version = "1", features = ["derive"] }
ron = "0.12"
anyhow = "1"
memmap2 = "0.9"
```

- 提交 `Cargo.lock`。
- Bevy 0.20 → 0.21 的 API 变更单独评估，不与玩法开发混在一起。
- 开发期可开 `bevy/dynamic_linking` 加速增量编译（发行关闭）。

---

## 9. 复现清单

```powershell
# 环境
rustc --version; cargo --version
ffmpeg -version
python --version

# 内容源
python tools/probe_content.py

# 太阳能
curl.exe -s https://www.hamqsl.com/solarxml.php

# TTS
curl.exe -s http://127.0.0.1:3900/health
python tools/mcp_client.py
python tools/verify_tts.py

# Bevy 探针（仓库外）
cargo build --manifest-path "$env:TEMP\sdr-probe\Cargo.toml"
$env:WGPU_BACKEND='dx12'; "$env:TEMP\sdr-probe\target\debug\sdr-probe.exe"
```

---

## 10. 最终结论

- **引擎侧**：Bevy 0.20.1 + bevy_egui + cpal + rustfft 在本机编译、运行、出声、中文渲染、动态纹理、GPU 加速全部通过。M1 可以直接开工。
- **内容侧**：325 首音乐、央广新闻音频、RSS 文本、天气、太阳能数据全部可用；TTS 可用但慢，需离线批处理与预热流程。
- **风险**：MCP 超时、TTS 吞吐、动漫音色、Vulkan 校验是四个需要工程化处理的问题，不影响可行性。
- **建议**：按 [`ROADMAP.md`](ROADMAP.md) 先确认 CI 绿、再做 M1（空接收机）；并行准备 M5 的 4 个自建音色与 6 个 QSO 试产。



