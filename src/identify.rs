//! M7 信号识别分类与识别题库。
//!
//! 本模块为纯 std 实现，不依赖任何外部 crate，可独立编译与测试。
//! 提供信号类型枚举、分类判定、特征线索描述，以及静态识别题库和
//! 由台站抄收事实生成的问答题目。

/// 世界台站 `signal_type` 字符串 id 全量列表，顺序与 [`SignalKind::ALL`] 一致。
pub const SIGNAL_TYPES: &[&str] = &[
    "broadcast",
    "ssb",
    "cw",
    "numbers",
    "time",
    "rtty",
    "weather",
    "volmet",
    "radar",
    "jammer",
    "fm",
];

/// 信号种类。`Unknown` 为兜底类别，不计入 [`SignalKind::ALL`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignalKind {
    Broadcast,
    Ssb,
    Cw,
    Numbers,
    Time,
    Rtty,
    Weather,
    Volmet,
    Radar,
    Jammer,
    Fm,
    Unknown,
}

impl SignalKind {
    /// 识别面板按钮列表，不含 `Unknown`，顺序与枚举声明一致。
    pub const ALL: [SignalKind; 11] = [
        Self::Broadcast,
        Self::Ssb,
        Self::Cw,
        Self::Numbers,
        Self::Time,
        Self::Rtty,
        Self::Weather,
        Self::Volmet,
        Self::Radar,
        Self::Jammer,
        Self::Fm,
    ];

    /// 中文显示名。
    pub fn label(self) -> &'static str {
        match self {
            Self::Broadcast => "广播",
            Self::Ssb => "SSB 通联",
            Self::Cw => "CW",
            Self::Numbers => "数字电台",
            Self::Time => "授时台",
            Self::Rtty => "RTTY",
            Self::Weather => "气象广播",
            Self::Volmet => "VOLMET",
            Self::Radar => "OTH 雷达",
            Self::Jammer => "干扰",
            Self::Fm => "FM·CB",
            Self::Unknown => "未知",
        }
    }

    /// 机器可读 key，与 [`SIGNAL_TYPES`] 及 `unknown` 对应。
    pub fn key(self) -> &'static str {
        match self {
            Self::Broadcast => "broadcast",
            Self::Ssb => "ssb",
            Self::Cw => "cw",
            Self::Numbers => "numbers",
            Self::Time => "time",
            Self::Rtty => "rtty",
            Self::Weather => "weather",
            Self::Volmet => "volmet",
            Self::Radar => "radar",
            Self::Jammer => "jammer",
            Self::Fm => "fm",
            Self::Unknown => "unknown",
        }
    }

    /// 由 key 解析枚举；未知值返回 [`SignalKind::Unknown`]。
    pub fn parse(value: &str) -> Self {
        match value {
            "broadcast" => Self::Broadcast,
            "ssb" => Self::Ssb,
            "cw" => Self::Cw,
            "numbers" => Self::Numbers,
            "time" => Self::Time,
            "rtty" => Self::Rtty,
            "weather" => Self::Weather,
            "volmet" => Self::Volmet,
            "radar" => Self::Radar,
            "jammer" => Self::Jammer,
            "fm" => Self::Fm,
            "unknown" => Self::Unknown,
            _ => Self::Unknown,
        }
    }

    /// 由台站 `signal_type` id 映射枚举；不在 [`SIGNAL_TYPES`] 内返回 `Unknown`。
    pub fn from_signal_type(id: &str) -> Self {
        if SIGNAL_TYPES.contains(&id) {
            Self::parse(id)
        } else {
            Self::Unknown
        }
    }

    /// 计分模式系数：稀有/窄带/难辨信号系数更高。
    pub fn mode_factor(self) -> f32 {
        match self {
            Self::Broadcast => 1.0,
            Self::Ssb => 1.3,
            Self::Cw => 1.6,
            Self::Numbers | Self::Time | Self::Rtty | Self::Weather | Self::Volmet => 2.0,
            Self::Radar => 1.8,
            Self::Jammer => 1.2,
            Self::Fm => 1.4,
            Self::Unknown => 1.0,
        }
    }

    /// QSL 广播类：可发节目/预报类 QSL。
    pub fn is_broadcast(self) -> bool {
        matches!(self, Self::Broadcast | Self::Weather | Self::Volmet)
    }

    /// QSL 通联类：点对点通联或窄带数字通联。
    pub fn is_qso(self) -> bool {
        matches!(self, Self::Ssb | Self::Cw | Self::Rtty)
    }

    /// 一句精炼的关键特征短语，供「信号 -> 特征」类题目使用，与 [`clue_for`] 一致。
    fn short_feature(self) -> &'static str {
        match self {
            Self::Broadcast => "AM 载波配对称边带，语速正常，节目连续播放音乐、新闻或谈话",
            Self::Ssb => "USB/LSB 单边带，2.4–3 kHz 窄带，语音或 Q 简语，留有 PTT 间隙",
            Self::Cw => "200–500 Hz 窄带键控滴答，带 chirp 频偏与慢 QSB，全程无语音",
            Self::Numbers => "整点报头后按组朗读 5 位数字，单一男女声，无节目音乐",
            Self::Time => "每秒一次 10 ms 短脉冲，整分叠加 300 ms 长脉冲并语音报时",
            Self::Rtty => "170 Hz 频移、45.45 Bd 双音嘟—嘟窄带 FSK，无语音",
            Self::Weather => "语速偏慢，同一海区预报反复播报，含风力、浪高与能见度",
            Self::Volmet => "英文快速循环的 4 字机场代码，后接 VIS/RVR/QNH",
            Self::Radar => "瀑布上周期性出现一道 15–40 kHz/s 的斜线扫频，无语音",
            Self::Jammer => "持续强信号、无可抄收信息，呈噪声、循环音乐或扫频形态",
            Self::Fm => "恒定包络、FM 窄带，突发语音后跟 roger beep 与静噪尾音",
            Self::Unknown => "特征不明确，带宽、语调与调制方式难以归类",
        }
    }
}

