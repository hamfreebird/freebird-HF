# Freebird HF — 内容生产管线

> 配套：[`DESIGN.md`](DESIGN.md) §6 · [`TOOLS.md`](TOOLS.md)（本机实测数据）

## 0. 原则

1. **一次生产，多次使用**：所有音频预生成、可缓存、可校验；运行时只做 mmap 播放与 DSP。
2. **纯文本可重生成**：剧本 → 语音 → 音频，每一步都有中间产物（JSON/RON），改词不用重录全部。
3. **失败可降级**：新闻源挂了用缓存，TTS 挂了用旧音频，素材缺失用程序合成。
4. **不把版权素材放进发行包**：`assets/musics/`、`local_assets/audio/news/` 属于"本地素材层"。

---

## 1. 目录布局

**公开层（入库，可随发行包分发）**

```
assets/
├── data/                       # 纯文本数据（入库）
│   ├── stations.ron            # 台站与日程
│   ├── programs.ron            # 节目编排
│   ├── qso_scripts.ron         # 通联剧本
│   ├── cw_messages.ron         # CW 报文
│   ├── quiz.ron                # 题库
│   └── manifest.ron            # 音频清单（时长/响度/来源/哈希；不含音频）
├── art/                        # 原创 2D 场景与 UI 美术
└── sfx/                        # 原创/CC0 UI 音效
docs/                           # 设计、CI、玩家文档
src/                            # 代码
tools/                          # 内容管线与校验脚本
```

**本地层（gitignored，永不入库/不进发行包）**

```
assets/musics/                  # 原始音乐（用户提供，325 首，2.95 GiB）
local_assets/
├── audio/music/                # 预处理 PCM（12 kHz mono s16），约 1.8 GiB
├── audio/news/                 # 每日新闻 PCM（约 20 MB/天）
├── audio/qso/                  # 逐句通联语音
├── audio/ids/                  # 台标、广告、报时
├── audio/weather/              # 天气口播
├── voices/                     # 克隆/自建音色参考（如允许）
└── raw/                        # 抓取的原始文件（临时，可删）
```

- `.gitignore` 覆盖 `assets/musics/`、`local_assets/`。
- `tools/check_repo_assets.py` 在 CI 中阻止媒体文件被跟踪。
- 游戏启动时扫描 `local_assets/`；不存在则使用程序合成内容。

---

## 2. 音乐管线（已实测）

### 2.1 处理链

```bash
ffmpeg -hide_banner -loglevel error -y \
  -i "assets/musics/<in>.mp3" \
  -ac 1 -ar 12000 \
  -af "highpass=f=90,lowpass=f=4800,acompressor=threshold=-18dB:ratio=3:attack=5:release=120,loudnorm=I=-18:TP=-3" \
  -f s16le "local_assets/audio/music/<slug>.pcm"

# 可选：显示用曲目名（放在同名 .title 文件）
echo "艺术家 — 曲名" > "local_assets/audio/music/<slug>.title"
```

- 12 kHz 单声道：AM 广播 4.5 kHz 带宽足够，文件最小。
- `highpass 90`：去掉直流与低频隆隆声（真实广播链路）。
- `lowpass 4800`：模拟发射机/接收机带宽。
- `acompressor` + `loudnorm`：广播的"压缩感"，避免曲目间音量跳变。
- 输出裸 16-bit little-endian PCM（12 kHz mono）；M2 启动时加载并循环播放，无需解码。
- M2 台站扫描 `local_assets/audio/music/*.pcm`，取排序后的第一个；没有文件时使用内置合成测试环。
- M2b SSB 语音台扫描 `local_assets/audio/ssb/*.pcm`；当前测试句由 VoiceStudio 生成（“CQ CQ CQ，这里是 BG1ABC…”），仅本地。正式内容在 M5 用自建音色批量生成。

### 2.2 实测

| 项目 | 数值 |
|---|---|
| 单曲（6:00）耗时 | 26.3 s（含 loudnorm） |
| 输出大小 | 8.55 MB / 6 min（24 kB/s） |
| 全量 325 首 / 22.5 h | 约 1.81 GiB |
| 单线程总耗时 | 约 2.4 h |
| 4 并行 | 约 40 min |

