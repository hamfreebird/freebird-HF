# Freebird HF — 本地 AI 内容工作流

> 版本：v2（2026-12-14）· 适用范围：广播稿文本生产（5 分钟新闻 pilot）
> 相关：[`P5_LOCAL_BATCH.md`](P5_LOCAL_BATCH.md)（批次历史与隔离）· [`verification/pilot5_review.md`](verification/pilot5_review.md)（最近一次复核）

## 0. 定位

目标是让**本地模型**生产可进游戏的广播稿，同时不重蹈批次 01/02 的覆辙（专名漂移、语言错乱、
自由编造）。工作流的核心不是“让模型写”，而是**把事实、译名、文风、长度都变成可检查的契约**：

```
事实卡 → 英文母稿 → 机器门禁 → 文风重写 → 翻译 → 文风 polish → 全门禁 → 落盘
                                                   ↓失败
                                              quarantine
```

本地 AI 工作站（FreeBird Studio）提供模型；`tools/local_batch/` 的 pilot 套件负责编排与校验。

## 1. 模型与服务

| 能力 | 模型 | 端口 | 显存 | 备注 |
|---|---|---|---:|---|
| 编码/写作 | Ternary-Bonsai-2-9B（GGUF，Vulkan） | 8081 | ≈3.2 GB | 42 t/s；默认关闭思考 |
| 翻译 | TranslateGemma-4B（text，Vulkan） | 8082 | ≈2.6 GB | 固定采样；支持术语表 |
| 语音 TTS | OmniVoice（XPU fp16） | 8083 | ≈4.8 GB | 仅 zh/en/ja；俄语未解决 |
| 生图 | FLUX.3 Klein（可选） | 7860 | 7.7 GB | 本工作流不使用 |

硬约束（实测，见 FreeBird Studio `runtime/decisions.md`）：

- 8 GB 卡上 **coding 与 translate 不能同时常驻**（会把 coding 悄悄降到 5.75 t/s）。工作流按
  “先全部写英文，再全部翻译”两阶段串行。
- 每个服务由 SDK `FreeBird().ensure("coding"|"translate")` 管理，结束时 `fb.shutdown()` 回收。
- 如果上一次运行被强杀，先确认 8081/8082 没有残留 `llama-server.exe`。

## 2. 流水线阶段

| 阶段 | 代码 | 说明 |
|---|---|---|
| 事实卡 | `make_news5_briefs.py` | 只**存事实**，不写正文；来源见 §3 |
| 英文母稿 | `pilot5_runner.py` | 逐段生成 7 段；台标/收台用固定模板，不过模型 |
| 文风重写 | 同一文件 `fix_prompt` | 门禁不过（事实或文风）→ 带逐条改法的重写，最多 3 次 |
| 翻译 | `fb.translate.text` + `glossary5` | 仅 zh/ja/ru；en 直接用母稿 |
| 文风 polish | `polish_segment`（coding 模型） | 仅当译文**只剩文风问题**时触发；polish 后重跑全门禁，事实不过就保留原译 |
| 全门禁 | `en_issues` / `target_issues` / `style5` | 见 §5 |
| 落盘 | `build_meta` + `build_body` | 写 `assets/scripts/p5auto/news5/<lang>/<id>.md` |
| 旧校验器 | `validate_pilot.py --spoken-only` | schema/站台/日期/禁用词；`words` P1 只作告警 |
| 报告 | `pilot5_report.py` | 读 `pilot5.jsonl` 最新记录，生成 Markdown + JSON |

### 分段结构（5 分钟 = 300 秒）

| 反 00:00 | 00:20 | 01:00 | 02:30 | 03:30 | 04:20 | 04:40 |
|---|---:|---:|---:|---:|---:|---:|
| station_id 20s | headlines 40s | news 90s | news 60s | news 50s | weather 20s | signoff 20s |

- **台标**（`station_id_template`）与**收台**（`fix_signoff`）四语各一套固定模板：
  频率 12,095 kHz / 25 米波段、呼号 FB-201、UTC、QSL 诺德港 201 信箱、下一档时间。
  这两段不交给模型，避免“频率为 FB-201”这类错。
- 语音：`narrator`（台标/收台），`anchor`（其余）。

## 3. 事实卡

- 来源：`assets/world/10_month_2026-03.md` 的逐日行（主）+ 已验收 P5-A FB-201 稿（补充细节）。
  **不得与月表矛盾**；不得使用月末才发生的数字（例如 3/28 的减产幅度不能出现在 3/1）。
- 每条 brief = 1 天 × 1 语种；pilot 为 3/1–3/10，语种轮换 zh/en/ja/ru。
- 每个事实是**一句英文陈述**，逐段归属；模型不得跨段借事实。
- 目标字数按事实条数算：news 9 词/条（上限 95）、headlines 10 词/条、weather 7 词/条；
  `station_id` 30、`signoff` 28。事实少的段宁可短，不编。
- 当前事实量：3/1 343、3/2 ~280、3/3 235、3/4 217、3/5 271、3/6 226、3/7 199、3/8 244、3/9 226、3/10 253（目标词）。

