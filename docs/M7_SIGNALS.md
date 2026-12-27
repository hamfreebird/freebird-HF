# M7 · 信号多样性（实现说明）

状态：**已实现（2026-12-28）** · 对应 [`ROADMAP.md`](ROADMAP.md) §M7 的 10 项任务与 3 条验收。

## 1. 信号总表

所有新信号都是**程序化合成**（零外部音频素材、零版权素材），台名/呼号/地名/机场代码均为架空原创。

| 信号 | 频率 | 模式 | `signal_type` | 合成模块 | 不看 UI 的可辨识特征 |
|---|---|---|---|---|---|
| 雾湾之声音乐台 | 7002.5 kHz | AM | `broadcast` | `station::special::AmMusic` | 载波 + 对称边带，合成和弦循环与播音，语速正常 |
| 雾湾数字电台 | 7006.5 kHz | AM | `numbers` | `station::digital::NumbersStation` | 整点报头（呼号 ×3 + 提示音）后逐位读 5 位数字组，单一女声/男声，无节目音乐 |
| 压制干扰源（噪声） | 7010.5 kHz | AM | `jammer` | `station::jammer::Jammer` | 约 ±6 kHz 宽带噪声，持续强、无信息 |
| 雾湾气象广播 | 7014.5 kHz | AM | `weather` | `station::weather::WeatherStation` | 慢速反复播报海区预报（中文：海区/风力/浪高/能见度） |
| 雾湾 VOLMET | 7018.5 kHz | AM | `volmet` | `station::weather::WeatherStation` | 英文快速机场天气码：4 字机场代码 + VIS/RVR/QNH |
| 雾湾 RTTY 台 | 7022.5 kHz | USB | `rtty` | `station::rtty::RttyStation` | 170 Hz 频移、45.45 Bd 双音 FSK（调谐比台频低 1 kHz，音频 1085/915 Hz） |
| 雾湾 OTH 雷达 | 7040.5 kHz | AM | `radar` | `station::radar::OthRadar` | 瀑布上周期性斜线扫频（15–40 kHz/s，扫宽 20–40 kHz，间隙静默） |
| 压制干扰源（音乐） | 7044.5 kHz | AM | `jammer` | `station::jammer::Jammer` | 2.2 kHz 附近音阶旋律 + 2–3 次谐波，离散强峰 |
| 压制干扰源（扫频） | 7048.5 kHz | AM | `jammer` | `station::jammer::Jammer` | 窄带单音在 ±4–8 kHz 以 1–3 Hz 周期往复扫动 |
| 契约授时台 | 10000.0 kHz | AM | `time` | `station::time::TimeStation` | 标准频率连续载波 + 每秒 10 ms 的 1 kHz 短脉冲 + 整分 300 ms 长脉冲 + 语音报时 |
| 雾湾 CB 台 | 27065.0 kHz | FM | `fm` | `station::fm::FmStation` | 恒定包络 FM，突发语音 + roger beep + 静噪尾音（27 MHz CB） |
| 雾湾 10m 中继 | 29600.0 kHz | FM | `fm` | `station::fm::FmStation` | 恒定包络 FM，突发语音 + roger beep + 静噪尾音（10m 中继） |

另有固定台：CW 信标 7.030 MHz（`station::cw::CwStation`，手键抖动 ±5–12% + 按下瞬间负 chirp 20–80 Hz + 慢 QSB 0.05–0.2 Hz + 5 ms 键控包络）与 SSB 通联 7.060 MHz（`station::ssb::SsbStation`）。

### 同屏 9 种形态（验收 1）

调谐到 **7040 kHz**（96 kHz 带宽视图覆盖 6992–7088 kHz）时同时可见：

`broadcast`（7002.5）· `numbers`（7006.5）· `jammer`（7010.5）· `weather`（7014.5）· `volmet`（7018.5）· `rtty`（7022.5）· `cw`（7030）· `radar`（7040.5 扫频横跨 7020–7060）· `ssb`（7060）

共 **9 种信号形态**（≥ 8）。特殊台站全天在播，任意 UTC 分钟成立；测试 `world::tests::m7_cluster_shows_eight_distinct_forms_in_one_window` 断言该窗口内种类数 ≥ 8 且 9 种 id 全部命中。世界全部 11 种 `signal_type` 由 `m7_world_covers_all_signal_types` 覆盖。

## 2. 逐项实现（对照 ROADMAP §M7）

