# Freebird HF · 短波 SDR 监听模拟游戏

> 深夜，一间小屋，一台短波电台。在噪声与衰落之间，你听见了世界。

**Freebird HF** 是一款实时模拟短波收听（SWL）的游戏：真实 IQ 信号合成、真实传播/底噪/衰落/干扰、AM/SSB/CW/数字台，以及一间会随昼夜与天气变化的 2D 小屋。

当前阶段：**M6.5（代码完成）+ M3.5**——单窗口菜单/暂停、QSL 概率+邮路与新卡面、按到货 QSL 解锁、2026-03 的 31 天日期流程、P3 authored 逐日节目、3600 个临时架空填充事件、CC0 猫叫；内容 P5 仍在并行生产。

> 下一版玩家流程（主菜单/暂停、单窗口嵌入页、QSL 申请、按 QSL 数量解锁、每波段 240 台/日、全架空世界）已写入 [`docs/GAME_LOGIC.md`](docs/GAME_LOGIC.md)；当前代码尚未迁移。
技术栈：**Bevy 0.20.1 / Rust 1.99.1 / egui / cpal / rustfft**。

![M3.5 房间与 QSL 墙](docs/verification/m35_room.png)

*M3.5 实机截图（含 4 条测试日志）：房间底图由本地 FLUX.3 Image Klein 生成，左侧桌/收音机/猫保持不变，右侧墙为随日志填卡的 QSL 墙。*

---

## 文档索引

| 文档 | 内容 | 适合谁 |
|---|---|---|
| [`docs/GAME_LOGIC.md`](docs/GAME_LOGIC.md) | **下一版游戏逻辑基线**：主菜单/暂停、单窗口嵌入页、QSL 申请与解锁、240 台/波段/日、架空世界 | 做下一版的人，先读这篇 |
| [`docs/WX_MODELS.md`](docs/WX_MODELS.md) | **真实气候基础模型接入**：Aurora 的获取、运行与验证；权重不入库 | 要真实天气驱动世界的人 |
| [`docs/GEODATA.md`](docs/GEODATA.md) | **世界地理矢量数据与短波传播**：政体/城市/台站/山河/咽喉图层 + ITU-R P.533 电路计算 | 做世界地图/传播/台站的人 |
| [`docs/QGIS.md`](docs/QGIS.md) | **QGIS 工具链验证**：版本、处理引擎、GDAL/PROJ、PyQGIS 离屏渲染 | 做世界地图/空间分析的人 |
| [`docs/DESIGN.md`](docs/DESIGN.md) | 完整设计基线：玩法、世界、2D 场景、DSP、内容、UI、架构、风险 | DSP/传播/内容参考；旧规则冲突以 GAME_LOGIC 为准 |
| [`docs/SIGNAL_MODEL.md`](docs/SIGNAL_MODEL.md) | 信号/传播/噪声/解调的数学与参数标定 | 实现 DSP 的人 |
| [`docs/CONTENT_PIPELINE.md`](docs/CONTENT_PIPELINE.md) | 音乐、新闻、TTS、QSO、CW 的生产流程与版权边界 | 做内容的人 |
| [`docs/AI_WORKFLOW.md`](docs/AI_WORKFLOW.md) | **本地 AI 内容工作流 v2**：事实卡 → 英文母稿 → 文风/事实门禁 → 翻译 → polish → 复核；含已知限制 | 做广播稿、扩量或接 TTS 的人 |
| [`docs/ROADMAP.md`](docs/ROADMAP.md) | M0–M8 里程碑、任务、验收、预估 | 排期与执行 |
| [`docs/CI.md`](docs/CI.md) | GitHub Actions 流水线、分支保护、发布流程 | 提交/发布的人 |
| [`docs/TOOLS.md`](docs/TOOLS.md) | 本机工具链验证报告（含证据与缺口） | 想知道"能不能开工"的人 |
| [`docs/STATUS.md`](docs/STATUS.md) | 当前状态、决策、未决问题、下一轮计划 | 每轮开始时看 |
| [`docs/content_report.summary.json`](docs/content_report.summary.json) | 素材与新闻源的可公开摘要 | 内容/素材核查 |