> `loudnorm` 是主要开销；如赶时间可先 `-af volume` + `alimiter`，后续再补响度归一。
> 断点续跑：脚本检查目标文件存在且时长误差 < 1 s 则跳过。

### 2.3 命名与元数据

- 源文件名：`艺术家 - 标题.mp3`；解析失败时人工映射表 `assets/data/music_overrides.ron`。
- slug：`<artist-slug>__<title-slug>`，冲突加序号；保留原始标题用于显示。
- 曲目属性（人工/规则）：`mood`（calm/epic/folk/lofi）、`energy`（0–1）、`instrumental`（默认 true）。
- 电台编曲：按 mood 聚类，每台一个池子；相邻曲目避免同艺术家。

### 2.4 manifest 结构

```ron
[
  (
    id: "cma__amor",
    file: "music/cma__amor.pcm",
    title: "Amor",
    artist: "CMA",
    duration_s: 245.3,
    sample_rate: 12000,
    channels: 1,
    loudness_lufs: -18.0,
    peak_dbfs: -3.0,
    mood: Calm,
    energy: 0.3,
    source_hash: "sha256:<hash>",
  ),
]
```

---

## 2.3 世界台站数据（M4）

- `assets/data/world_stations.tsv`：25 条，UTF-8、`|` 分隔。
- 频率/时段/功率/发射地：HFCC B26 + freebird-sdr 实测；台名/节目虚构。
- 受扰台：参考 bwsl.wang 实时干扰标记，抽象为可选 `jam` 列（不复制真实台名/政治内容）。
- 噪声/衰落：见 `assets/data/README.md` 的校准说明。
- fmstream.org：仅作台名/语言/类型参考；不转播其网络流。

## 2.4 M5 本地内容工具

| 工具 | 用途 | 输出 |
|---|---|---|
| `tools/build_music.py` | 325 首本地音乐批量转 12 kHz PCM、响度归一、断点跳过 | `local_assets/audio/music/library/` |
| `tools/build_news.py` | 原创测试稿 → TTS → 12 kHz 公告 | `local_assets/audio/news/` |
| `tools/build_qso.py` | 双人 QSO 逐句 TTS、变调、拼接 | `local_assets/audio/ssb/` |
| `tools/validate_content.py` | manifest/时长/RMS/峰值校验 | 终端报告 |

本次本地演示：4 首音乐（126–356 s）、1 条新闻（39.1 s）、1 段 QSO（44.3 s），6 条 manifest，0 问题。运行时 `src/content.rs` 按台站选择内容；无本地 PCM 时回退合成音乐/语音。

```powershell
python tools/build_music.py --limit 4 --jobs 2
python tools/build_news.py
python tools/build_qso.py
python tools/validate_content.py
```

注意：TTS 输出、真实曲名和 PCM 均在 gitignored `local_assets/`；仓库与发行包不含。正式 4 个主力音色仍需 `design_voice`，动漫音色只用于彩蛋。
## 3. 新闻管线

### 3.1 真实广播（央广）

**已验证**：

- 列表页：`https://china.cnr.cn/news/yphf/`（GBK 编码，需转 UTF-8）。
- 文章页：`https://www.cnr.cn/china/news/yphf/YYYYMMDD/tYYYYMMDD_XXXX.shtml`。
- 音频：文章内 `<div class="HiRadioPlayer" data-url="https://mediastorage.cnr.cn/...m3u8?auth=...">`。
- 拉流：`ffmpeg -t 900 -i "<m3u8>" -ac 1 -ar 12000 -c:a pcm_s16le out.wav`（15 s 采样已验证）。

**每日流程**：

```
1. GET 列表页（GBK→UTF-8）→ 取最新一期的文章 URL
2. GET 文章页 → 正则提取 data-url（m3u8）
3. ffmpeg 拉流 900 s → 12 kHz PCM
4. 切片（按静音/片头）→ 生成新闻段落与时间轴
5. 生成题目（人工 20 条 / ASR 辅助）
6. 清理 14 天前的音频
```

**注意**：

- `auth` 参数可能过期；每次从文章页现取。
- 站点可能反爬/改版：失败重试 2 次 → 用昨日缓存 → 用 TTS 生成。
- 保留原始 m3u8 URL 与抓取时间，便于溯源。

### 3.2 RSS 文本（补充）