1. **CW 完整化** — `src/station/cw.rs`
   - 手键抖动：点/划与间隔长度 ±5–12% 确定性抖动；chirp：按下瞬间 −20…−80 Hz 频偏（τ = 10–20 ms 衰减，累积进载波相位）；QSB：0.05–0.2 Hz、30–50% 深度慢衰落；报文 4 套模板（14–22 WPM，ASCII，重复播发）。
   - 解码器 `decode_cw(samples, sample_rate) -> String`：平方律包络 → 180 Hz 平滑 → 自适应门限 → 游程分类 → 查表；对抖动/chirp/QSB 仍可解出 ≥ 90% 字符（实际探针 16 个 seed × 4 模板 100%）。
2. **数字电台** — `src/station/digital.rs`：整点报头、5 位数字组（10–14 组/小时，由 seed+小时确定）、男声（105–125 Hz）/女声（185–215 Hz）程序化语音、AM 调制、`groups()/voice()`。
3. **授时台** — `src/station/time.rs`：10 MHz 载波、每秒 10 ms 脉冲、整分 300 ms 长脉冲、每 10 秒语音报时 `UTC HH MM`；`key_facts` 给出当前 UTC。
4. **OTH 雷达** — `src/station/radar.rs`：线性 chirp 扫频 15–40 kHz/s、扫宽 20–40 kHz、周期 = 扫描 + 2–5 s 静默；`sweep_rate_hz_per_s()/sweep_span_hz()/period_secs()`。
5. **Jammer** — `src/station/jammer.rs`：`JammerKind::{Noise, Music, Sweep}`，三类频谱可区分（噪声平坦宽带 / 音乐离散谐波峰 / 扫频窄带周期移频）。
6. **RTTY** — `src/station/rtty.rs`：连续相位 FSK 45.45 Bd、±85 Hz 频移、Baudot ITA2 编解码（`baudot_encode/decode_baudot`）与音频解码器 `decode_rtty_audio(samples, sample_rate, mark_hz, space_hz)`（双频相关器 + 位同步，合成音频解出 ≥ 90%）。
7. **FM/CB** — `src/station/fm.rs` + `Mode::Fm`（`src/radio.rs`、`src/dsp/receiver.rs`）
   - 新增 `Mode::Fm`：带宽 5/8/12 kHz，`MODE_UNLOCKS` 需 35 张已到货 QSL（与 10m 波段同步）；接收机用正交鉴频 `arg(z·conj(z_prev))`，按 5 kHz 峰值频偏归一化，3 kHz 低通。
   - FM 电台：直接调频恒定包络，语音突发 2–5 s + 1 kHz roger beep + 静噪尾音，频偏 3–5 kHz；10m 中继（29.600 MHz）与 27 MHz CB（27.065 MHz）。
8. **气象/VOLMET** — `src/station/weather.rs`：`WeatherKind::{Marine, Volmet}` + 中/英语言；海区预报与机场天气码模板由 seed+小时+十分钟桶确定性生成；程序化音节语音（中文慢、英文居中、VOLMET 更快更紧凑），AM 调制；`transcript()/key_facts()` 一致。
9. **干扰全集** — `src/dsp/impairments.rs`，接入 `src/dsp/mod.rs` DSP 线程（`Impairments::apply`，强音列表来自 `World::strong_tones`）
   - 镜像：I/Q 不平衡叠加 `10^(-28/20)·conj(z)`（默认抑制 28 dB），镜像位置与 VFO 对称、调谐时反向移动。
   - 互调：强音两两三阶产物 `2f1−f2`、`2f2−f1`（三音另有 `f1+f2−f3`），三阶相对截点 18 dB。
   - 邻道：偏移 5–15 kHz 的强音产生 AM 溅射边带，相对幅度 0.04。
   - 脉冲：泊松到达 0.4 次/秒、τ 0.5–2 ms 指数衰减复脉冲，幅度 0.8。
   - `ImpairmentConfig::default()` 开启以上默认值；全部为 0/∞ 时 `apply` 不改 IQ。
10. **识别题库扩展** — `src/identify.rs`（纯 std）+ `src/game.rs` 复用 `SignalKind` + `src/ui/` 识别窗/识别页
    - `SignalKind` 扩为 11 种 + `Unknown`：广播、SSB 通联、CW、数字电台、授时台、RTTY、气象广播、VOLMET、OTH 雷达、干扰、FM·CB。
    - `clue(signal_type, jammed)` 为每种信号给出**互不相同**的特征文案（与上表实现特征一致）；`mode_factor`：广播 1.0 / SSB 1.3 / CW 1.6 / 数据类 2.0 / 雷达 1.8 / 干扰 1.2 / FM 1.4。
    - QSL 归类：广播类 `Broadcast|Weather|Volmet`，通联类 `Ssb|Cw|Rtty`（数字/授时/雷达/干扰/FM 不可申请 QSL）。
    - 静态题库 `question_bank()` 16 题覆盖全部 11 种信号（4 选项不重复，答案唯一）；抄收题 `quiz_from_facts(kind, facts)` 由台站 `key_facts` 生成，答案必在选项中。识别页新增「识别题库练习」（可作答/显示答案/下一题）；开启提示时识别窗与识别页显示「可抄收事实」与「抄收题」。

