//! M7 数字电台（Numbers station）：AM 调制的程序化语音数字组广播。
//!
//! 呼号 `FB-xxx` 由 seed 确定性生成；整点分钟先播三遍呼号加提示音，
//! 之后逐位朗读当前小时的 5 位数字组。本模块自包含，仅依赖 std 与 num_complex。

use std::f32::consts::TAU;

use num_complex::Complex32;

/// IQ 采样率（Hz）。
pub const IQ_RATE: f32 = 96_000.0;

/// 男声基频（Hz）。
const MALE_F0: f32 = 115.0;
/// 女声基频（Hz）。
const FEMALE_F0: f32 = 200.0;
/// 谐波叠加归一化系数（1 + 1/2 + ... + 1/6）。
const HARM_NORM: f32 = 2.45;

/// SplitMix64 确定性伪随机数发生器。
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E3779B97F4A7C15))
    }

    fn next_u64(&mut self) -> u64 {
        let mut z = self.0;
        self.0 = z.wrapping_add(0x9E3779B97F4A7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
}

#[derive(Clone, Copy)]
enum EvKind {
    Pause,
    Beep,
    /// 0 = F，1 = B。
    Letter {
        letter: u32,
    },
    Digit {
        digit: u32,
    },
}

#[derive(Clone, Copy)]
struct Ev {
    kind: EvKind,
    start: f32,
    dur: f32,
    pitch: f32,
    phase0: f32,
}

/// 数字电台（Numbers station）。
pub struct NumbersStation {
    freq_hz: u64,
    seed: u32,
    minute: u16,
    groups: Vec<String>,
    call_sign: String,
    voice: &'static str,
    events: Vec<Ev>,
    total: f32,
    ev_idx: usize,
    local: f32,
    phase: f32,
}

impl NumbersStation {
    /// 固定载频 `freq_hz`，`seed` 决定呼号、声线与数字组，完全确定。
    pub fn new(freq_hz: u64, seed: u32) -> Self {
        let voice = if seed.is_multiple_of(2) {
            "女声"
        } else {
            "男声"
        };
        let mut station = Self {
            freq_hz,
            seed,
            minute: 0,
            groups: Vec::new(),
            call_sign: String::new(),
            voice,
            events: Vec::new(),
            total: 0.0,
            ev_idx: 0,
            local: 0.0,
            phase: 0.0,
        };
        station.rebuild();
        station
    }

    /// 当前小时的数字组（每组 5 位）。
    pub fn groups(&self) -> Vec<String> {
        self.groups.clone()
    }

    /// 声线：`"女声"` 或 `"男声"`。
    pub fn voice(&self) -> &'static str {
        self.voice
    }

    /// 呼号，形如 `FB-917`。
    pub fn call_sign(&self) -> &str {
        &self.call_sign
    }

    fn base_f0(&self) -> f32 {
        if self.voice == "女声" {
            FEMALE_F0
        } else {
            MALE_F0
        }
    }

    /// 按 (seed, hour) 重建节目时间线与数字组。
    fn rebuild(&mut self) {
        let hour = (self.minute / 60) as u64;
        let mut rng = Rng::new(
            (self.seed as u64).wrapping_mul(0x9E3779B97F4A7C15)
                ^ hour.wrapping_mul(0x1234_5678_9ABC_DEF0),
        );

        let call_num = (rng.next_u64() % 1000) as u32;
        let call_sign = format!("FB-{call_num:03}");
        let call_digits = [call_num / 100, (call_num / 10) % 10, call_num % 10];

        let group_count = 10 + (rng.next_u64() % 5) as usize;
        let groups = (0..group_count)
            .map(|_| {
                (0..5)
                    .map(|_| char::from_digit((rng.next_u64() % 10) as u32, 10).unwrap())
                    .collect()
            })
            .collect::<Vec<String>>();

        let base = self.base_f0();
        // 数字音高偏移随声线缩放，保持基频落在约定区间内。
        let digit_scale = if self.voice == "女声" { 1.5 } else { 1.0 };
        let mut events: Vec<Ev> = Vec::new();
        let mut t = 0.0f32;

        let mut push = |events: &mut Vec<Ev>, kind: EvKind, pitch: f32, dur: f32, phase0: f32| {
            events.push(Ev {
                kind,
                start: t,
                dur,
                pitch,
                phase0,
            });
            t += dur;
        };

        if self.minute.is_multiple_of(60) {
            // 整点报头：呼号三遍 + 提示音。
            for _rep in 0..3 {
                push(&mut events, EvKind::Beep, 880.0, 0.14, 0.0);
                push(&mut events, EvKind::Pause, 0.0, 0.20, 0.0);
                push(
                    &mut events,
                    EvKind::Letter { letter: 0 },
                    base,
                    0.22,
                    (rng.next_u64() as f32) % TAU,
                );
                push(&mut events, EvKind::Pause, 0.0, 0.10, 0.0);
                push(
                    &mut events,
                    EvKind::Letter { letter: 1 },
                    base * 1.06,
                    0.22,
                    (rng.next_u64() as f32) % TAU,
                );
                push(&mut events, EvKind::Pause, 0.0, 0.10, 0.0);
                for d in call_digits {
                    push(
                        &mut events,
                        EvKind::Digit { digit: d },
                        base + d as f32 * digit_scale,
                        0.20 + d as f32 * 0.006,
                        (rng.next_u64() as f32) % TAU,
                    );
                    push(&mut events, EvKind::Pause, 0.0, 0.10, 0.0);
                }
                push(&mut events, EvKind::Pause, 0.0, 0.55, 0.0);
            }
            push(&mut events, EvKind::Pause, 0.0, 0.80, 0.0);
        }

        // 数字组：同组 5 位短间隔，组间长间隔。
        for g in &groups {
            for ch in g.chars() {
                let d = ch.to_digit(10).unwrap();
                push(
                    &mut events,
                    EvKind::Digit { digit: d },
                    base + d as f32 * digit_scale,
                    0.20 + d as f32 * 0.006,
                    (rng.next_u64() as f32) % TAU,
                );
                push(&mut events, EvKind::Pause, 0.0, 0.12, 0.0);
            }
            push(&mut events, EvKind::Pause, 0.0, 0.55, 0.0);
        }

        self.groups = groups;
        self.call_sign = call_sign;
        self.events = events;
        self.total = t;
        self.ev_idx = 0;
        self.local = 0.0;
    }

    fn audio_at(&self) -> f32 {
        let Some(ev) = self.events.get(self.ev_idx) else {
            return 0.0;
        };
        let l = self.local - ev.start;
        match ev.kind {
            EvKind::Pause => 0.0,
            EvKind::Beep => beep_sample(l, ev.dur),
            EvKind::Letter { letter } => {
                let f0 = ev.pitch * (1.0 + 0.04 * letter as f32);
                syllable(f0, l, ev.dur, ev.phase0)
            }
            EvKind::Digit { digit } => syllable(ev.pitch, l, ev.dur, ev.phase0 + digit as f32),
        }
    }

    fn advance(&mut self, dt: f32) {
        self.local += dt;
        while self.local >= self.total {
            self.local -= self.total;
            self.ev_idx = 0;
        }
        loop {
            match self.events.get(self.ev_idx) {
                Some(ev) if self.local >= ev.start + ev.dur => self.ev_idx += 1,
                _ => break,
            }
        }
        if self.events.is_empty() || self.ev_idx >= self.events.len() {
            self.ev_idx = 0;
        }
    }

    /// 向 `out` 累加 (+=) 基带 IQ 样点；不清零。
    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        let offset = self.freq_hz as f32 - vfo_hz as f32;
        if offset.abs() >= IQ_RATE * 0.5 {
            return;
        }
        let phase_step = TAU * offset / IQ_RATE;
        for value in out {
            let audio = self.audio_at().clamp(-1.0, 1.0);
            self.phase = (self.phase + phase_step).rem_euclid(TAU);
            // AM：载波 + 对称边带，包络可被包络检波解出。
            let env = 0.55 + 0.45 * audio;
            let g = gain * env;
            *value += Complex32::new(g * self.phase.cos(), g * self.phase.sin());
            self.advance(1.0 / IQ_RATE);
        }
    }

    /// 世界 UTC 分钟 0..1439；整点与跨小时会重建节目。
    pub fn set_minute(&mut self, minute: u16) {
        if minute == self.minute {
            return;
        }
        self.minute = minute;
        self.rebuild();
    }

    /// 可抄收事实。
    pub fn key_facts(&self) -> Vec<(String, String)> {
        let group_join = self
            .groups
            .iter()
            .take(2)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        let period = if self.minute.is_multiple_of(60) {
            "整点报头"
        } else {
            "常规数字组"
        };
        vec![
            ("呼号".into(), self.call_sign.clone()),
            ("声线".into(), self.voice.to_string()),
            ("数字组".into(), group_join),
            ("时段".into(), period.into()),
        ]
    }

    /// 当前节目内容一句话描述。
    pub fn content_summary(&self) -> String {
        let g: Vec<&str> = self.groups.iter().take(2).map(String::as_str).collect();
        format!("数字组 {} · {}", g.join(" "), self.voice)
    }
}