| 源 | 频道 | 状态（实测） |
|---|---|---|
| 中新网 | 即时/时政/国际/财经/体育/健康 | ✅ 各约 30 条 |
| IT之家 | 科技 | ✅ 60 条 |
| 天气 | wttr.in/Beijing?format=j1 | ✅ JSON |

**选稿 → 广播稿**（模板，无 LLM 依赖）：

```
【整点快讯】中新社消息，<标题>。<首段第一句>。以上是今天的<频道>新闻。
【国际观察】据中新网报道，<标题>。<摘要>。
【财经播报】<标题>。<摘要>。
【体育快讯】<标题>。
【天气】北京今天<天气>，气温<最低>到<最高>摄氏度，<风向><风力>。
```

> 后续可接本地/在线 LLM 做更自然的改写；首期用模板保证稳定、可测。

### 3.3 TTS 合成与拼接

- 每条新闻 60–120 字，分 1–3 句合成（每句 < 30 字，控制单次生成时长）。
- 播音员音色：从 6 个音色中选 1–2 个（偏稳重的），或后续 voice design 生成"新闻主播"。
- 句间 250–400 ms，段间 600–900 ms；片头/片尾用固定台标音频。
- 输出 12 kHz PCM，−18 LUFS。

### 3.4 题目生成

从稿件的 5W1H 抽取：

- 选择题：主体/地点/数字/原因，干扰项由其他新闻的同字段生成。
- 填空题：关键数字、地名、机构名。
- 听力题：播放片段后回答"这条新闻主要讲什么"。

---

## 4. TTS 管线（VoiceStudio MCP）

### 4.0 音色策略（公开版）

| 类别 | 音色 | 用途 | 是否进公开包 |
|---|---|---|---|
| 主力（自建） | 中年男操作员、女操作员、老年火腿、新闻主播 | SSB 通联、新闻、台标、广告 | ✅（音频由本项目生成） |
| 补充（自建） | 青年、儿童、带口音中文 | 特殊角色/地方台 | ✅ |
| 彩蛋（克隆） | 现有 6 个动漫音色 | 隐藏台、愚人节、成就彩蛋 | ⚠️ 仅本地；公开包不含 |

- 自建流程：`describe_voice` 预览属性 → `design_voice` 保存 → `generate_speech` 试听 3 句 → 通过后写入 `assets/data/voices.ron`（仅 ID/角色/描述，无音频）。
- 动漫音色只在本地彩蛋包启用；公开构建缺少彩蛋包时退化为文字/摩尔斯彩蛋。
- 所有 TTS 音频输出到 `local_assets/audio/`（gitignored），清单记录 `voice_id/text/duration/hash`。

### 4.1 接入方式

- MCP 端：`http://127.0.0.1:3900/mcp/`，stdio 代理 `python -m backend.mcp_shim`（venv Python）。
- 工具：`generate_speech`、`list_voices`、`check_health`、`transcribe` 等 9 个。
- 客户端：`tools/mcp_client.py`（已实现握手、超时、错误处理）。

```python
with VoiceStudioMCP() as mcp:
    mcp.call_tool("generate_speech", {
        "text": "CQ CQ CQ，这里是 BG1ABC，呼叫并等待。",
        "profile_id": "0d2cc566",
        "language": "Chinese",
        "format": "wav",
    })
```

### 4.2 已知限制（实测）

| 限制 | 现象 | 对策 |
|---|---|---|
| MCP 代理 300 s 读超时 | 首次加载模型/长句会断开 | 先预热模型；单句 < 30 字；长文本走直连 HTTP（300–1800 s） |
| 模型加载卡死 | `ModelLoadAbandoned`，后端需重启 | 启动后等 `/model/status` 为 `ready` 再调用 |
| CPU 推理慢 | 约 3–6× 实时（直连 7.4 s / 23 s；MCP 6.6 s / 39 s） | 离线批处理；`num_step=4–8`；夜间跑 |
| 音色偏二次元 | 6 个克隆音色是动漫角色 | 仅作彩蛋；主力用 `design_voice` 自建；后期加带宽/压缩/噪声 |
| `effect_preset` 默认 broadcast | 输出自带广播效果 | 需要干声时显式关闭/后处理 |

### 4.3 吞吐预算

以实测 **3–6× 实时**（直连 7.4 s 音频 / 23 s；MCP 6.6 s 音频 / 39 s）计：

