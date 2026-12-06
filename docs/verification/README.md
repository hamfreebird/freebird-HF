# 验证证据（可公开）

本目录只保存**不含版权内容**的证据。音频样本（央广新闻、TTS）属于本地测试资产，不随仓库分发。

| 文件 | 说明 |
|---|---|
| `m1_receiver.png` | M1 实机截图：96 kHz 噪声频谱/瀑布、调试载波、S 表、VFO、中文控制面板（Intel Arc A750 / DX12） |
| `m1_soak.png` | M1 30 分钟 soak 结束截图：欠载 0、363,549 个 DSP 块、音频电平正常 |
| `m2_music_station.png` | M2 AM 音乐台截图：6.030 MHz 台站、曲目、程序化占位房间、频谱/瀑布 |
| `m2b_ssb.png` | M2b LSB 语音台：7.060 MHz、BG1ABC 测试通联、SSB 边带与 S 表 |
| `m2b_cw.png` | M2b CW 信标：7.030 MHz、CQ DE BG1ABC K、500 Hz 窄带 |
| `m3_panel.png` | M3 面板：自动量程频谱、S 表、瀑布时间刻度、记忆频道（1600×900） |
| `m3_settings.png` | M3 设置面板：瀑布速度/对比度、UI 缩放、高对比 |
| `m3_1280.png` | M3 在 1280×720 下的布局验证 |
| `m4_world.png` | M4 世界窗口：8 个在播台、UTC/SFI/Kp、SNR/功率/距离、实测底噪 |
| `m4_jammed.png` | M4 受扰台：6125 kHz 橙色标记、SNR 下降、蜂鸣/差拍 |
| `m5_content.png` | M5 内容：音乐台曲名、新闻公告、世界窗口节目 |
| `m5_qso.png` | M5 SSB QSO：7060 kHz LSB、BG1ABC × BY4RSA |
| `m6_tutorial.png` | M6 新手教程：首次运行 5 步引导 |
| `m6_identify.png` | M6 识别面板：未知信号、类型选择、提示系数 |
| `m6_log.png` | M6 日志本：识别后的台名/节目/SNR/国家 |
| `m6_tasks.png` | M6 委托与成长：任务进度、难度、已解锁波段 |
| `m6_1280.png` | M6 1280×720：隐藏身份世界列表与锁定波段 |
| `m35_room.png` | M3.5 房间：AI 水彩底图、左侧桌/收音机/猫、右侧 15 格 QSL 卡墙（含 4 条测试日志） |
| `m65_menu.png` | M6.5 主菜单：天线电路图标、开始/继续/读档/设置/退出 |
| `m65_playing.png` | M6.5 主页面：棕色任务框、放大时钟、可翻页 QSL 墙 |
| `m65_pause.png` | M6.5 暂停菜单：继续/创建存档/读取存档/设置/退出主菜单 |
| `m65_qsl.png` | M6.5 嵌入 QSL 申请页：类型标签、日志选择、在途列表 |
| `m65_world.png` | M6.5 程序化世界：3600 事件、每波段 240/日 |
| `m65_qsl_wall.png` | M6.5 QSL 墙：到货卡、棕色任务框、页码 |
| `m65_qsl_detail.png` | M6.5 QSL 详情：纸质卡面、日期/UTC/节目/SNR/卡号/印章 |
| `m65_qsl_application.png` | M6.5 QSL 申请页：日志列表 + 申请表正面预览 + SINPO/RST/路由字段 |
| `m65_world_date.png` | M6.5 世界页：31 天日期、今日 P3 authored、每波段 24h 计数 |
| `m65_date_wall.png` | M6.5 日期维度 QSL 墙：卡面日期、卡号、BC/QSO 色条与邮戳 |
| `m65_cat.png` | M6.5 猫点击（CC0 音效通道） |
| `bevy_probe_ui.png` | Bevy 0.20.1 + bevy_egui 环境探针（中文 + 动态纹理） |
| `solar_sample.xml` | hamqsl/N0NBH 太阳能数据快照（SFI 108 / A3 / K2 / SSN 80） |

本地复现音频证据：

```powershell
python tools/probe_content.py      # 音乐/新闻源
python tools/verify_tts.py         # 生成 TTS 到 assets/test_tts/（gitignored）
ffmpeg -t 15 -i "<cnr-m3u8>" ...   # 央广采样到 assets/test_news/（gitignored）
```

> 时间：2026-12-03。音频版权归原权利人，仅本地验证使用。








