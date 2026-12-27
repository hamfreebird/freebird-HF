//! 压制干扰：噪声 / 音乐 / 扫频三类合成干扰（架空原创信号，无外部素材）。

use num_complex::Complex32;
use std::f32::consts::TAU;

pub const IQ_RATE: f32 = 96_000.0;

const LIMIT: f32 = IQ_RATE / 2.0;
const NOISE_BW_ALPHA: f32 = 0.33;
const NOISE_SCALE: f32 = 2.5;
const MUS_CARRIER: f32 = 2_200.0;
const NOTE_DUR: f32 = 0.35;

/// 干扰类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JammerKind {
    Noise,
    Music,
    Sweep,
}

impl JammerKind {
    /// 中文显示名。
    pub fn label(self) -> &'static str {
        match self {
            JammerKind::Noise => "噪声干扰",
            JammerKind::Music => "音乐干扰",
            JammerKind::Sweep => "扫频干扰",
        }
    }
}

/// 全部干扰类型。
pub const ALL: [JammerKind; 3] = [JammerKind::Noise, JammerKind::Music, JammerKind::Sweep];

/// 确定性 xorshift64 PRNG。
#[derive(Clone, Copy, Debug)]
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 11) as f32 / (1u64 << 53) as f32
    }
}

/// 一级低通（one-pole）状态。
#[derive(Clone, Copy, Debug)]
struct OnePole {
    y: f32,
}

impl OnePole {
    fn new() -> Self {
        Self { y: 0.0 }
    }

    fn step(&mut self, x: f32, alpha: f32) -> f32 {
        self.y += alpha * (x - self.y);
        self.y
    }
}

/// 合成音阶（基频 300–800 Hz）。
const SCALE: [f32; 8] = [320.0, 360.0, 400.0, 450.0, 500.0, 560.0, 630.0, 720.0];

/// 压制干扰台站。
pub struct Jammer {
    freq_hz: u64,
    kind: JammerKind,
    t: f32,
    phase: f32,
    rng: Rng,
    lp_re: (OnePole, OnePole),
    lp_im: (OnePole, OnePole),
    note_idx: usize,
    note_t: f32,
    base_f: f32,
    sweep_depth: f32,
    sweep_rate: f32,
}

impl Jammer {
    /// `kind = seed % 3`。
    pub fn new(freq_hz: u64, seed: u32) -> Self {
        let kind = match seed % 3 {
            0 => JammerKind::Noise,
            1 => JammerKind::Music,
            _ => JammerKind::Sweep,
        };
        Self::with_kind(freq_hz, kind, seed)
    }

    /// 指定干扰类型构造。
    pub fn with_kind(freq_hz: u64, kind: JammerKind, seed: u32) -> Self {
        let sweep_depth = 4_000.0 + (seed % 5) as f32 / 4.0 * 4_000.0;
        let sweep_rate = 1.0 + ((seed / 5) % 21) as f32 / 20.0 * 2.0;
        Self {
            freq_hz,
            kind,
            t: 0.0,
            phase: 0.0,
            rng: Rng(seed as u64 | 1),
            lp_re: (OnePole::new(), OnePole::new()),
            lp_im: (OnePole::new(), OnePole::new()),
            note_idx: 0,
            note_t: 0.0,
            base_f: SCALE[0],
            sweep_depth,
            sweep_rate,
        }
    }

    /// 当前干扰类型。
    pub fn kind(&self) -> JammerKind {
        self.kind
    }