**推荐顺序**：GAME_LOGIC → DESIGN → ROADMAP → CI → TOOLS → SIGNAL_MODEL → CONTENT_PIPELINE。

---

## 一句话玩法

在 1.8–30 MHz 的短波频段上，用一台模拟 SDR 接收机：

1. **找**：看频谱/瀑布，在噪声里发现信号。
2. **调**：选模式（AM/USB/LSB/CW/FM）、带宽、AGC、拍频，把声音调清楚。
3. **认**：判断这是广播、通联、CW、数字台还是干扰。
4. **抄**：记下呼号、QTH、新闻头条、数字组。
5. **升**：积分 → 解锁新波段、新模式、新设备。

房间昼夜与游戏 UTC 同步，右侧 QSL 卡墙记录你的收听成果；不开场景也能玩（简约模式）。

---

## 核心设计决策

| 决策 | 选择 | 理由 |
|---|---|---|
| 名称 | **Freebird HF**（仓库/二进制 `freebird-hf`） | 已确认 |
| 真实感来源 | 实时 IQ 合成 + 物理链路，而非预录节目 | 每个操作都改变声音，才有"在调电台"的感觉 |
| 传播 | 真实 hamqsl 太阳数据 + 昼夜/灰线 | 每天开机听到的世界不同，形成回访 |
| 场景 | 2D 房间 + 窗外昼夜/天气 | 氛围与状态提示，不做 3D 走动 |
| 内容 | 325 首本地音乐 + 央广真实新闻 + 自建音色 TTS | 真实、可听、可持续生产 |
| 音色 | 4 个自建主力 + 6 个动漫音色仅彩蛋 | 公开版不含克隆音频 |
| 难度 | 默认"标准"（有提示，按系数计分） | 新手能玩，高手可关提示拿满倍率 |
| UI | egui（bevy_egui） | 迭代快，频谱/瀑布用纹理即可 |
| 音频 | cpal 直出 48 kHz + 自研 DSP | 完全控制滤波/AGC/解调 |
| 发行 | 公开；仓库/发行包不含任何版权素材 | 本地素材仅测试，三层隔离 |
| 许可 | **Apache-2.0**（代码 + 作者手绘）；AI 房间底图按 FLUX Kommunity License | 见 `LICENSE`、`assets/ATTRIBUTION.md` |
| 仓库 | GitHub 保持 **Private** | 游戏通过自建下载页发行 |
| 价格/语言 | **免费**，首发中文 | 英文后续 |
| 美术 | 手绘扁平插画 | 2D 场景与 UI 统一风格 |

---

## 已验证（本机）

