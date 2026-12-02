# 验证证据（可公开）

本目录只保存**不含版权内容**的证据。音频样本（央广新闻、TTS）属于本地测试资产，不随仓库分发。

| 文件 | 说明 |
|---|---|
| `bevy_probe_ui.png` | Bevy 0.20.1 + bevy_egui 窗口截图：中文标题、动态噪声纹理、egui 面板；DX12 后端，Intel Arc A750 |
| `solar_sample.xml` | hamqsl/N0NBH 太阳能数据快照（SFI 108 / A3 / K2 / SSN 80） |

本地复现音频证据：

```powershell
python tools/probe_content.py      # 音乐/新闻源
python tools/verify_tts.py         # 生成 TTS 到 assets/test_tts/（gitignored）
ffmpeg -t 15 -i "<cnr-m3u8>" ...   # 央广采样到 assets/test_news/（gitignored）
```

> 时间：2026-12-03。音频版权归原权利人，仅本地验证使用。
