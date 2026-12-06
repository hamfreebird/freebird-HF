# P3 单台月收口报告：FB-101 东华之声 × 2026-03 × 4 语言

| 项目 | 结果 |
|---|---|
| 台站 | FB-101 东华之声 |
| 月份 | 2026-03-01 至 2026-03-31 |
| 语言 | 中文、英语、日语、俄语 |
| 形态 | 每日 5 分钟新闻简报 |
| 数量 | **31 天 × 4 语言 = 124 份** |
| 时段 | zh 1200 / en 1300 / ja 1400 / ru 1500 UTC |
| 校验 | `files=156 P0=0 P1=0 WARN=0`（P1 32 + P3 124） |
| 范围 | 只做 FB-101 单台月；未进入 P4 |

---

## 1. 交付物

| 类别 | 文件/目录 |
|---|---|
| 剧本 | `assets/scripts/p3/{zh,en,ja,ru}/news-FB101-*-202603*.md`，124 份 |
| 计划/排期 | [`docs/P3_PLAN.md`](P3_PLAN.md) |
| 机器可读表 | [`assets/data/p3_stations.ron`](../assets/data/p3_stations.ron) / [JSON](../assets/data/p3_stations.json) / [TSV](../assets/data/p3_stations.tsv)；[`p3_schedule.ron`](../assets/data/p3_schedule.ron) / [JSON](../assets/data/p3_schedule.json) / [TSV](../assets/data/p3_schedule.tsv) |
| 生成器 | [`tools/scripts/build_p3_tables.py`](../tools/scripts/build_p3_tables.py) |
| 禁用词表 | [`tools/scripts/banned.txt`](../tools/scripts/banned.txt)、[`banned_patterns.txt`](../tools/scripts/banned_patterns.txt) |
| 母语审校 | [`docs/NATIVE_REVIEW.md`](NATIVE_REVIEW.md)、[`assets/scripts/p3/_review/native_queue.tsv`](../assets/scripts/p3/_review/native_queue.tsv) |
| TTS 样音 | [`docs/TTS_SAMPLES.md`](TTS_SAMPLES.md)，8 条本地样音 |
| 校验器 | [`tools/scripts/validate_pilot.py`](../tools/scripts/validate_pilot.py) |

---

## 2. 覆盖与一致性

- 日期覆盖：3/1–3/31，每天 4 语言，无缺日、无重复 ID。
- 机器可读表：`124 slots / 124 written / 0 planned`。
- 每篇 5 分钟，段落时长和 300 秒；字数/语速误差在 ±12% 内。
- 每篇含台名、频率、UTC、开台/收台、QSL；四审记录 `{canon,logic,lang,tts}=ok`。
- 时间线按 `10_month_2026-03.md` 推进：火山灰/海峡、冰湖、电网、加息、干旱、供水、港口故障等。
- 四语不是逐句直译：同一天各语言有不同导语、主事件和本地角度。

---

## 3. 禁用词表与安全

- `banned.txt` 覆盖现实国家/城市/机构/品牌/货币/节日/平台/呼号前缀等；`banned_patterns.txt` 覆盖网址、邮箱、电话、现实呼号格式。
- 校验器对拉丁/西里尔使用词边界，避免 `war`→`warning`、`CIA`→`special`、`won`→`won` 这类误报。
- 收口前修掉了 P1 的真实货币残留（`hua yuan`、`kasumi yen`、`рубля`、`сены`）与 `apple cake`/`churches` 等泄漏；P1 仍全绿。
- 124 份 P3 稿件全部通过禁用词扫描；无具体死亡/失踪数字，无对抗性情节。

---

## 4. 母语审校层

- 三层：机器回译 → 语言清单 → 人类母语签收。
- 队列 124 行，**全部 `pending`**；每篇状态只能写“机器审校通过、待母语签收”。
- 本轮没有人类母语审校资源；**不能把 124 份称为“播出级”**。
- 日语/俄语/英语的机器可读性已通过校验，但语法、语气、专名读音仍需母语审校。

---

## 5. TTS 样音

- 8 条：中 2、英 2、日 2、俄 2；24 kHz mono 16-bit，4.00–5.60 秒。
- 俄语 `language="ru"` 在本次服务上实际可用（SDK 文档只列中/英/日）。
- 未完成：主观试听、−18 LUFS、12 kHz 重采样、俄语 20 条以上稳定性回归。
- 结论：TTS 样音证明“可生成”，不证明“可播出”；音色与语速仍需人耳评估。

---

## 6. 已知限制

1. P3 是 **5 分钟短简报**，不计入 15–60 分钟长稿指标；长稿仍属 P4。
2. 没有人类母语审校，124 份均为 `pending`。
3. 没有全量音频；只有 8 条 TTS 样音。
4. 没有重复检测器；复用上限尚未实测。
5. 审校由 lead 按用户委托完成，不是独立第三方审校。

---

## 7. 验收结论

- **数量**：124/124。
- **校验**：156 files，P0=0、P1=0、WARN=0。
- **数据**：124 slots，124 written，0 planned。
- **配套**：计划、排期、机器可读表、禁用词表、母语审校协议与队列、TTS 样音、本报告齐全。
- **范围**：未扩展到其他台，未进入 P4。

P3 单台月收口完成；可以进入 P4 长稿扩量，或先做母语审校与音频试听。