- **M1 空接收机**：DX12 启动、96 kHz 噪声 IQ、4096 点 FFT/瀑布、调谐、cpal 48 kHz 输出；30 分钟 soak 欠载 0（363,549 块）。
- **M2 AM 音乐台**：6.030 MHz 单台 AM、音乐 PCM 循环、原创合成回退、台站标记/曲目显示。
- **M2b SSB/CW**：7.060 MHz LSB 语音台、7.030 MHz CW 信标、复带通 SSB 滤波、CW 键控包络；16/16 测试通过。
- **M3 面板**：S1–S9+60 分段 S 表、峰值保持、频谱自动量程/峰值标记、瀑布 10–60 行/秒与时间刻度、暂停、6 个记忆频道、设置面板、FPS；1600×900 与 1280×720 均验证。
- **M4 世界**：25 个 HFCC/实测参考台站、UTC 日程、跨午夜时段、距离/昼夜/SFI 传播、实测底噪曲线、独立慢衰落、受扰台差拍/蜂鸣、世界窗口（`W`）与一键调谐。
- **M5 内容**：`build_music.py` / `build_news.py` / `build_qso.py` 生成 12 kHz PCM；本地音乐台、新闻公告与 SSB QSO 已接入，公开构建自动回退合成音。
- **M6 游戏**：未知台隐藏身份、I 识别分类、按 SNR/模式/难度/连击计分、XP 升级、5 个委托、日志本、波段与 CW 解锁、自动存档、新手教程；31/31 测试通过。
- **M3.5 房间**：本地 FLUX.3 生成 1536×384 水彩房间底图；左侧桌/收音机/猫保持原构图，右侧墙为 15 格 QSL 卡墙，随识别日志填卡；昼夜色调、收音机/QSL/猫悬停提示。生成提示/种子见 `tools/generate_room_art.py`。
- Rust 1.99.1 + Bevy 0.20.1 + bevy_egui + cpal + rustfft：编译、运行、出声、中文渲染、动态纹理、GPU（DX12）全部通过。
- 325 首音乐全部可解码（22.5 小时，2.95 GiB）。
- 央广《新闻和报纸摘要》当日音频可拉流（m3u8 → ffmpeg）。
- 中新网 6 个 RSS 频道、IT之家、wttr.in、hamqsl 均可访问。
- VoiceStudio MCP 9 个工具、6 个中文音色；TTS 实测约 3–6× 实时（CPU）。

详见 [`docs/TOOLS.md`](docs/TOOLS.md) 与 [`docs/verification/`](docs/verification/)。

---

## 开发

```powershell
# 环境要求：Rust 1.99.1（rust-toolchain.toml）、ffmpeg、Python 3.12+
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
cargo build --release --locked

# 仓库守卫（CI 同款）
python tools/check_repo_assets.py --strict
python tools/check_docs_links.py
```

**提交纪律**：每次提交后立即 `git push origin main`，并确认 CI 绿。详见 [`docs/CI.md`](docs/CI.md)。

### 运行

```powershell
# 正常启动（6.030 MHz AM 音乐台；无本地 PCM 时用合成测试环）
cargo run

# SSB 语音台（7.060 MHz LSB）
cargo run -- --freq 7060000 --mode lsb

# CW 信标（7.030 MHz CW）
cargo run -- --freq 7030000 --mode cw

# 额外叠加调试载波（6.0315 MHz，AM 1 kHz 调制）
cargo run -- --debug-tone
```

操作：滚轮/点击频谱调谐，`[`/`]` 改步进，`B` 换波段（`Shift+B` 反向），`M` 换模式，`F` 调带宽，`A` 调 AGC，`I` 识别，`L` 日志，`T` 委托，`W` 世界，`G` 设置，`P` 暂停瀑布，`R` 自动量程，`V` 房间，`F12` 性能面板。

---

## 素材与版权

- 代码与作者手绘：**Apache-2.0**，见 [`LICENSE`](LICENSE)。`assets/images/room_base.png` 是 FLUX.3 AI Output，按 FLUX Kommunity License 使用，**不是** Apache-2.0；公开发行前需复核该许可。
- `assets/musics/`、`local_assets/` 为本地层，**gitignored，永不入库/进发行包**；仅用于本地测试。
- 央广新闻音频、RSS 文本、克隆音色同理；公开版不含。
- 发行版提供"无版权素材模式"：程序合成音乐/噪声/语音 + 文字节目，开箱可玩。
- CI 的 `check_repo_assets.py` 会阻止媒体文件、超大文件和本机路径进入仓库。
- 第三方素材与 AI 生成图必须在 `assets/ATTRIBUTION.md` 登记；AI 底图不纳入 Apache-2.0 授权。

---

## 目录

```
assets/        公开数据（RON/美术/音效）；本地素材已被 .gitignore 排除
docs/          设计、CI、验证文档
src/           游戏源码（M1 起）
tools/         内容管线、仓库守卫、验证脚本
.github/       CI 工作流与 Dependabot
```
