| 内容 | 音频时长 | 生成时间 |
|---|---|---|
| 1 条 8 s 通联句 | 8 s | ~25–50 s |
| 1 个 5 min QSO（30 句） | 5 min | ~15–30 min |
| 30 个 QSO | 150 min | ~8–15 h |
| 每日新闻 10 条 × 90 s | 15 min | ~45–90 min |
| 台标/广告 30 条 × 10 s | 5 min | ~15–30 min |

> 建议：先做 6 个 QSO（每种音色 1 个）验证听感，再批量；批量任务夜间跑，失败重试 3 次。

### 4.4 文本规则

- 中文口语；呼号用字母读法（`BG1ABC` → "Bravo Golf One Alpha Bravo Charlie"），Q 简语保留英文。
- 数字：`59` 读"五九"；频率 `7.060` 读"七点零六零"；呼号中的数字逐位读。
- 避免多音字歧义；专有名词人工标注读音。
- 每句一个文件，文件名 = `qso_<script>_<line>.wav`，清单记录 speaker/text/duration/hash。

### 4.5 后处理

```bash
ffmpeg -i raw.wav -ac 1 -ar 12000 \
  -af "highpass=f=250,lowpass=f=2800,acompressor=threshold=-20dB:ratio=4:attack=3:release=80,loudnorm=I=-20:TP=-2" \
  -c:a pcm_s16le out.wav
```

- 250–2800 Hz：SSB 语音带宽；比广播窄，制造"无线电味"。
- 轻度压缩 + 限幅：模拟话筒/ALC。
- 可选：加 50 Hz 哼声、轻微削顶（角色化）。
- **不要**在素材里加噪声/衰落：这些由运行时 DSP 施加，保证可控与一致。

### 4.6 质量校验

- 时长：与文本字数比在 3.5–7 字/秒之外则告警。
- 静音/削顶：`ffmpeg silencedetect` / `astats`。
- 可懂度：抽样用 `transcribe` 回译，字符错误率 < 10%。
- 人工抽听：每批 10%。

---

## 5. SSB 通联剧本

### 5.1 角色与音色

| 角色 | 音色 ID | 设定 |
|---|---|---|
| 老手 | `0d2cc566`（刻晴） | 语速稳、常用 Q 简语 |
| 新手 | `90e53e90`（柯莱） | 略紧张、重复确认 |
| 女操作员 | `b03d6552`（纳西妲） | 清晰、简短 |
| 海岛台 | `f4d66277`（提纳里） | 背景风浪、信号弱 |
| 移动台 | `afd433a6`（莉奈娅） | 车载、QRM |
| 老年台 | `f2949fd0`（哥伦比娅） | 慢速、口音 |

> 后续用 `design_voice` 增加 2–3 个"中年男/女"音色，减少动漫感。

### 5.2 剧本结构

```ron
(
  id: "qso_40m_night_01",
  band: "40m",
  freq_hz: 7060000,
  mode: Lsb,
  time_window: (start: 12*60, end: 16*60),   // UTC
  speakers: [
    (call: "BG1ABC", name: "老王", qth: "北京", voice: "0d2cc566", role: Veteran),
    (call: "BH3XYZ", name: "小李", qth: "天津", voice: "90e53e90", role: Newcomer),
  ],
  lines: [
    (speaker: 0, text: "CQ CQ CQ，这里是 BG1ABC，Bravo Golf One Alpha Bravo Charlie，呼叫并等待。", gap_ms: 1200),
    (speaker: 1, text: "BG1ABC，这里是 BH3XYZ，Bravo Hotel Three X-ray Yankee Zulu，收到你的信号，五九。", gap_ms: 800),
    ...
  ],
  answers: (
    call: "BH3XYZ", name: "小李", qth: "天津", rst: "59", rig: "FT-891", antenna: "倒 V",
  ),
)
```

### 5.3 生成脚本

1. 从模板 + 池子（呼号/城市/设备/天线/天气/年龄）生成 30+ 变体。
2. 逐句 TTS（缓存：文本+音色+参数哈希）。
3. 后处理为 12 kHz PCM。
4. 校验：每句时长、静音、缺失；答案字段与文本一致。
5. 运行时按 `lines` 时间轴播放，插入 PTT 间隙、噪声、衰落。

### 5.4 运行时拼接

