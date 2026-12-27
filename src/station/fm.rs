//! FM 电台：10m 中继 / 27 MHz CB，直接调频（恒定包络）。
//!
//! 程序化语音突发 + 1 kHz roger beep + 静噪尾音，片段间为未调制载波
//! （带极轻 CTCSS 音）。本模块自包含，仅依赖 std 与 num_complex。

use std::f32::consts::{PI, TAU};

use num_complex::Complex32;

/// IQ 采样率（Hz）。
pub const IQ_RATE: f32 = 96_000.0;

/// roger beep 时长（秒）。
const BEEP_LEN: f32 = 0.22;
/// 静噪尾音时长（秒）。
const SQUELCH_LEN: f32 = 0.08;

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

    fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// 由样点序号生成确定性伪噪声，输出约 [-1, 1)。
fn hash_noise(index: u64) -> f32 {
    let mut x = index.wrapping_mul(0x9E3779B97F4A7C15);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58476D1CE4E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D049BB133111EB);
    x ^= x >> 31;
    (x >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

/// FM 电台（10m 中继 / 27 MHz CB）。
pub struct FmStation {
    freq_hz: u64,
    minute: u16,
    phase: f32,
    clock: f32,
    sample: u64,
    deviation: f32,
    channel_kind: &'static str,
    call: &'static str,
    burst_len: f32,
    gap_len: f32,
    syllable_rate: f32,
    pitch_hz: f32,
    ctcss_hz: f32,
}

impl FmStation {
    /// 固定载频 `freq_hz`，`seed` 决定变体（类别、频偏、节目节奏），完全确定。
    pub fn new(freq_hz: u64, seed: u32) -> Self {
        let mut rng = Rng::new(seed as u64);
        let (channel_kind, call) = if seed.is_multiple_of(2) {
            ("10m 中继", "FB-REP")
        } else {
            ("27 MHz CB", "FB-CB")
        };
        let deviation = 3_000.0 + (seed as f32 % 2_000.0);
        let burst_len = 2.0 + rng.next_f32() * 3.0; // 2–5 s 语音突发
        let gap_len = 1.0 + rng.next_f32() * 1.5;
        let syllable_rate = 3.5 + rng.next_f32() * 2.0;
        let pitch_hz = 110.0 + rng.next_f32() * 40.0;
        let ctcss_hz = 120.0 + rng.next_f32() * 30.0;
        Self {
            freq_hz,
            minute: 0,
            phase: 0.0,
            clock: 0.0,
            sample: 0,
            deviation,
            channel_kind,
            call,
            burst_len,
            gap_len,
            syllable_rate,
            pitch_hz,
            ctcss_hz,
        }
    }

    /// 最大频偏（Hz），3–5 kHz，按 seed 确定。
    pub fn deviation_hz(&self) -> f32 {
        self.deviation
    }

    /// 频道类别：`"10m 中继"`（seed 偶）或 `"27 MHz CB"`（seed 奇）。
    pub fn channel_kind(&self) -> &'static str {
        self.channel_kind
    }

    /// 当前内部音频样本，范围 [-1, 1]。`index` 为样点序号，`t` 为秒。
    fn audio_sample(&self, index: u64, t: f32) -> f32 {
        let t = t + self.minute as f32 * 0.37;
        let cycle = self.burst_len + self.gap_len;
        let tm = t.rem_euclid(cycle);
        let beep_start = self.burst_len - BEEP_LEN;
        let sq_start = self.burst_len - SQUELCH_LEN;

        let value = if tm < beep_start {
            // 合成语音音节：基频 + 谐波包络，叠加轻微摩擦噪声。
            let syll = (t * self.syllable_rate).rem_euclid(1.0);
            let env = (PI * syll).sin().max(0.0).powi(2);
            let pitch = self.pitch_hz + 10.0 * (TAU * 0.5 * t).sin();
            let mut voiced = 0.0;
            for h in 1..=8 {
                voiced += (TAU * pitch * h as f32 * t).sin() / h as f32;
            }
            let fricative = hash_noise(index);
            0.30 * env * voiced + 0.10 * env * fricative
        } else if tm < sq_start {
            // 1 kHz roger beep。
            0.95 * (TAU * 1_000.0 * t).sin()
        } else if tm < self.burst_len {
            // 静噪尾音：按时间衰减的噪声 burst。
            let k = (self.burst_len - tm) / SQUELCH_LEN;
            0.55 * hash_noise(index) * k
        } else {
            // 静默载波 + 极轻 CTCSS 音。
            0.12 * (TAU * self.ctcss_hz * t).sin()
        };
        value.clamp(-1.0, 1.0)
    }
}

