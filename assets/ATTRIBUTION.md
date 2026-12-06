# 素材署名

本项目代码与原创美术采用 **Apache-2.0**。

| 文件 | 作者 | 许可 | 说明 |
|---|---|---|---|
| `assets/images/windows.png` | Freebird HF 项目作者（手绘） | Apache-2.0 | 备用窗户/八木天线插画（当前房间不显示） |
| `assets/images/room_base.png` | FLUX.3 Image Klein 本地生成，项目作者筛选/裁切 | FLUX Kommunity License（Output）；项目内 Apache-2.0 | 4:1 房间背景；AI 生成，详见下方说明 |
| `assets/sfx/cat_meow_cc0.mp3` / `cat_meow_12k.pcm` | skymary（Freesound 412017） | CC0 1.0 | 猫叫 UI 音效；原始 mp3 + 12 kHz PCM |

第三方素材必须兼容 Apache-2.0 并在此登记；仓库不接受来源不明、需要署名但未署名或禁止商用的素材。

## AI 生成图说明

`assets/images/room_base.png` 由本机 FLUX.3 Image Klein（Black Forest Labs）生成，提示词与种子见 `assets/images/README.md` 和 `tools/generate_room_art.py`。它是模型的 **Output**，不是模型权重/衍生模型；Black Forest Labs 不对 Output 主张所有权。该图在游戏中作为 AI 生成素材使用，已按 FLUX Kommunity License 的要求标注为 AI 生成。

模型许可：<https://huggingface.co/black-forest-labs/flux-3-image-klein/blob/main/LICENSE.md>

本项目不分发 FLUX 权重；生成工具位于仓库外，仅在本机使用。