- DSP 线程维护 `QsoCursor`：当前句、播放位置、下一句间隔。
- 每句独立施加衰落（同一台站在一句内衰落连续）。
- 10% 概率对方"插话"（doubling）：两句重叠 0.2–1 s，制造真实抢答。
- 静噪：句间底噪，PTT 释放时的"噗"声可选。

---

## 6. CW 与数字信号

### 6.1 CW

- 文本 → 摩尔斯（ITU 表）→ 定时包络。
- 参数：WPM 5–30、Farnsworth 5–15、tone 400–900 Hz、jitter ±5 ms、chirp 20–80 Hz。
- 报文：`CQ CQ DE <CALL> K`、`RST 599`、`QTH <CITY>`、`WX <...>`、`73 SK`。
- 抄收题：呼号、RST、QTH、关键词。

### 6.2 数字

| 信号 | 生成 | 内容 |
|---|---|---|
| 数字电台 | 数字组文本 → TTS（慢速、逐位） | 5 位组 × 10–20 组 |
| 授时台 | 秒脉冲 + 语音报时 | UTC、呼号 |
| RTTY | Baudot 编码 → FSK | 气象/新闻 |
| PSK31 | 文本 → BPSK | 简短通联 |
| FT8 | 呼号/网格 → 8-FSK 帧 | 伪解码 |
| DRM | OFDM 噪声 + 台名 | 台名 |

---

## 7. 校验与 QA

### 7.1 自动校验

```bash
python tools/validate_assets.py
```

- 清单与文件一一对应；无孤立文件。
- 时长误差 < 1 s；采样率/声道正确。
- 响度 −20…−16 LUFS；峰值 < −1 dBFS；静音段 < 5%。
- 文本/答案非空；呼号格式合法（`^[A-Z]{1,2}[0-9][A-Z]{1,4}$`）。
- 哈希去重；失败重试清单。

### 7.2 人工抽听

- 每批 10% 抽听：可懂度、自然度、口音、Q 简语读法。
- 重点：呼号字母读法、数字、地名。
- 记录问题 → 修正文本/音色 → 仅重生成受影响句。

### 7.3 版权清单

| 素材 | 来源 | 许可/状态 | 仓库 | 发行包 |
|---|---|---|---|---|
| 音乐 325 首 | 用户本地 | 未知/仅本地 | ❌ | ❌ |
| 央广新闻音频 | 央广网 | 版权内容，仅本地 | ❌ | ❌ |
| RSS 新闻文本 | 中新网/IT之家 | 仅本地改写使用 | ❌ | ❌ |
| 自建 TTS 音频 | 本项目生成 | 本项目所有（待许可确认） | ❌（音频）/ ✅（文本脚本） | ⚠️ 见 §7.4 |
| 动漫克隆音色 | 本地 VoiceStudio | 音色权利不明 | ❌ | ❌（仅本地彩蛋） |
| 2D 场景/UI 美术 | 作者手绘 | 原创 Apache-2.0；到位前程序化占位 | ✅ | ✅ |
| 字体 | Noto Sans SC（OFL）等 | OFL | ✅（附许可） | ✅ |
| 程序合成（CW/数字/噪声） | 本项目 | 自有 | ✅ | ✅ |

### 7.4 仓库守卫与公开版检查

```bash
# 禁止版权媒体/大文件/本机路径进入 git
python tools/check_repo_assets.py --strict

# 文档相对链接与绝对路径检查
python tools/check_docs_links.py
```

- 允许清单：`assets/sfx/` 下的原创 UI 音效（< 2 MB/个，登记来源）。
- 发行包解包后再跑一次 `--strict`；`local_assets/` 不得出现在 zip 中。
- 公开版若缺少本地素材，必须仍可玩（程序合成内容），由 CI 的 smoke test 覆盖。

---

## 8. 命令速查

```bash
# 音乐批处理（4 并行、断点续跑）
python tools/preprocess_music.py --jobs 4 --resume

# 抓取今日央广新闻
python tools/fetch_news.py --source cnr --days 1

# 抓取 RSS 并生成广播稿
python tools/fetch_news.py --source rss --count 10

# 批量 TTS（夜间）
python tools/gen_voice.py --script assets/data/qso_scripts.ron --jobs 1 --retry 3

# 校验
python tools/validate_assets.py --strict
```







