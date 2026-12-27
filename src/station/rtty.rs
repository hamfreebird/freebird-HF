//! RTTY 信号源：45.45 Bd 连续相位 FSK，170 Hz 频移，Baudot ITA2 编解码与音频解码。
//!
//! 本文件自包含：仅依赖 `std` 与 `num_complex::Complex32`，可独立编译与测试。

use std::f32::consts::TAU;

use num_complex::Complex32;

/// IQ 采样率（Hz）。
pub const IQ_RATE: f32 = 96_000.0;

/// 波特率。
pub const BAUD: f32 = 45.45;
/// 频移宽度（Hz）。
pub const SHIFT_HZ: f32 = 170.0;

/// mark 相对载频的频偏（Hz）。
const MARK_DELTA: f32 = 85.0;
/// space 相对载频的频偏（Hz）。
const SPACE_DELTA: f32 = -85.0;

const LTRS: u8 = 31;
const FIGS: u8 = 27;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shift {
    Letter,
    Figure,
}

/// ITA2 字母表：5-bit 码 -> 字母。
#[rustfmt::skip]
const LETTER_TABLE: [Option<char>; 32] = [
    None,    Some('E'), None,    Some('A'), Some(' '), Some('S'), Some('I'), Some('U'),
    None,    Some('D'), Some('R'), Some('J'), Some('N'), Some('F'), Some('C'), Some('K'),
    Some('T'), Some('Z'), Some('L'), Some('W'), Some('H'), Some('Y'), Some('P'), Some('Q'),
    Some('O'), Some('B'), Some('G'), None,    Some('M'), Some('X'), Some('V'), None,
];

/// ITA2 数字/符号表：5-bit 码 -> 数字或符号。
#[rustfmt::skip]
const FIGURE_TABLE: [Option<char>; 32] = [
    None,    Some('3'), None,    Some('-'), Some(' '), Some('\''), Some('8'), Some('7'),
    None,    Some('$'), Some('4'), Some('\''), Some(','), Some('!'), Some(':'), Some('('),
    Some('5'), Some('"'), Some(')'), Some('2'), Some('£'), Some('6'), Some('0'), Some('1'),
    Some('9'), Some('?'), Some('/'), None,    Some('.'), Some('/'), Some('='), None,
];

fn letter_code(ch: char) -> Option<u8> {
    LETTER_TABLE
        .iter()
        .position(|&c| c == Some(ch))
        .map(|i| i as u8)
}

fn figure_code(ch: char) -> Option<u8> {
    FIGURE_TABLE
        .iter()
        .position(|&c| c == Some(ch))
        .map(|i| i as u8)
}

/// 单个字符对应的 5-bit 码与所需换档状态；不支持的字符返回 `None`。
fn char_code(ch: char) -> Option<(u8, Shift)> {
    let up = ch.to_ascii_uppercase();
    match up {
        ' ' => Some((4, Shift::Letter)),
        'A'..='Z' => letter_code(up).map(|c| (c, Shift::Letter)),
        '0'..='9' => figure_code(up).map(|c| (c, Shift::Figure)),
        '+' => Some((30, Shift::Figure)),
        other => figure_code(other).map(|c| (c, Shift::Figure)),
    }
}

/// 将文本编码为 5-bit Baudot 码流（含 LTRS/FIGS 换档码）；不支持的字符被跳过。
pub fn baudot_encode(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut mode = Shift::Letter;
    for raw in text.chars() {
        let Some((code, need)) = char_code(raw) else {
            continue;
        };
        if need != mode {
            out.push(if need == Shift::Letter { LTRS } else { FIGS });
            mode = need;
        }
        out.push(code);
    }
    out
}