/// 分类判定：受扰台（`jammed = true`）且本身不是压制干扰时归为干扰，
/// 兼容传统只看 mode + jammed 的逻辑；其余按 `signal_type` 映射。
pub fn classify(signal_type: &str, jammed: bool) -> SignalKind {
    let kind = SignalKind::from_signal_type(signal_type);
    if jammed && kind != SignalKind::Jammer {
        SignalKind::Jammer
    } else {
        kind
    }
}

/// 按 `signal_type` 与受扰状态取唯一可辨识特征线索（听感 + 瀑布形态）。
pub fn clue(signal_type: &str, jammed: bool) -> &'static str {
    clue_for(classify(signal_type, jammed))
}

/// 按枚举取同一套线索文案；`Unknown` 给兜底文案。
pub fn clue_for(kind: SignalKind) -> &'static str {
    match kind {
        SignalKind::Broadcast => {
            "AM 载波配对称边带，语速正常，节目连续，音乐、新闻或谈话交替出现。"
        }
        SignalKind::Ssb => "USB/LSB 单边带，2.4–3 kHz 窄带，语音或 Q 简语，说话之间留有 PTT 间隙。",
        SignalKind::Cw => {
            "200–500 Hz 窄带键控滴答，按下瞬间有 chirp 频偏，伴随慢 QSB，全程无语音。"
        }
        SignalKind::Numbers => "整点报头后按组朗读 5 位数字，单一女声或男声，无节目音乐。",
        SignalKind::Time => {
            "每秒一次 10 ms 短脉冲，整分伴随 300 ms 长脉冲，语音报时并带标准频率载波。"
        }
        SignalKind::Rtty => "170 Hz 频移、45.45 Bd 的双音嘟—嘟窄带 FSK，无语音。",
        SignalKind::Weather => "语速偏慢，同一条海区预报反复播报，内容含风力、浪高与能见度。",
        SignalKind::Volmet => "英文快速机场天气码循环播放，4 字机场代码后接 VIS/RVR/QNH。",
        SignalKind::Radar => "瀑布上周期性出现一道 15–40 kHz/s 的斜线扫频，无语音。",
        SignalKind::Jammer => "持续强信号、不含任何可抄收信息，呈噪声、循环音乐或扫频形态之一。",
        SignalKind::Fm => {
            "恒定包络、FM 窄带，突发语音后跟 roger beep 与静噪尾音，常见于 10m 中继或 27 MHz CB。"
        }
        SignalKind::Unknown => "信号特征不明确，带宽、语调与调制方式难以归类。",
    }
}