impl FmStation {
    /// 向 `out` 累加 (+=) 基带 IQ 样点；不清零。恒定包络，峰值 ≈ gain。
    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        let offset = self.freq_hz as f32 - vfo_hz as f32;
        if offset.abs() >= IQ_RATE * 0.5 {
            return;
        }
        let dt = 1.0 / IQ_RATE;
        for value in out {
            let audio = self.audio_sample(self.sample, self.clock);
            let inst = offset + self.deviation * audio;
            self.phase = (self.phase + TAU * inst / IQ_RATE).rem_euclid(TAU);
            *value += Complex32::from_polar(gain, self.phase);
            self.clock += dt;
            self.sample += 1;
        }
    }

    /// 世界 UTC 分钟 0..1439，保存供内容使用。
    pub fn set_minute(&mut self, minute: u16) {
        self.minute = minute;
    }

    /// 可抄收事实。
    pub fn key_facts(&self) -> Vec<(String, String)> {
        vec![
            ("呼号".into(), self.call.into()),
            ("类别".into(), self.channel_kind.into()),
            ("模式".into(), "FM 窄带".into()),
            ("特征".into(), "恒定包络 · 突发语音 · 静噪尾音".into()),
        ]
    }

    /// 当前节目内容一句话描述。
    pub fn content_summary(&self) -> String {
        format!("{} · FM 语音突发 · 呼号 {}", self.channel_kind, self.call)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREQ: u64 = 27_180_000;

    fn render_station(seed: u32, gain: f32, samples: usize) -> Vec<Complex32> {
        let mut station = FmStation::new(FREQ, seed);
        let mut out = vec![Complex32::ZERO; samples];
        station.render(FREQ, gain, &mut out);
        out
    }

    /// 单频点 DFT 幅度平方。
    fn dft_power(iq: &[Complex32], freq_hz: f32, rate: f32) -> f32 {
        let mut re = 0.0f32;
        let mut im = 0.0f32;
        for (n, z) in iq.iter().enumerate() {
            let phase = -TAU * freq_hz * n as f32 / rate;
            re += z.re * phase.cos() - z.im * phase.sin();
            im += z.re * phase.sin() + z.im * phase.cos();
        }
        re * re + im * im
    }

    #[test]
    fn render_is_linear_in_gain() {
        let a = render_station(7, 1.0, 4_800);
        let b = render_station(7, 2.0, 4_800);
        let rms_a = a.iter().map(|z| z.norm()).sum::<f32>() / a.len() as f32;
        let rms_b = b.iter().map(|z| z.norm()).sum::<f32>() / b.len() as f32;
        let ratio = rms_b / rms_a;
        assert!((ratio - 2.0).abs() < 0.02, "ratio={ratio}");
    }

    #[test]
    fn constant_envelope() {
        let gain = 1.37;
        let iq = render_station(11, gain, 9_600);
        let mut min_abs = f32::INFINITY;
        let mut max_abs = 0.0f32;
        for z in &iq {
            let m = z.norm();
            min_abs = min_abs.min(m);
            max_abs = max_abs.max(m);
        }
        assert!(min_abs > gain - 1e-4, "min={min_abs}");
        assert!(max_abs < gain + 1e-4, "max={max_abs}");
        let mean = iq.iter().map(|z| z.norm()).sum::<f32>() / iq.len() as f32;
        let var = iq.iter().map(|z| (z.norm() - mean).powi(2)).sum::<f32>() / iq.len() as f32;
        assert!(var < 1e-8, "var={var}");
    }

    #[test]
    fn instantaneous_frequency_within_deviation() {
        let station = FmStation::new(FREQ, 13);
        let dev = station.deviation_hz();
        let iq = render_station(13, 1.0, 9_600);
        let mut min_f = f32::INFINITY;
        let mut max_f = -f32::INFINITY;
        for w in iq.windows(2) {
            let diff = w[1] * w[0].conj();
            let f = diff.arg() / TAU * IQ_RATE;
            min_f = min_f.min(f);
            max_f = max_f.max(f);
        }
        assert!(min_f >= -dev - 5.0, "min_f={min_f}, dev={dev}");
        assert!(max_f <= dev + 5.0, "max_f={max_f}, dev={dev}");
        // 音频随时间变化，频偏应明显展开。
        assert!(max_f - min_f > dev * 0.9, "spread={}", max_f - min_f);
    }

    #[test]
    fn discriminator_recovers_voice_and_beep() {
        let mut station = FmStation::new(FREQ, 17);
        let n = ((station.burst_len + 0.5) * IQ_RATE).ceil() as usize;
        let mut iq = vec![Complex32::ZERO; n];
        station.render(FREQ, 1.0, &mut iq);

        // 内部参考音频（与 render 同序号、同时刻）。
        let mut reference = Vec::with_capacity(n);
        let mut t = 0.0f32;
        for index in 0..n as u64 {
            reference.push(station.audio_sample(index, t));
            t += 1.0 / IQ_RATE;
        }

        // 正交鉴频：相位差换算瞬时频率，再归一化到音频。
        let mut est = Vec::with_capacity(n);
        est.push(0.0);
        for w in iq.windows(2) {
            let diff = w[1] * w[0].conj();
            let f = diff.arg() / TAU * IQ_RATE;
            est.push(f / station.deviation_hz());
        }

        let mean_est = est.iter().sum::<f32>() / n as f32;
        let mean_ref = reference.iter().sum::<f32>() / n as f32;
        let mut cov = 0.0f32;
        let mut var_e = 0.0f32;
        let mut var_r = 0.0f32;
        for i in 1..n {
            let e = est[i] - mean_est;
            let r = reference[i] - mean_ref;
            cov += e * r;
            var_e += e * e;
            var_r += r * r;
        }
        let corr = cov / (var_e * var_r).sqrt();
        assert!(corr > 0.5, "corr={corr}");

        // beep 窗口内 1 kHz 分量应显著高于相邻频点。
        let t0 = station.burst_len - BEEP_LEN + 0.03;
        let t1 = station.burst_len - SQUELCH_LEN - 0.03;
        let i0 = (t0 * IQ_RATE) as usize;
        let i1 = (t1 * IQ_RATE) as usize;
        let beep_slice = &iq[i0..i1];
        let beep_bin = dft_power(beep_slice, 1_000.0, IQ_RATE);
        let low_bin = dft_power(beep_slice, 500.0, IQ_RATE);
        let high_bin = dft_power(beep_slice, 1_500.0, IQ_RATE);
        assert!(beep_bin > 3.0 * low_bin, "beep={beep_bin}, low={low_bin}");
        assert!(
            beep_bin > 3.0 * high_bin,
            "beep={beep_bin}, high={high_bin}"
        );
    }

    #[test]
    fn channel_kind_and_facts_by_seed() {
        let rep = FmStation::new(FREQ, 0);
        assert_eq!(rep.channel_kind(), "10m 中继");
        let cb = FmStation::new(FREQ, 1);
        assert_eq!(cb.channel_kind(), "27 MHz CB");

        let facts = rep.key_facts();
        assert_eq!(facts[0], ("呼号".to_string(), "FB-REP".to_string()));
        assert_eq!(facts[1], ("类别".to_string(), "10m 中继".to_string()));
        assert_eq!(facts[2], ("模式".to_string(), "FM 窄带".to_string()));
        assert!(facts[3].1.contains("恒定包络"));

        let cb_facts = cb.key_facts();
        assert_eq!(cb_facts[0].1, "FB-CB");
        assert_eq!(cb_facts[1].1, "27 MHz CB");
    }

    #[test]
    fn deterministic_same_seed() {
        let a = render_station(23, 1.0, 4_800);
        let b = render_station(23, 1.0, 4_800);
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b.iter()) {
            assert_eq!(x.re, y.re);
            assert_eq!(x.im, y.im);
        }
    }

    #[test]
    fn content_summary_matches_facts() {
        let station = FmStation::new(FREQ, 4);
        let summary = station.content_summary();
        assert!(summary.contains("10m 中继"));
        assert!(summary.contains("FB-REP"));
        let facts = station.key_facts();
        assert!(summary.contains(&facts[0].1));
        assert!(summary.contains(&facts[1].1));
    }
}