## 3. 验收对照

| 验收项 | 证据（测试） |
|---|---|
| 瀑布上同时可见 ≥ 8 种形态 | `world::tests::m7_cluster_shows_eight_distinct_forms_in_one_window`（7040 kHz 窗口 9 种）；`m7_world_covers_all_signal_types`（11 种全有） |
| 每种信号有唯一可辨识特征（不看 UI 也能分辨 ≥ 6 种） | `identify::tests`：11 种 `clue` 互不相同、`question_bank` 覆盖 11 种；各合成模块频谱/瞬时频率/包络特征测试：`station::radar`（线性扫频斜率）、`station::time`（1 s 脉冲周期 + 1 kHz 音 + 整分长脉冲）、`station::rtty`（170 Hz/45.45 Bd 解码）、`station::digital`（男女声基频分离）、`station::jammer`（三类频谱差异）、`station::weather`（模板块与语言差异）、`station::fm`（恒定包络 + 鉴频还原）、`station::cw`（chirp/jitter/QSB + 解码）、`dsp::impairments`（镜像/互调/邻道/脉冲） |
| 识别题答案与信号特征一致 | `identify::tests`：题库 16 题答案映射正确、答案在选项内；`world::tests::m7_specials_render_audio_and_expose_facts`：每个特殊台 `key_facts` → `quiz_from_facts` 答案在选项内且 kind 一致；`game::tests::m7_signal_kinds_identify_and_qsl_mapping` |

本地验收命令（2026-12-28）：

```text
cargo test --all-features --all-targets --locked      # 112 passed, 0 failed
cargo clippy --all-targets --all-features --locked -- -D warnings   # clean
cargo fmt --all -- --check                             # clean
python tools/check_docs_links.py                      # OK
python tools/check_repo_assets.py --strict            # OK
```

## 4. 手动演示

- 调谐 **7040 kHz**：瀑布上同屏可见斜线扫频（雷达）、宽带噪声/音乐/扫频三团干扰、数字台报头与数字组、气象与 VOLMET 英语/中文语音、RTTY 双音、CW 信标、SSB 通联、AM 音乐。
- RTTY：台频 7022.5 kHz，选 USB 后将 VFO 调到 **7021.5 kHz**（低 1 kHz），500 Hz 以上带宽可听到 915/1085 Hz 双音；`decode_rtty_audio` 可用相同音频解出报文。
- 授时台：调谐 **10000 kHz** AM；可听到每秒短脉冲、整分长脉冲与 10 秒一次语音报时。
- FM/CB：解锁 FM 模式（35 张已到货 QSL）后，10m 波段 **29600 kHz** 为 10m 中继，**27065 kHz** 为 27 MHz CB（均用 FM、8 kHz 带宽）。
- 识别页（I）与主界面识别窗：11 个类型按钮、特征线索、题库练习与抄收事实。

## 5. 已知边界与后续

- CW / RTTY 解码器是库级 API 并已被测试覆盖，尚未接入实时音频线程做「实时解码字幕」；后续可把 `decode_cw` / `decode_rtty_audio` 挂到 `audio12` 上并在识别页显示。
- 语音（数字台、授时台、气象、VOLMET、FM）为程序化音节合成，不依赖外部 TTS 素材；语种音色与自然度受公共构建零版权约束。
- 特殊台站（10 MHz 授时、27 MHz CB、29.6 MHz 中继及 40m 集群）不属于既有 15 个波段列表，不参与波段 QSL 解锁校验，全天在播。
- 干扰模型默认开启（镜像 28 dB、脉冲 0.4 次/秒、互调 18 dB、邻道 0.04）；如需纯净对比，可在 `src/dsp/mod.rs` 调整 `ImpairmentConfig` 字段（0 或 `f32::INFINITY` 关闭）。

## 6. 新增/改动文件

- 新增：`src/identify.rs`、`src/station/{digital,time,radar,jammer,rtty,weather,fm,special}.rs`、`src/dsp/impairments.rs`、`docs/M7_SIGNALS.md`
- 改动：`src/station.rs`、`src/station/cw.rs`、`src/station/ssb.rs`、`src/world.rs`、`src/radio.rs`、`src/dsp/receiver.rs`、`src/dsp/mod.rs`、`src/game.rs`、`src/ui/mod.rs`、`src/ui/screens.rs`、`src/main.rs`、`docs/ROADMAP.md`、`docs/STATUS.md`