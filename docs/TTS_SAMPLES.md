# TTS 样音报告（P3）

| 项目 | 内容 |
|---|---|
| 日期 | 2026-12-06 |
| 服务 | FreeBird OmniVoice，TTS 8083，`ensure("tts")` = started |
| 音色 | 首个可用音色，id `90e53e90`（Auto） |
| 输出 | 24 kHz / mono / 16-bit WAV |
| 目录 | `local_assets/audio/tts_samples/`（本地层，gitignored） |
| 样音数 | 8 条（中 2、英 2、日 2、俄 2） |

## 1. 样音清单

| 文件 | 语言 | 文本 | 时长 | 采样率 | SHA-256 前 16 位 |
|---|---|---|---:|---|---|
| `zh_01.wav` | 中文 | 这里是东华之声，您现在收听的是七二一五千赫，四九米波段。 | 5.60 s | 24 kHz | `708d988dc4281b28` |
| `zh_02.wav` | 中文 | 今天是二零二六年三月十二日，星期四，零六零零 UTC。 | 4.76 s | 24 kHz | `7fe972d1dc279b50` |
| `en_01.wav` | 英语 | This is the IBC World Service. You are listening on seven two one zero kilohertz. | 5.04 s | 24 kHz | `84956f24df5b4773` |
| `en_02.wav` | 英语 | It is twelve o'clock UTC on Wednesday, the eighteenth of March, twenty twenty-six. | 5.12 s | 24 kHz | `d28f370f8fcc00f6` |
| `ja_01.wav` | 日语 | こちらは JBA ワールドです。周波数は六一二十キロヘルツです。 | 4.73 s | 24 kHz | `441000470659c26b` |
| `ja_02.wav` | 日语 | 二零二六年三月八日、日曜日、零九零零 UTC です。 | 4.24 s | 24 kHz | `042d22b186a240ca` |
| `ru_01.wav` | 俄语 | Это Радио Белокаменска. Вы слушаете 5940 килогерц. | 4.00 s | 24 kHz | `59f1c9643337250e` |
| `ru_02.wav` | 俄语 | Двадцать пятое марта две тысячи двадцать шестого года, тринадцать часов UTC. | 4.92 s | 24 kHz | `a8bae5aac7c25e07` |

## 2. 结论

- 中文、英语、日语、俄语四语样音均生成成功。
- **俄语可用**：SDK 文档只列 chinese/english/japanese，但 `language="ru"` 在本次服务上成功返回；仍需更多俄语文本验证稳定性。
- 时长与文本长度大致匹配；没有出现空文件或异常采样率。
- 音色为首个可用 profile（Auto），**是否适合新闻播报尚未评估**；正式批次应选稳重音色或 `design_voice`。

## 3. 未完成

- [ ] 主观试听：8 条样音尚未由人类听众评分（可懂度、数字、专名、语气）。
- [ ] 响度归一：当前未做 −18 LUFS。
- [ ] 12 kHz 重采样：游戏管线要求 12 kHz mono PCM。
- [ ] 句间停顿：未测 250–400 ms 拼接效果。
- [ ] 俄语稳定性：只测了 2 条，需要 20 条以上回归。

## 4. 建议管线

```bash
ffmpeg -i raw.wav -ac 1 -ar 12000 \
  -af "highpass=f=90,lowpass=f=4800,acompressor=threshold=-18dB:ratio=3:attack=5:release=120,loudnorm=I=-18:TP=-3" \
  -c:a pcm_s16le out.pcm
```

- 先在 `local_assets/audio/tts_samples/` 保留原始 24 kHz WAV。
- 再输出 12 kHz PCM 到 `local_assets/audio/scripts/`。
- 每批抽听 10%；重点：频率、数字、人名、地名、货币代码。