    /// 向 `out` 累加基带 IQ 样点；跨调用相位连续。
    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        let offset = self.freq_hz as f32 - vfo_hz as f32;
        let dt = 1.0 / IQ_RATE;
        let audible = offset.abs() < LIMIT;
        for value in out.iter_mut() {
            self.t += dt;
            match self.kind {
                JammerKind::Noise => {
                    if audible {
                        let white_re = self.rng.next_f32() * 2.0 - 1.0;
                        let white_im = self.rng.next_f32() * 2.0 - 1.0;
                        let y1 = self.lp_re.0.step(white_re, NOISE_BW_ALPHA);
                        let re = self.lp_re.1.step(y1, NOISE_BW_ALPHA);
                        let y2 = self.lp_im.0.step(white_im, NOISE_BW_ALPHA);
                        let im = self.lp_im.1.step(y2, NOISE_BW_ALPHA);
                        *value += Complex32::new(gain * re * NOISE_SCALE, gain * im * NOISE_SCALE);
                    }
                }
                JammerKind::Music => {
                    self.note_t += dt;
                    if self.note_t >= NOTE_DUR {
                        self.note_t -= NOTE_DUR;
                        self.note_idx = (self.note_idx + 1) % SCALE.len();
                    }
                    self.base_f = SCALE[self.note_idx];
                    let atk = 0.03;
                    let rel = 0.06;
                    let env = if self.note_t < atk {
                        self.note_t / atk
                    } else if NOTE_DUR - self.note_t < rel {
                        (NOTE_DUR - self.note_t) / rel
                    } else {
                        1.0
                    };
                    if audible {
                        let mut re = 0.0f32;
                        let mut im = 0.0f32;
                        for k in 1..=3usize {
                            let f = MUS_CARRIER + k as f32 * self.base_f;
                            let ph = TAU * f * self.t;
                            let amp = 1.0 / k as f32;
                            re += amp * ph.cos();
                            im += amp * ph.sin();
                        }
                        *value += Complex32::new(gain * env * re * 0.6, gain * env * im * 0.6);
                    }
                }
                JammerKind::Sweep => {
                    let tri = triangle(self.sweep_rate * self.t);
                    let f_rel = self.sweep_depth * tri;
                    let f_inst = offset + f_rel;
                    self.phase = (self.phase + TAU * f_inst / IQ_RATE).rem_euclid(TAU);
                    if audible && f_inst.abs() < LIMIT {
                        *value += Complex32::from_polar(gain, self.phase);
                    }
                }
            }
        }
    }

    /// 世界 UTC 分钟；本信号不依赖时钟。
    pub fn set_minute(&mut self, _minute: u16) {}

    /// 识别题库事实。
    pub fn key_facts(&self) -> Vec<(String, String)> {
        let band = match self.kind {
            JammerKind::Noise => "±6 kHz",
            JammerKind::Music => "2–2.5 kHz",
            JammerKind::Sweep => "±4–8 kHz",
        };
        vec![
            ("类型".into(), self.kind.label().into()),
            ("带宽".into(), band.into()),
            ("特征".into(), "持续强、无信息".into()),
        ]
    }

    /// 节目内容摘要。
    pub fn content_summary(&self) -> String {
        format!("压制干扰 · {} · 持续强无信息", self.kind.label())
    }
}

