# p5auto · 本地模型批量产物（草稿层）

状态：2026-12-14（news5 文风/门禁 v2）

## `news/` — 批次 01（草稿，不计入 5,500）

- 1000 份 = 250 条 brief × 4 语言；2026-12-07 生成，已提交。
- **不要直接接入游戏，也不要计入 5,500 份生产口径。**
- 已知问题（全量静态复核）：
  - 中文专名漂移：248/250 个文件；`兰景` 1407 次 vs `澜京` 17 次，`东兰德` 406 次 vs `东华` 120 次。
  - 英文夹中文：77/250 个文件含汉字，其中 17 个文件整段为中文。
  - 日文含 `ロシア`：95/250 个文件。
  - `review` 字段为批量写入的 `ok`，没有对应的人工审校。
- 复核记录见 [`docs/P5_LOCAL_BATCH.md`](../../../docs/P5_LOCAL_BATCH.md)。

## `cult/` — 批次 02（已隔离）

- 250 条 brief，实际 248 个文件（2 个路径冲突），62/语言；2026-12-08 运行 12.5 小时。
- 未提交；输出、brief、日志已移到 `local_assets/quarantine/p5cult_02/`（gitignored）。
- 不参与 5,500 计数；`culture_runner.py` 仅作 legacy 参考。

## `news5/` — 5 分钟 pilot（2026-12-14 文风/门禁 v2）

- 10 份，FB-201，2026-03-01–10，单语轮换（zh/en/ja/ru）；10/10 通过 pilot 门禁。
- 生产契约：canon 译名 + 2026-03 月表事实卡 + 逐段字数/语种/专名/数字/文风检查。
- 文风：`style5.py`（倒金字塔、连接词、句长、禁用套话、转折主题匹配、整篇重复句）；
  英文母稿带改法重写，译文只剩文风问题时 coding 模型 polish 且重跑全部门禁。
- 口播量：en 244–306 词、ru 226–266 词（P3 约 338 词）、zh 323–564 字、ja 511–517 单位。
- 残留 style notes 3 条，未过母语审校；`review_method=machine`、`human_review=pending`。
- 完整流程见 [`docs/AI_WORKFLOW.md`](../../../docs/AI_WORKFLOW.md)，复核见
  [`docs/verification/pilot5_review.md`](../../../docs/verification/pilot5_review.md)。