/// 一道识别题：题干、标准答案与四个候选选项。
#[derive(Clone, Debug, PartialEq)]
pub struct QuizItem {
    pub kind: SignalKind,
    pub prompt: String,
    pub answer: String,
    pub choices: Vec<String>,
}

/// 从 `ALL` 中确定性取 3 个与正确项不同的选项文案（label 或短特征）。
fn distractors(correct: SignalKind, getter: fn(SignalKind) -> &'static str) -> Vec<&'static str> {
    let c = SignalKind::ALL
        .iter()
        .position(|k| *k == correct)
        .unwrap_or(0);
    let mut out = Vec::with_capacity(3);
    let mut step = 1;
    while out.len() < 3 {
        let idx = (c + step) % SignalKind::ALL.len();
        out.push(getter(SignalKind::ALL[idx]));
        step += 1;
    }
    out
}

/// 静态识别题库：特征 -> 信号名，以及信号 -> 关键特征短语两类题目。
pub fn question_bank() -> Vec<QuizItem> {
    let mut items = Vec::new();

    // 特征 -> 信号名：题干描述独有特征，答案为 kind.label()。
    let feature_to_label: &[(SignalKind, &str)] = &[
        (
            SignalKind::Broadcast,
            "AM 载波配对称边带、节目连续播放音乐新闻谈话的是哪种信号？",
        ),
        (
            SignalKind::Ssb,
            "USB/LSB 单边带、2.4–3 kHz 窄带、语音间留有 PTT 间隙的是哪种信号？",
        ),
        (
            SignalKind::Cw,
            "200–500 Hz 窄带键控滴答，带 chirp 与慢 QSB、无语音的是哪种信号？",
        ),
        (
            SignalKind::Numbers,
            "整点报头后按组朗读 5 位数字、单一男女声且无音乐的是哪种信号？",
        ),
        (
            SignalKind::Time,
            "每秒 10 ms 短脉冲、整分 300 ms 长脉冲并语音报时的是哪种信号？",
        ),
        (
            SignalKind::Rtty,
            "170 Hz 频移、45.45 Bd 双音窄带 FSK 的是哪种信号？",
        ),
        (
            SignalKind::Weather,
            "语速偏慢、反复播报同一海区风力浪高能见度预报的是哪种信号？",
        ),
        (
            SignalKind::Volmet,
            "英文快速循环播放 4 字机场代码与 VIS/RVR/QNH 的是哪种信号？",
        ),
        (
            SignalKind::Radar,
            "瀑布上周期性出现 15–40 kHz/s 斜线扫频、无语音的是哪种信号？",
        ),
        (
            SignalKind::Jammer,
            "持续强信号、不含可抄收信息，呈噪声/音乐/扫频形态的是哪种信号？",
        ),
        (
            SignalKind::Fm,
            "恒定包络、FM 窄带，突发语音后跟 roger beep 与静噪尾音的是哪种信号？",
        ),
    ];

    for (kind, prompt) in feature_to_label {
        let answer = kind.label();
        let mut choices = Vec::with_capacity(4);
        choices.push(answer.to_string());
        for d in distractors(*kind, SignalKind::label) {
            choices.push(d.to_string());
        }
        items.push(QuizItem {
            kind: *kind,
            prompt: (*prompt).to_string(),
            answer: answer.to_string(),
            choices,
        });
    }

    // 信号 -> 关键特征短语：题干问某类信号的典型特征，答案与 clue 一致。
    let label_to_feature: &[SignalKind] = &[
        SignalKind::Broadcast,
        SignalKind::Ssb,
        SignalKind::Cw,
        SignalKind::Radar,
        SignalKind::Time,
    ];
    for kind in label_to_feature {
        let answer = kind.short_feature();
        let mut choices = Vec::with_capacity(4);
        choices.push(answer.to_string());
        for d in distractors(*kind, SignalKind::short_feature) {
            choices.push(d.to_string());
        }
        items.push(QuizItem {
            kind: *kind,
            prompt: format!("{}的典型特征是？", kind.label()),
            answer: answer.to_string(),
            choices,
        });
    }

    items
}

/// 判断值是否为纯数字（整数、小数或带负号）。
fn is_numeric(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
}

/// 数值型干扰项：按步长做确定性 ±扰动，保证与答案不同。
fn perturb_numeric(value: &str, step: usize) -> String {
    if let Ok(n) = value.trim().parse::<i64>() {
        let delta = (step as i64) * 1111;
        let alt = if step % 2 == 1 { n + delta } else { n - delta };
        alt.to_string()
    } else if let Ok(x) = value.trim().parse::<f64>() {
        let alt = x + (step as f64) * 0.7;
        format!("{alt:.1}")
    } else {
        format!("{value}·变体{step}")
    }
}

/// 文本型干扰项：加确定性后缀，保证与答案及其他干扰项不同。
fn text_alt(value: &str, step: usize) -> String {
    format!("{value}·备{step}")
}

/// 用台站 key_facts（字段名 -> 值）生成抄收题。
///
/// 按 kind 索引在 facts 中确定性选取一个事实；题干形如 `抄收{label}：{字段名}`，
/// 答案为该事实值；候选为答案 + 3 个确定性干扰项（数值 ±扰动，文本加后缀），
/// 保证四项互不重复。facts 为空返回 `None`。
pub fn quiz_from_facts(kind: SignalKind, facts: &[(String, String)]) -> Option<QuizItem> {
    if facts.is_empty() {
        return None;
    }
    let kind_idx = SignalKind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
    let (field, value) = &facts[kind_idx % facts.len()];

    let prompt = format!("抄收{}：{}", kind.label(), field);
    let mut choices = Vec::with_capacity(4);
    choices.push(value.clone());

    let numeric = is_numeric(value);
    let mut step = 1;
    while choices.len() < 4 {
        let alt = if numeric {
            perturb_numeric(value, step)
        } else {
            text_alt(value, step)
        };
        if !choices.contains(&alt) {
            choices.push(alt);
        }
        step += 1;
        if step > 20 {
            choices.push(format!("备抄{step}"));
        }
    }

    Some(QuizItem {
        kind,
        prompt,
        answer: value.clone(),
        choices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_covers_eleven_with_unique_label_and_key() {
        assert_eq!(SignalKind::ALL.len(), 11);
        let mut labels = Vec::new();
        let mut keys = Vec::new();
        for kind in SignalKind::ALL {
            labels.push(kind.label());
            keys.push(kind.key());
        }
        labels.sort();
        labels.dedup();
        keys.sort();
        keys.dedup();
        assert_eq!(labels.len(), 11, "label 必须唯一");
        assert_eq!(keys.len(), 11, "key 必须唯一");
        // 顺序与 SIGNAL_TYPES 一致。
        for (i, kind) in SignalKind::ALL.iter().enumerate() {
            assert_eq!(kind.key(), SIGNAL_TYPES[i]);
        }
    }

    #[test]
    fn parse_key_round_trip_and_classify() {
        for kind in SignalKind::ALL {
            assert_eq!(SignalKind::parse(kind.key()), kind);
            assert_eq!(SignalKind::from_signal_type(kind.key()), kind);
            assert_eq!(classify(kind.key(), false), kind);
        }
        // 未知 id -> Unknown。
        assert_eq!(SignalKind::parse("nope"), SignalKind::Unknown);
        assert_eq!(SignalKind::from_signal_type("nope"), SignalKind::Unknown);
        assert_eq!(classify("", false), SignalKind::Unknown);
        // 受扰台兼容：非 jammer 信号被干扰归为 Jammer；原本就是 jammer 保持 Jammer。
        assert_eq!(classify("broadcast", true), SignalKind::Jammer);
        assert_eq!(classify("ssb", true), SignalKind::Jammer);
        assert_eq!(classify("jammer", true), SignalKind::Jammer);
        assert_eq!(classify("jammer", false), SignalKind::Jammer);
    }

    #[test]
    fn clues_for_all_types_are_nonempty_and_distinct() {
        let mut seen = Vec::new();
        for id in SIGNAL_TYPES {
            let text = clue(id, false);
            assert!(!text.is_empty(), "clue 非空：{id}");
            assert!(!seen.contains(&text));
            seen.push(text);
        }
        // Unknown 与受扰兜底文案互不相同且非空。
        let unknown = clue_for(SignalKind::Unknown);
        assert!(!unknown.is_empty());
        assert!(!seen.contains(&unknown));
        let jammer = clue("whatever", true);
        assert_eq!(jammer, clue_for(SignalKind::Jammer));
        assert_ne!(jammer, unknown);
    }

    #[test]
    fn mode_factor_matches_design_tiers() {
        let cases = [
            (SignalKind::Broadcast, 1.0),
            (SignalKind::Ssb, 1.3),
            (SignalKind::Cw, 1.6),
            (SignalKind::Numbers, 2.0),
            (SignalKind::Time, 2.0),
            (SignalKind::Rtty, 2.0),
            (SignalKind::Weather, 2.0),
            (SignalKind::Volmet, 2.0),
            (SignalKind::Radar, 1.8),
            (SignalKind::Jammer, 1.2),
            (SignalKind::Fm, 1.4),
            (SignalKind::Unknown, 1.0),
        ];
        for (kind, expected) in cases {
            assert_eq!(kind.mode_factor(), expected, "{:?}", kind);
        }
    }

    #[test]
    fn question_bank_valid_and_mapped() {
        let bank = question_bank();
        assert!(bank.len() >= 14, "题数 >= 14");

        let mut covered = Vec::new();
        for item in &bank {
            assert_eq!(item.choices.len(), 4, "每题 4 选项：{}", item.prompt);
            let mut choices = item.choices.clone();
            choices.sort();
            choices.dedup();
            assert_eq!(choices.len(), 4, "选项互不重复：{}", item.prompt);
            assert!(
                item.choices.contains(&item.answer),
                "答案在选项中：{}",
                item.prompt
            );
            if !covered.contains(&item.kind) {
                covered.push(item.kind);
            }
        }
        assert!(
            covered.len() >= 9,
            "覆盖信号种类 >= 9，实际 {}",
            covered.len()
        );

        // 特征 -> 信号名题目：答案必须等于对应 label。
        for item in &bank {
            if item.answer == item.kind.label() {
                assert_eq!(item.answer, item.kind.label());
            } else {
                // 信号 -> 特征题目：答案必须等于短特征短语。
                assert_eq!(item.answer, item.kind.short_feature());
            }
        }
    }

    #[test]
    fn quiz_from_facts_deterministic_and_valid() {
        // 数字组 + 机场代码混合 facts。
        let facts: Vec<(String, String)> = vec![
            ("数字组".to_string(), "4821".to_string()),
            ("机场".to_string(), "FBWA".to_string()),
            ("风向风力".to_string(), "17".to_string()),
        ];
        let first = quiz_from_facts(SignalKind::Numbers, &facts);
        let second = quiz_from_facts(SignalKind::Numbers, &facts);
        assert_eq!(first, second, "相同输入必须确定性一致");

        let item = first.expect("facts 非空应返回题目");
        assert!(item.choices.len() == 4);
        assert!(item.choices.contains(&item.answer));
        let mut choices = item.choices.clone();
        choices.sort();
        choices.dedup();
        assert_eq!(choices.len(), 4);
        assert!(item.prompt.starts_with("抄收"));

        // 文本型（机场代码）干扰项也须不同于答案。
        let airport = quiz_from_facts(SignalKind::Volmet, &facts).expect("非空 facts");
        assert!(airport.choices.contains(&airport.answer));
        assert_eq!(airport.choices.len(), 4);
        let mut airport_choices = airport.choices.clone();
        airport_choices.sort();
        airport_choices.dedup();
        assert_eq!(airport_choices.len(), 4);

        // 空 facts -> None。
        assert!(quiz_from_facts(SignalKind::Cw, &[]).is_none());
    }

    #[test]
    fn qsl_grouping_is_correct() {
        let broadcast_like = [
            SignalKind::Broadcast,
            SignalKind::Weather,
            SignalKind::Volmet,
        ];
        let qso_like = [SignalKind::Ssb, SignalKind::Cw, SignalKind::Rtty];
        for kind in SignalKind::ALL {
            assert_eq!(kind.is_broadcast(), broadcast_like.contains(&kind));
            assert_eq!(kind.is_qso(), qso_like.contains(&kind));
        }
        assert!(!SignalKind::Unknown.is_broadcast());
        assert!(!SignalKind::Unknown.is_qso());
    }
}
