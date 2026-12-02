# assets 目录说明

本仓库的 `assets/` 只提交**可公开**内容。

## 会提交

```
assets/data/     台站、节目、剧本、题库、清单（纯文本 RON）
assets/art/      原创 2D 场景/UI 美术（或 CC0/CC BY，需登记）
assets/sfx/      原创/CC0 UI 音效（单文件 < 2 MB）
assets/*.txt     配置模板与来源说明（mcp / news_sources / audio）
```

## 不会提交（`.gitignore`）

```
assets/musics/   用户本地音乐（仅本地测试）
assets/audio/    预处理音频（构建产物）
assets/raw/      抓取原始文件
local_assets/    新闻、TTS、克隆音色、彩蛋包
```

CI 的 `tools/check_repo_assets.py` 会阻止媒体文件、超大文件和本机绝对路径进入 git。

## 本地素材如何生成

见 [`docs/CONTENT_PIPELINE.md`](../docs/CONTENT_PIPELINE.md)。游戏启动时扫描 `local_assets/`；不存在则使用程序合成内容，仍可游玩。