/// 三角波，输出 [-1, 1]。
fn triangle(x: f32) -> f32 {
    let p = x.rem_euclid(1.0);
    if p < 0.5 {
        p * 4.0 - 1.0
    } else {
        3.0 - p * 4.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_secs(kind: JammerKind, seed: u32, secs: f32, gain: f32) -> Vec<Complex32> {
        let mut j = Jammer::with_kind(7_000_000, kind, seed);
        let n = (secs * IQ_RATE) as usize;
        let mut out = vec![Complex32::ZERO; n];
        for chunk in out.chunks_mut(480) {
            j.render(7_000_000, gain, chunk);
        }
        out
    }

    fn energy(iq: &[Complex32]) -> f32 {
        iq.iter().map(|z| z.norm_sqr()).sum()
    }

    fn instant_freq(a: Complex32, b: Complex32) -> f32 {
        let z = b * a.conj();
        z.im.atan2(z.re) * IQ_RATE / TAU
    }

    fn dft_bin(iq: &[Complex32], bin: usize, n: usize) -> f32 {
        let mut re = 0.0f32;
        let mut im = 0.0f32;
        for (k, &z) in iq.iter().take(n).enumerate() {
            let ang = -TAU * bin as f32 * k as f32 / n as f32;
            let c = ang.cos();
            let s = ang.sin();
            re += z.re * c - z.im * s;
            im += z.re * s + z.im * c;
        }
        re * re + im * im
    }

    #[test]
    fn gain_is_linear() {
        let a = render_secs(JammerKind::Noise, 11, 0.5, 1.0);
        let b = render_secs(JammerKind::Noise, 11, 0.5, 2.0);
        let pa = energy(&a);
        let pb = energy(&b);
        assert!(pa > 1e-6);
        assert!((pb / pa - 4.0).abs() < 0.08, "ratio={}", pb / pa);
    }

    #[test]
    fn all_kinds_render_nonzero() {
        for kind in ALL {
            let iq = render_secs(kind, 5, 0.5, 1.0);
            assert!(energy(&iq) > 1e-4, "kind {:?} silent", kind);
        }
    }

    #[test]
    fn noise_spectrum_is_flat_and_wide() {
        let iq = render_secs(JammerKind::Noise, 23, 0.6, 1.0);
        const N: usize = 512;
        let band = 1..=32usize; // 0–6 kHz
        let mut powers: Vec<f32> = band.clone().map(|b| dft_bin(&iq, b, N)).collect();
        let mean = powers.iter().sum::<f32>() / powers.len() as f32;
        assert!(mean > 1e-6, "noise too weak");
        powers.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = powers[powers.len() / 2];
        let max = powers[powers.len() - 1];
        assert!(max / median < 10.0, "max/median={}", max / median);
        let wide = band
            .clone()
            .filter(|&b| dft_bin(&iq, b, N) > 0.1 * mean)
            .count();
        assert!(
            wide >= (0.7 * powers.len() as f32) as usize,
            "wide bins={}",
            wide
        );
    }

    #[test]
    fn music_has_discrete_peaks() {
        let iq = render_secs(JammerKind::Music, 7, 1.5, 1.0);
        const N: usize = 1024;
        let mut powers: Vec<(usize, f32)> = (0..=64).map(|b| (b, dft_bin(&iq, b, N))).collect();
        let mean = powers.iter().map(|(_, p)| p).sum::<f32>() / powers.len() as f32;
        powers.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        let top = powers[0].1;
        assert!(top / mean > 4.0, "peak/mean={}", top / mean);

        // 当前音符基频 320 Hz，载波 2.2 kHz：峰位于 2520 / 2840 / 3160 Hz。
        let bin_hz = IQ_RATE / N as f32;
        for expect in [2_520.0, 2_840.0, 3_160.0] {
            let bin = (expect / bin_hz).round() as usize;
            let p = dft_bin(&iq, bin, N);
            assert!(
                p > mean,
                "harmonic near {expect} Hz missing: p={p} mean={mean}"
            );
        }
    }

    #[test]
    fn sweep_frequency_is_periodic_and_bounded() {
        let iq = render_secs(JammerKind::Sweep, 13, 1.0, 1.0);
        let mut freqs: Vec<f32> = Vec::with_capacity(iq.len() - 1);
        for k in 1..iq.len() {
            if iq[k - 1].norm_sqr() < 1e-6 || iq[k].norm_sqr() < 1e-6 {
                freqs.push(0.0);
            } else {
                freqs.push(instant_freq(iq[k - 1], iq[k]));
            }
        }
        let lo = freqs.iter().cloned().fold(f32::INFINITY, f32::min);
        let hi = freqs.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let j = Jammer::with_kind(7_000_000, JammerKind::Sweep, 13);
        let depth = j.sweep_depth;
        assert!(lo < -0.8 * depth, "lo={} depth={}", lo, depth);
        assert!(hi > 0.8 * depth, "hi={} depth={}", hi, depth);
        assert!(lo.abs() <= depth * 1.05 && hi.abs() <= depth * 1.05);
        // 瞬时频率必须随时间变化（非恒定单音）。
        let spread = hi - lo;
        assert!(spread > 1.6 * depth * 0.8);
    }

    #[test]
    fn kind_from_seed_mod_three() {
        for seed in 0..=6u32 {
            let j = Jammer::new(7_000_000, seed);
            let expected = match seed % 3 {
                0 => JammerKind::Noise,
                1 => JammerKind::Music,
                _ => JammerKind::Sweep,
            };
            assert_eq!(j.kind(), expected, "seed={seed}");
        }
    }

    #[test]
    fn facts_match_signal() {
        let j = Jammer::with_kind(7_000_000, JammerKind::Noise, 1);
        let facts = j.key_facts();
        assert!(facts.iter().any(|(k, v)| k == "类型" && v == "噪声干扰"));
        assert!(
            facts
                .iter()
                .any(|(k, v)| k == "特征" && v.contains("无信息"))
        );
        assert!(j.content_summary().contains("压制干扰"));
        assert!(j.content_summary().contains("噪声干扰"));
    }
}
