# 项目状态 · 2026-12-03（M0.5）

## 本轮完成

- [x] 决策落地：名称 **Freebird HF**；2D 房间/窗外场景；`design_voice` 自建主力音色（动漫仅彩蛋）；默认**标准（有提示）**难度；**公开发行、仓库不含版权素材**。
- [x] 设计更新：[`DESIGN.md`](DESIGN.md)（§5.4/5.5 计分与难度、§6.4 音色、§6.9 素材分层、§7.0 2D 场景、§8.9 发布、§11 决策）。
- [x] 路线图更新：[`ROADMAP.md`](ROADMAP.md)（M0.5、M3.5、M5 音色、M8 公开出版）。
- [x] 内容管线更新：[`CONTENT_PIPELINE.md`](CONTENT_PIPELINE.md)（local_assets 分层、自建音色、仓库守卫）。
- [x] CI 流水线：[`CI.md`](CI.md)、`.github/workflows/ci.yml`、`release.yml`、Dependabot、`deny.toml`、`rust-toolchain.toml`。
- [x] 仓库守卫：`tools/check_repo_assets.py`、`tools/check_docs_links.py`。
- [x] 公开仓库清理：移除文档中的版权音频；完整音乐清单改为本地；路径脱敏。
- [x] 首次提交并推送 `origin/main`：
  - `da65b57` docs: 设计/素材边界
  - `42ba240` ci: 流水线/守卫/工具链
  - `caf22e3` ci: checkout v6（SHA-256 仓库修复）
- [x] CI 全绿：[run 46941343996](https://github.com/hamfreebird/freebird-HF/actions/runs/46941343996)（fmt/clippy/test/build/audit/repo-guard 全部通过）。

## 已确认决策

| 项 | 决策 |
|---|---|
| 名称 | `Freebird HF`，仓库/二进制 `freebird-hf` |
| 视角 | 电台面板 + 2D 房间/窗外场景，不做 3D 走动 |
| 音色 | 4 个自建主力 + 6 个动漫音色仅彩蛋 |
| 难度 | 默认标准（提示按系数计分） |
| 发行 | 公开发行；仓库/发行包不含版权素材；本地素材仅测试 |
| CI | GitHub Actions，每次提交推送并跑检查；tag 发布 |

## 工具验证（M0 结论，仍有效）

| 项 | 结果 |
|---|---|
| Bevy 0.20.1 / Rust 1.99.1 | ✅ 610 依赖编译；DX12 运行 0 错误 |
| cpal | ✅ 默认设备“耳机”，F32/48k/2ch，开流成功 |
| 中文/纹理 | ✅ simhei 注入 egui；256×256 动态纹理 |
| 音乐 | ✅ 325/325 可解码，22.5 h，2.95 GiB（本地） |
| 央广新闻 | ✅ m3u8 → ffmpeg 采样成功（本地） |
| 新闻文本 | ✅ 中新网 6 频道、IT之家、wttr |
| 太阳能 | ✅ SFI 108 / K2 / A3 |
| TTS | ✅ MCP 9 工具、6 动漫音色；实测 3–6× 实时 |

## 仍需确认（阻塞公开发行，不阻塞开发）

1. **代码/美术许可**：MIT / Apache-2.0 / 双许可 / 专有？
2. **仓库可见性**：当前 GitHub 为 **Private**；是否转 Public？
3. **发行平台**：itch.io / Steam / 自建下载？
4. **定价**：免费 / 付费 / 抢先体验？
5. **美术风格**：手绘扁平（当前设计）还是像素风？是否有原创/CC0 素材？
6. **英文支持**：首发中文，还是中英双语？
7. **时间旅行**：保留调试/休闲用的时间加速吗？

## 下一轮（M1）计划

1. 确认 CI 首次运行绿；修任何 lint/deny/guard 问题。
2. `Cargo.toml` 加入 bevy/bevy_egui/cpal/rustfft 依赖。
3. 窗口 + 中文 egui + cpal 测试音。
4. 96 kHz 噪声 + 频谱 + 瀑布 + 调谐。
5. 30 秒演示；验收：60 FPS、无爆音、调谐 < 100 ms。

## 风险雷达

| 风险 | 等级 | 备注 |
|---|---|---|
| 许可证未定 | 高 | 公开发行前必须解决；CI license gate 已就位 |
| 自建音色未试产 | 中 | M5 先做 4 个试听 |
| TTS 3–6× 实时 | 中 | 批量夜间跑；先 6 个 QSO |
| 2D 美术产能 | 中 | 先占位；统一色板；素材登记 |
| Vulkan 校验 | 低 | 默认 DX12 |
| 版权素材误入 | 中 | CI 守卫 + 打包硬检查 |