/// 将 5-bit Baudot 码流解码为文本。
pub fn decode_baudot(codes: &[u8]) -> String {
    let mut mode = Shift::Letter;
    let mut out = String::new();
    for &code in codes {
        match code {
            LTRS => mode = Shift::Letter,
            FIGS => mode = Shift::Figure,
            0 | 2 | 8 => {}
            4 => out.push(' '),
            _ => {
                let c = match mode {
                    Shift::Letter => LETTER_TABLE[code as usize],
                    Shift::Figure => FIGURE_TABLE[code as usize],
                };
                if let Some(c) = c {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// 报文模板（架空内容）：(呼号, 报文)。
const TEMPLATES: &[(&str, &str)] = &[
    ("FB-204", "FBWX DE FB-204 QSL VIA FB-101 K"),
    ("FB-204", "ZCZC FB-204 WX MARINE FORECAST WIND NW 6 SEA 25M"),
    ("FB-204", "CQ CQ DE FB-204 RTTY TEST 599 73 K"),
    ("FB-101", "FB-204 TO FB-101 ROUTINE TRAFFIC 12345 OVER"),
];

/// 按整段报文构造逐样点频偏表（±85 Hz），末尾保留 1 秒空闲 mark 音。
fn build_schedule(codes: &[u8]) -> Vec<f32> {
    let bit = (IQ_RATE / BAUD).round() as usize;
    let stop = (bit as f32 * 1.5).round() as usize;
    let mut out = Vec::new();
    for &code in codes {
        // 起始位：space。
        out.extend(std::iter::repeat_n(SPACE_DELTA, bit));
        // 5 个数据位，LSB 先发；1 = mark，0 = space。
        for i in 0..5 {
            let mark = (code >> i) & 1 == 1;
            out.extend(std::iter::repeat_n(
                if mark { MARK_DELTA } else { SPACE_DELTA },
                bit,
            ));
        }
        // 停止位：mark（1.5 位）。
        out.extend(std::iter::repeat_n(MARK_DELTA, stop));
    }
    // 报文间空闲：mark 音 1 秒。
    out.extend(std::iter::repeat_n(MARK_DELTA, IQ_RATE as usize));
    out
}

/// RTTY 广播台站。
pub struct RttyStation {
    freq_hz: u64,
    message: String,
    call: String,
    schedule: Vec<f32>,
    pos: usize,
    phase: f32,
}

impl RttyStation {
    /// 固定载频 `freq_hz`，`seed` 选择报文变体，完全确定。
    pub fn new(freq_hz: u64, seed: u32) -> Self {
        let idx = (seed as usize) % TEMPLATES.len();
        let (call, msg) = TEMPLATES[idx];
        let codes = baudot_encode(msg);
        let schedule = build_schedule(&codes);
        Self {
            freq_hz,
            message: msg.to_string(),
            call: call.to_string(),
            schedule,
            pos: 0,
            phase: 0.0,
        }
    }

    /// 向 `out` 累加基带 IQ 样点；连续相位 FSK，幅度恒 ≈ gain。
    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        let offset = self.freq_hz as f32 - vfo_hz as f32;
        let audible = offset.abs() < IQ_RATE * 0.5;
        for value in out {
            let delta = self.schedule[self.pos];
            self.pos = (self.pos + 1) % self.schedule.len();
            if audible {
                let inst = offset + delta;
                self.phase = (self.phase + TAU * inst / IQ_RATE) % TAU;
                *value += Complex32::from_polar(gain, self.phase);
            }
        }
    }

    /// RTTY 不依赖 UTC 分钟，空实现。
    pub fn set_minute(&mut self, _minute: u16) {}

    /// 可抄收事实：报文头部、速率、频移、呼号。
    pub fn key_facts(&self) -> Vec<(String, String)> {
        let head: String = self.message.chars().take(24).collect();
        vec![
            ("报文".to_string(), head),
            ("速率".to_string(), "45.45 Bd".to_string()),
            ("频移".to_string(), "170 Hz".to_string()),
            ("呼号".to_string(), self.call.clone()),
        ]
    }

    /// 节目内容摘要。
    pub fn content_summary(&self) -> String {
        "RTTY 报文 · 45.45 Bd · 170 Hz".to_string()
    }

    /// 当前完整报文。
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// 解调 RTTY 音频：双频相关器逐位窗口判 mark/space，早迟门同步后解码 Baudot。
///
/// `samples` 为接收机解调后的音频；`mark_hz` / `space_hz` 为音频中的两个频点，
/// 调用方可传入任意频率（典型：站频 F、VFO = F − 1000 时 mark ≈ 1085、space ≈ 915）。
pub fn decode_rtty_audio(samples: &[f32], sample_rate: f32, mark_hz: f32, space_hz: f32) -> String {
    decode_baudot(&decode_rtty_codes(samples, sample_rate, mark_hz, space_hz))
}

/// 逐样点 mark/space 判定：true = mark。
fn decide(samples: &[f32], sample_rate: f32, mark_hz: f32, space_hz: f32) -> Vec<bool> {
    let n = samples.len();
    let bit = sample_rate / BAUD;
    let win = (bit * 0.5).round() as usize;
    if n < win + 16 {
        return vec![false; n];
    }

    // 预计算两个频点的复指数，供滑动窗口相关使用。
    let mut wm = vec![Complex32::ZERO; n];
    let mut ws = vec![Complex32::ZERO; n];
    for (i, wm) in wm.iter_mut().enumerate() {
        let t = i as f32 / sample_rate;
        *wm = Complex32::new((TAU * mark_hz * t).cos(), (TAU * mark_hz * t).sin());
    }
    for (i, ws) in ws.iter_mut().enumerate() {
        let t = i as f32 / sample_rate;
        *ws = Complex32::new((TAU * space_hz * t).cos(), (TAU * space_hz * t).sin());
    }

    let mut cm = Complex32::ZERO;
    let mut cs = Complex32::ZERO;
    let mut decision = vec![false; n]; // true = mark
    for i in 0..n {
        cm += samples[i] * wm[i].conj();
        cs += samples[i] * ws[i].conj();
        if i >= win {
            cm -= samples[i - win] * wm[i - win].conj();
            cs -= samples[i - win] * ws[i - win].conj();
        }
        decision[i] = cm.norm_sqr() > cs.norm_sqr();
    }
    decision
}

/// 从音频中提取同步后的 5-bit Baudot 码流。
fn decode_rtty_codes(samples: &[f32], sample_rate: f32, mark_hz: f32, space_hz: f32) -> Vec<u8> {
    let n = samples.len();
    let bit = sample_rate / BAUD;
    if n < 16 {
        return Vec::new();
    }
    let decision = decide(samples, sample_rate, mark_hz, space_hz);

    // 收集 mark -> space 起始沿，用于失步后重锚。
    let mut edges: Vec<usize> = Vec::new();
    for i in 1..n {
        if decision[i - 1] && !decision[i] {
            edges.push(i);
        }
    }
    // 音频开头即 space（无前导空闲 mark）时直接从 0 开始，否则取第一条起始沿。
    let mut p = if n > 0 && !decision[0] {
        0usize
    } else {
        edges.first().copied().unwrap_or(n)
    };
    let mut ei = 0usize;

    let mut codes = Vec::new();
    while p + ((bit * 7.5) as usize) < n {
        let mut code = 0u8;
        let mut ok = true;
        for i in 0..5 {
            let s = (p as f32 + bit * (i as f32 + 1.5)) as usize;
            if s >= n {
                ok = false;
                break;
            }
            if decision[s] {
                code |= 1 << i;
            }
        }
        let stop = (p as f32 + bit * 6.5) as usize;
        if ok && stop < n && decision[stop] {
            codes.push(code);
            p = (p as f32 + bit * 7.5) as usize;
        } else {
            // 停止位校验失败：跳到下一条起始沿重新同步。
            while ei < edges.len() && edges[ei] <= p {
                ei += 1;
            }
            match edges.get(ei) {
                Some(&e) => p = e,
                None => break,
            }
        }
    }
    codes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 有序对齐相似度：解码字符按顺序匹配期望字符，返回匹配数 / 期望长度。
    fn similarity(decoded: &str, expected: &str) -> f32 {
        let d: Vec<char> = decoded.chars().collect();
        let e: Vec<char> = expected.chars().collect();
        if e.is_empty() {
            return 1.0;
        }
        let mut matched = 0usize;
        let mut j = 0usize;
        for &c in &d {
            if j < e.len() && c == e[j] {
                matched += 1;
                j += 1;
            }
        }
        matched as f32 / e.len() as f32
    }

    fn encodable(msg: &str) -> String {
        msg.chars().filter(|c| char_code(*c).is_some()).collect()
    }

    #[test]
    fn encode_decode_roundtrip() {
        for msg in TEMPLATES.iter().map(|(_, m)| *m) {
            let codes = baudot_encode(msg);
            let decoded = decode_baudot(&codes);
            let expected = encodable(msg);
            assert!(
                similarity(&decoded, &expected) >= 0.99,
                "msg={msg} decoded={decoded}"
            );
        }
    }

    #[test]
    fn unsupported_chars_are_skipped() {
        let codes = baudot_encode("FB-204 天气 αβγ XYZ");
        let decoded = decode_baudot(&codes);
        assert!(decoded.contains("FB-204"));
        assert!(decoded.contains("XYZ"));
        assert!(!decoded.contains('α'));
        assert!(!decoded.contains('气'));
    }

    #[test]
    fn fsk_roundtrip_through_rendered_audio() {
        let mut st = RttyStation::new(7_050_000, 0);
        let msg = st.message().to_string();
        let total = st.schedule.len();
        let mut iq = vec![Complex32::ZERO; total];
        // VFO = F − 1000 Hz：载频偏 1000 Hz，mark/space 为 1085/915 Hz。
        st.render(7_050_000 - 1000, 1.0, &mut iq);

        // 取实部并按 8 倍抽取到 12 kHz 音频。
        let mut audio = Vec::with_capacity(total / 8);
        for (i, z) in iq.iter().enumerate() {
            if i % 8 == 0 {
                audio.push(z.re);
            }
        }
        let decoded = decode_rtty_audio(&audio, 12_000.0, 1085.0, 915.0);
        let expected = encodable(&msg);
        let sim = similarity(&decoded, &expected);
        assert!(
            sim >= 0.90,
            "decoded={decoded} expected={expected} sim={sim}"
        );
    }

    #[test]
    fn bit_rate_and_shift_are_correct() {
        let st = RttyStation::new(7_050_000, 1);
        let bit = (IQ_RATE / BAUD).round() as usize;
        for &d in &st.schedule[..20_000] {
            assert!(
                (d - MARK_DELTA).abs() < 1e-6 || (d - SPACE_DELTA).abs() < 1e-6,
                "unexpected delta {d}"
            );
        }
        let half = bit / 2;
        let mut last = st.schedule[0];
        let mut transitions = 0usize;
        for (i, &d) in st.schedule.iter().enumerate() {
            if d != last {
                assert_eq!(i % half, 0, "transition at sample {i}");
                last = d;
                transitions += 1;
            }
        }
        assert!(transitions > 5);
    }

    #[test]
    fn idle_is_mark_tone() {
        let st = RttyStation::new(7_050_000, 2);
        let tail = &st.schedule[st.schedule.len() - IQ_RATE as usize..];
        assert!(tail.iter().all(|&d| (d - MARK_DELTA).abs() < 1e-6));
    }

    #[test]
    fn facts_match_message() {
        for seed in 0..TEMPLATES.len() as u32 {
            let st = RttyStation::new(7_050_000, seed);
            let facts = st.key_facts();
            let head: String = st.message().chars().take(24).collect();
            assert_eq!(facts[0].1, head);
            assert!(st.message().contains(&facts[3].1));
            assert!(st.content_summary().contains("45.45 Bd"));
            assert_eq!(facts[1].1, "45.45 Bd");
            assert_eq!(facts[2].1, "170 Hz");
        }
    }

    #[test]
    fn gain_scales_linearly() {
        let mut a = RttyStation::new(7_050_000, 0);
        let mut b = RttyStation::new(7_050_000, 0);
        let mut ia = vec![Complex32::ZERO; 480];
        let mut ib = vec![Complex32::ZERO; 480];
        a.render(7_050_000, 1.0, &mut ia);
        b.render(7_050_000, 2.0, &mut ib);
        let pa = ia.iter().map(|z| z.norm()).fold(0.0, f32::max);
        let pb = ib.iter().map(|z| z.norm()).fold(0.0, f32::max);
        assert!(pa > 0.01, "pa={pa}");
        assert!((pb / pa - 2.0).abs() < 0.05, "ratio={}", pb / pa);
    }
}