/// 音节合成：基频 + 六次谐波 + 升落包络。
fn syllable(f0: f32, local: f32, dur: f32, phase0: f32) -> f32 {
    if local < 0.0 || local > dur {
        return 0.0;
    }
    let env = (std::f32::consts::PI * local / dur).sin().max(0.0).powi(2);
    let mut v = 0.0f32;
    for h in 1..=6 {
        v += (TAU * f0 * h as f32 * local + phase0).sin() / h as f32;
    }
    v / HARM_NORM * env
}

/// 提示音：880 Hz 正弦，带起音/释音包络。
fn beep_sample(local: f32, dur: f32) -> f32 {
    let attack = 0.005;
    let env = (local / attack)
        .min(1.0)
        .min((dur - local) / attack)
        .max(0.0);
    (TAU * 880.0 * local).sin() * env
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREQ: u64 = 7_030_000;

    fn render_station(seed: u32, minute: u16, gain: f32, samples: usize) -> Vec<Complex32> {
        let mut station = NumbersStation::new(FREQ, seed);
        station.set_minute(minute);
        let mut out = vec![Complex32::ZERO; samples];
        station.render(FREQ, gain, &mut out);
        out
    }

    fn fact_value(facts: &[(String, String)], key: &str) -> String {
        facts
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("missing fact {key}"))
    }

    #[test]
    fn render_is_linear_in_gain() {
        let a = render_station(7, 15 * 60, 1.0, 4_800);
        let b = render_station(7, 15 * 60, 2.0, 4_800);
        let mean_a = a.iter().map(|z| z.norm()).sum::<f32>() / a.len() as f32;
        let mean_b = b.iter().map(|z| z.norm()).sum::<f32>() / b.len() as f32;
        let ratio = mean_b / mean_a;
        assert!((ratio - 2.0).abs() < 0.02, "ratio={ratio}");
    }

    #[test]
    fn am_envelope_follows_voice() {
        let gain = 1.0;
        let iq = render_station(11, 15 * 60, gain, (IQ_RATE * 8.0) as usize);
        let mut min_env = f32::INFINITY;
        let mut max_env = 0.0f32;
        for z in &iq {
            let env = z.norm() / gain;
            min_env = min_env.min(env);
            max_env = max_env.max(env);
        }
        // 间隔段包络 ≈ 0.55，语音段抬升，起伏幅度足够被检波分辨。
        assert!(max_env > 0.8, "max_env={max_env}");
        assert!(min_env < 0.55, "min_env={min_env}");
        assert!(max_env - min_env > 0.30, "spread={}", max_env - min_env);
    }

    #[test]
    fn female_and_male_fundamentals_differ() {
        let female = synth_voice_buffer(FEMALE_F0);
        let male = synth_voice_buffer(MALE_F0);
        let f0_f = estimate_f0(&female);
        let f0_m = estimate_f0(&male);
        assert!(f0_f - f0_m > 40.0, "female={f0_f}, male={f0_m}");
    }

    #[test]
    fn groups_are_five_digits_and_change_with_hour() {
        let mut station = NumbersStation::new(FREQ, 7);
        station.set_minute(3 * 60 + 15);
        let g1 = station.groups();
        assert!((10..=14).contains(&g1.len()), "count={}", g1.len());
        for g in &g1 {
            assert_eq!(g.len(), 5);
            assert!(g.chars().all(|c| c.is_ascii_digit()), "group={g}");
        }
        station.set_minute(20 * 60 + 10);
        let g2 = station.groups();
        assert_ne!(g1, g2, "groups should differ across hours");
    }

    #[test]
    fn header_and_regular_minutes_differ() {
        let mut head = NumbersStation::new(FREQ, 5);
        head.set_minute(0);
        let mut regular = NumbersStation::new(FREQ, 5);
        regular.set_minute(30);

        let head_facts = head.key_facts();
        let reg_facts = regular.key_facts();
        assert_eq!(fact_value(&head_facts, "时段"), "整点报头");
        assert_eq!(fact_value(&reg_facts, "时段"), "常规数字组");

        // 整点节目含提示音，常规节目不含；两段输出应明显不同。
        let head_out = render_station(5, 0, 1.0, 9_600);
        let reg_out = render_station(5, 30, 1.0, 9_600);
        let diff: f32 = head_out
            .iter()
            .zip(&reg_out)
            .map(|(a, b)| (a - b).norm_sqr())
            .sum();
        assert!(diff > 1.0, "output too similar: diff={diff}");
    }

    #[test]
    fn facts_match_groups_and_voice() {
        let mut station = NumbersStation::new(FREQ, 42);
        station.set_minute(14 * 60 + 35);
        let facts = station.key_facts();
        let groups = station.groups();
        let joined = format!("{} {}", groups[0], groups[1]);
        assert_eq!(fact_value(&facts, "数字组"), joined);
        assert_eq!(fact_value(&facts, "声线"), station.voice());
        assert!(station.call_sign().starts_with("FB-"));

        let summary = station.content_summary();
        assert!(summary.contains(&groups[0]));
        assert!(summary.contains(&groups[1]));
        assert!(summary.contains(station.voice()));
    }

    fn synth_voice_buffer(f0: f32) -> Vec<f32> {
        let dur = 0.35f32;
        let n = (IQ_RATE * dur) as usize;
        (0..n)
            .map(|i| syllable(f0, i as f32 / IQ_RATE, dur, 0.3))
            .collect()
    }

    /// 自相关估计基频（Hz）。
    fn estimate_f0(x: &[f32]) -> f32 {
        let lo = (IQ_RATE / 300.0) as usize;
        let hi = (IQ_RATE / 80.0) as usize;
        let mut best = f32::NEG_INFINITY;
        let mut best_lag = lo;
        for lag in lo..=hi {
            let mut acc = 0.0f32;
            for i in 0..x.len() - lag {
                acc += x[i] * x[i + lag];
            }
            if acc > best {
                best = acc;
                best_lag = lag;
            }
        }
        IQ_RATE / best_lag as f32
    }
}