## 4. 文风规则（`style5.py`）

依据 `assets/world/13_style.md` §6（新闻写法）与 §7（四语差异）：

| 规则 | 英文 | 中文 | 日文 | 俄文 |
|---|---|---|---|---|
| 倒金字塔 | 导语给最重要事实 | 同 | 同 | 同 |
| 句长 | 多数 <20 词；均值 <24 | 最长 ≤48 字 | — | 短句 |
| 禁用清单体 | 均值 <14 且 ≥45% 句 <9 词 → `fact-list` | 均值 <13 且 ≥45% 句 <12 字 | 同阈值 + 需です/ます | 同英文（按词计） |
| 连接词 | and/but/while/after/according to… | 而/但/随着/目前/据… | しかし/一方/その後/ reportedly… | однако/при этом/по данным… |
| 句首重复 | 同一开头 ≥3 句 | 同（前 2 字） | 同 | 同（前 5 字符） |
| 禁用套话 | welcome to / stay tuned / testament / vibrant… | 据悉/有关方面/值得一提的是… | ご視聴/ウェルカム… | добро пожаловать… |

附加检查：

- **转折必须匹配事实主题**：`And in sport` 只允许 facts 含 sport/qualifier/beat…；`in markets` 需
  含 oil/gas/index/price…；`in culture` 需含 festival/film…。防止 `And in sport, the government
  will keep monitoring April rain` 这类张冠李戴。
- **整篇重复句**：同一句出现在多个段落 → `script: repeated sentence` style note。
- **示例句不外泄**：`STYLE_GUIDE_EN` 只描述“何时可以对听众说话”，不再给可照抄的整句，否则模型会
  把示例腔插进无关段落（v2 初版曾出现两次 `If your favourite station has moved, please retune.`）。

**文风不是硬失败**：事实/数字/专名/语种/长度是硬门禁；文风问题触发重写或 polish，残留写入
`style_notes`，由人工复核。这样既不放过明显的清单体，也不会让一条稿件卡死整批。

## 5. 门禁清单

英文母稿（`en_issues`）：

1. 长度：`≥ max(10, 系数×事实条数)`（news 4.5、headlines 5、weather 4、id/signoff 4），
   上限 `1.8×目标`（LISTY_OK 段 2.2×）；
2. 无 CJK、无西里尔；
3. 禁用真实国家/城市/品牌正则（`glossary5.FORBIDDEN["en"]`）；
4. 事实卡数字必须全部出现；不得出现 brief 之外的新数字；
5. 事实卡里的专名必须出现（精确拼写）；
6. 文风（§4）+ 转折主题匹配。

译文（`target_issues`）：

1. 长度：`0.45–2.00 × 目标单位`（目标 = 英文目标词 × 语言系数 zh 1.65 / ja 2.2 / ru 1.05）；
2. 语种：zh 汉字充足、无假名/西里尔；ja 假名充足、无西里尔；ru 西里尔充足、无 CJK；
3. 禁用词（`FORBIDDEN[lang]`）；
4. 数字：英文里的数字必须保留（支持千分位、全角、小数逗号 `3,8`）；
5. 专名：事实卡出现的专名须用目标语写法或简称（表格见 `glossary5.SHORT`）；**headlines 段跳过
   段级专名检查**，由篇级 `required_names` 兜底；
6. 文风（§4）。

篇级：`required_names` 必须出现（允许简称与俄语变格）。

旧 `validate_pilot.py`：schema、站台、日期、段落和；`--spoken-only` 只统计 `## Script` 正文
（否则 rundown/review 表格会把口播量算大）。它的 `P1 words` 仍按 `talk_ratio=0.5` 预期计算，
密度不足时会报——pilot 管它叫“已知缺口”，不是 P0。

## 6. 译名与修复（`glossary5.py`）

- 唯一来源：`assets/world/12_names.md`；国家/地区英文补充沿用已验收 P3 用法。
- `NAMES`：30 个专名 × 四语；`SHORT`：简称（东华、日升、サンライズ、Санрайз、Жишэн…）。
- `FORBIDDEN`：四语真实词/错写正则；`REPAIR`：翻译后的定向修复（兰景/兰京→澜京、ロシア→ロシアル、
  `Россия`→`Росия`、`西欧`→`欧罗巴西部`、`奥比斯`→`寰元`、`Rusia`→`Rosia`、`Mochapur`→`Mahapur`…）。
- 已知遗留：P3 英文里 48 处 `Mochapur`，名表是 `Mahapur`；pilot 使用正确写法，未回改 P3。
- 单位：`orbis units` → 中文 `寰元`、日文 `オービス単位`、俄文 `орбис`（`EXTRA`，不做专名检查）。

## 7. 运行

