# 项目状态 · 2026-12-03（M1 完成）

## 已确认决策

| 项 | 决策 |
|---|---|
| 名称 | `Freebird HF`，仓库/二进制 `freebird-hf` |
| 许可 | **Apache-2.0**（代码 + 原创美术） |
| 仓库 | GitHub **保持 Private**；游戏经自建下载页发行 |
| 价格 | **免费** |
| 语言 | 首发**中文**，英文后续 |
| 美术 | **手绘扁平**插画（2D 房间/窗外） |
| 时间 | 跟随真实 UTC，保留调试/休闲时间加速 |
| 音色 | 4 个自建主力 + 6 个动漫音色仅彩蛋 |
| 难度 | 默认标准（有提示，按系数计分） |
| 素材 | 仓库/发行包零版权素材；本地素材仅测试 |

## M1 · 可运行的"空接收机" ✅

### 实现

- Bevy 0.20.1 + bevy_egui + cpal + rustfft，DX12，1600×900。
- 96 kHz 复噪声 IQ + 6.0315 MHz 调试载波（`--debug-tone`）。
- 频道 FIR（129 抽头）+ 8× 抽取 + AM/USB/LSB/CW 简化解调 + 4 阶音频低通 + AGC。
- cpal 48 kHz / 2ch；SPSC 环形缓冲；DSP 预热后启动音频。
- 4096 点 FFT / Blackman-Harris / 1024 桶频谱 / 1024×512 瀑布（新行在顶部，历史向下滚动）。
- egui：VFO、步进、波段、模式、带宽、AGC、RF 增益、音量、S 表、音频电平。
- 键盘：←/→ 调谐、↑/↓ 大步进、B 波段、M 模式、F 带宽、A AGC、+/- 音量、F12 性能。
- 中文字体回退（simhei / Deng / msyh）。
- 6 个单元测试：FIR DC 增益、biquad 稳定性、FFT 峰值、重采样、快照、AM 全链路。

### 验收结果

| 项目 | 结果 |
|---|---|
| 30 分钟 soak | **欠载 0**，363,549 个 DSP 块，峰值 0.12，音频 −27.6 dBFS |
| 启动 | 约 1 s 建窗（< 8 s 目标） |
| DSP 块耗时 | 71–91 µs / 5 ms 块 |
| FFT | 23–24 µs / 帧 |
| 音频 | 48 kHz / 2ch / f32，“耳机”设备 |
| S 表 | S4 / −105 dBm（底噪） |
| 频谱/瀑布 | 正常；调试载波在 +1.5 kHz 可见 |
| 单元测试 | 6/6 |
| fmt / clippy | 通过（`-D warnings`） |
| cargo audit / deny | 通过（ttf-parser 未维护仅 warning） |
| CI | ✅ [run 46954920177](https://github.com/hamfreebird/freebird-HF/actions/runs/46954920177)（fmt/clippy/test/audit/repo-guard/release build 全绿） |

证据：[`m1_receiver.png`](verification/m1_receiver.png)、[`m1_soak.png`](verification/m1_soak.png)。

## 下一轮（M2）

1. AM 包络/同步检波、SSB 乘积检波、CW 拍频与键控波形。
2. 真实 AGC 曲线、S 表标定、滤波器形状因子。
3. 第一个可听的台站（调试信号 → 音乐/新闻内容）。
4. UI：频谱自动量程、瀑布时间刻度、S 表刻度、FPS 显示。

## 风险雷达

| 风险 | 等级 | 备注 |
|---|---|---|
| CI 首次构建 42 分钟 | 中 | 缓存后加快；私有仓库约 47 次/月 |
| 无 GPU 的 CI | 中 | 只编译/单测；运行验证在本地 |
| 自建音色未试产 | 中 | M5 先做 4 个试听 |
| 2D 美术产能 | 中 | M3.5 先占位后替换 |
| 版权素材误入 | 低 | CI 守卫 + 打包硬检查 |
