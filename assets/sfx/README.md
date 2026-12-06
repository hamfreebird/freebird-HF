# SFX

| 文件 | 用途 | 来源 | 许可 |
|---|---|---|---|
| `cat_meow_cc0.mp3` | 猫叫原始下载 | [Freesound: cat meow short by skymary](https://freesound.org/people/skymary/sounds/412017/) | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) |
| `cat_meow_12k.pcm` | 12 kHz mono f32le，供游戏 SFX 通道加载 | 由上述 mp3 用 ffmpeg 转换 | CC0 1.0 |

- 原始音色 1.75 s、44.1 kHz、mono。
- 转换命令：`ffmpeg -i cat_meow_cc0.mp3 -ac 1 -ar 12000 -f f32le cat_meow_12k.pcm`
- 文件低于 2 MB，允许作为公开仓库的 CC0 音效；`tools/check_repo_assets.py` 的允许前缀是 `assets/sfx/`。