```powershell
$py = "local_assets\.venv-wx\Scripts\python.exe"   # 仅 Aurora 用；pilot 用系统 python 3.12

# 1) 重新生成事实卡（改 make_news5_briefs.py 后）
python tools\local_batch\make_news5_briefs.py

# 2) 跑全量（自动起停本地模型；缓存英文母稿在 local_assets/quarantine/pilot5_work/）
python tools\local_batch\pilot5_runner.py

# 3) 只重跑失败/修改的 brief
python tools\local_batch\pilot5_runner.py --only news5-002,news5-005

# 4) 忽略缓存，全量重写英文母稿
python tools\local_batch\pilot5_runner.py --force

# 5) 复核报告（读 pilot5.jsonl 的最新 10 条）
python tools\local_batch\pilot5_report.py

# 6) 旧校验器（只统计口播）
python tools\scripts\validate_pilot.py --glob "p5auto/news5/**/*.md" --spoken-only
```

首次运行需要 `D:\freebird_app\freebird-ai\freebird-ai-studio\sdk` 可 import，且本地服务端口空闲。
全量一次约 20–30 分钟（英文 10 条 + 翻译 30 段 + polish 若干）。

## 8. 产物与日志

| 路径 | 内容 |
|---|---|
| `assets/scripts/_briefs/p5news5_pilot.json` | 10 条 brief + 事实卡（生成器输出） |
| `assets/scripts/p5auto/news5/<lang>/*.md` | 通过全部门禁的稿件（10 篇） |
| `tools/local_batch/pilot5.jsonl` | 每次尝试/每条结果的追加日志（含失败） |
| `tools/local_batch/pilot5_report.json` | 每个 brief 的最新结果 |
| `docs/verification/pilot5_review.md` | 人读复核报告（结果表、密度、文风、人工队列） |
| `local_assets/quarantine/pilot5_work/` | 英文母稿缓存（可删，删后重写） |
| `local_assets/quarantine/pilot5_failed/` | 失败稿与 issues（gitignored） |
| `local_assets/quarantine/p5cult_02/` | 批次 02 隔离区（248 份 + brief + 日志） |
| `docs/P5_LOCAL_BATCH.md` | 批次 01/02 历史与复核 |

## 9. 失败处理

- 英文段 3 次重写仍不过硬门禁 → 该 brief 跳过翻译，记 `en` 失败；
- 译文 3 次（或 2 次 polish）仍不过 → 该 brief 失败，草稿落 `pilot5_failed/<lang>/<id>/`；
- 旧校验器 P0/P1（非 words）→ 落盘后判失败，同样进 quarantine；
- 改完后用 `--only <id>` 只重跑该条；`pilot5_report.py` 取每 id 最新记录。
- 模型服务被外部杀掉时：本 runner 不自动重启——检查端口后重跑；停止所有 pilot 进程再重跑。
- `--force` 会重新生成英文母稿（旧缓存作废）。

## 10. 当前状态与已知限制（2026-12-14）

- **10/10** 通过 pilot 门禁；旧校验器 `P0=0 P1=4（words）WARN=0`。
- 口播量：en 244–306 词（P3 约 338）、ru 226–266 词、zh 323–564 汉字、ja 511–517 单位。
  比 v1（en/ru 182–235 词）提升约 20–30%。
- 残留 style notes：3 条（zh 3/1 最长句 49 字 + fact-list；zh 3/5 长句 57 字 + 重复句首；
  ja 3/7 未用敬体）。不阻断，进人工复核。
- **没有母语审校**：`review_method=machine`、`human_review=pending`。
- **没有 TTS**：俄语 TTS 未解决；pilot 只交文本。
- **没有接游戏**：FB-201 无 5 分钟槽位；游戏仍只播 P3 的 124 份。
- `talk_ratio` 元数据下限 0.5；实际口播更短时同时写 `talk_ratio_actual`（ru 最低 0.27）。
- 局部词义可能出错（例如 `light rain` 曾译成“降雨较多”、`rate` 译成“利率”），数字/专名门禁管不到。
- 旧批次：批次 01 标为草稿，批次 02 已隔离；legacy 代码保留在 `tools/local_batch/`，不再作为入口。

## 11. 下一步

1. **人工/母语复核**：按 `pilot5_review.md` 的队列签收；优先日/俄。
2. **密度补齐**：给 3/4、3/7、3/9 等短日再补 2–4 条事实卡，把 en 提到 ~330 词；靠事实，不靠放宽校验。
3. **接入游戏**：给 FB-201 排 5 分钟槽（每天四语各一档）→ 进 `p3_schedule` 式的表；再走 TTS。
4. **TTS 管线**：英文/中文/日文已可用；俄语另案；1320 份文本 → 分段合成 → 12 kHz PCM。
5. **扩量**：以“10 条 pilot + 5% 人工抽查”通过为前提，再谈 250 条/批。

## 12. 与其他工作流的关系

- **真实气候世界**（Aurora/ERA5、QGIS、地理矢量）：事实层的长期方向；当前 pilot 的事实仍是
  canon + 月表，尚未消费 Aurora 的 2024-09-29 场或 2026-03 ERA5（许可未接受）。
- **音频**：TTS 服务在 FreeBird Studio（8083），`tools/build_news.py` 仍指向旧 3900，待重接。
- **游戏**：只加载 P3 的 `assets/data/p3_schedule.tsv`；pilot 产物尚未接线。
