//! M7 授时台（BPM 风格，架空名「契约授时台」）：标准频率载波 + 秒脉冲
//! + 整分长脉冲 + 每 10 秒一次的程序化语音报时。本模块自包含，仅依赖 std 与 num_complex。

use std::f32::consts::TAU;

use num_complex::Complex32;

/// IQ 采样率（Hz）。
pub const IQ_RATE: f32 = 96_000.0;

/// 秒脉冲宽度（s）。
const SECOND_PULSE: f32 = 0.010;
/// 整分标记长脉冲宽度（s）。
const MINUTE_PULSE: f32 = 0.300;
/// 脉冲音频频率（Hz）。
const PULSE_HZ: f32 = 1_000.0;
/// 语音报时所在的秒边界（每 10 秒）。
const ANNOUNCE_SECS: [u32; 5] = [10, 20, 30, 40, 50];
/// 报时音节时长（s）。
const SYLLABLE_DUR: f32 = 0.18;
/// 音节间隔（s）。
const SYLLABLE_GAP: f32 = 0.07;
/// 报时音节总数（HH MM 四位数字）。
const SYLLABLE_COUNT: usize = 4;

/// 授时台。
pub struct TimeStation {
    freq_hz: u64,
    minute: u16,
    phase: f32,
    /// 当前分钟内的秒数（0..60）。
    pos: f32,
    last_sec: i64,
    pulse_count: u64,
    /// 报时语音基频（Hz），由 seed 微调。
    voice_base: f32,
}

impl TimeStation {
    /// 固定标准频率 `freq_hz`，`seed` 决定报时语音基频变体。
    pub fn new(freq_hz: u64, seed: u32) -> Self {
        Self {
            freq_hz,
            minute: 0,
            phase: 0.0,
            pos: 0.0,
            last_sec: 0,
            pulse_count: 0,
            voice_base: 155.0 + (seed % 5) as f32,
        }
    }

    /// 自上次构建以来发出的秒脉冲计数（含整分长脉冲）。
    pub fn pulse_count(&self) -> u64 {
        self.pulse_count
    }

    /// 报时内容（四位数字：HH 十位 / HH 个位 / MM 十位 / MM 个位）。
    fn announce_digits(&self) -> [u32; 4] {
        let hh = (self.minute / 60) as u32;
        let mm = (self.minute % 60) as u32;
        [hh / 10, hh % 10, mm / 10, mm % 10]
    }

    fn audio_at(&self) -> f32 {
        let s = self.pos.floor() as i64;
        let f = self.pos - s as f32;
        let whole_minute = self.minute.is_multiple_of(60);

        let mut audio = 0.0f32;
        if s == 0 && whole_minute && f < MINUTE_PULSE {
            // 整分标记：300 ms 长脉冲。
            audio = pulse_1k(f, MINUTE_PULSE);
        } else if f < SECOND_PULSE {
            // 每秒边界 10 ms 短脉冲。
            audio = pulse_1k(f, SECOND_PULSE);
        }

        // 每 10 秒一次程序化语音报时。
        for a in ANNOUNCE_SECS {
            let local = self.pos - a as f32;
            let window =
                SYLLABLE_COUNT as f32 * SYLLABLE_DUR + (SYLLABLE_COUNT - 1) as f32 * SYLLABLE_GAP;
            if local < 0.0 || local >= window {
                continue;
            }
            let slot = SYLLABLE_DUR + SYLLABLE_GAP;
            let idx = (local / slot) as usize;
            if idx >= SYLLABLE_COUNT {
                continue;
            }
            let dl = local - idx as f32 * slot;
            if dl < SYLLABLE_DUR {
                let digits = self.announce_digits();
                let d = digits[idx];
                let f0 = self.voice_base + d as f32 * 5.0;
                audio = audio.max(syllable(f0, dl, SYLLABLE_DUR, 0.0));
            }
        }

        audio.clamp(-1.0, 1.0)
    }

    /// 向 `out` 累加 (+=) 基带 IQ 样点；不清零。
    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        let offset = self.freq_hz as f32 - vfo_hz as f32;
        if offset.abs() >= IQ_RATE * 0.5 {
            return;
        }
        let phase_step = TAU * offset / IQ_RATE;
        for value in out {
            let audio = self.audio_at();
            self.phase = (self.phase + phase_step).rem_euclid(TAU);
            // AM：脉冲间隙保持载波，包络 0.6；脉冲段抬升至 1.0。
            let env = 0.6 + 0.4 * audio;
            let g = gain * env;
            *value += Complex32::new(g * self.phase.cos(), g * self.phase.sin());

            self.pos += 1.0 / IQ_RATE;
            let s = self.pos.floor() as i64;
            if s != self.last_sec {
                self.pulse_count = self.pulse_count.saturating_add(1);
                self.last_sec = s;
            }
            if self.pos >= 60.0 {
                self.pos -= 60.0;
                self.last_sec = 0;
            }
        }
    }

    /// 世界 UTC 分钟 0..1439；报时内容随之同步。
    pub fn set_minute(&mut self, minute: u16) {
        self.minute = minute;
        self.pos = 0.0;
        self.last_sec = 0;
    }

    /// 可抄收事实。
    pub fn key_facts(&self) -> Vec<(String, String)> {
        let hh = self.minute / 60;
        let mm = self.minute % 60;
        vec![
            ("呼号".into(), "FB-TIME".into()),
            ("报时".into(), format!("UTC {:02}:{:02}", hh, mm)),
            (
                "频率".into(),
                format!("{:.3} MHz 标准频率", self.freq_hz as f32 / 1e6),
            ),
            ("脉冲".into(), "每秒 10 ms · 整分 300 ms".into()),
        ]
    }

    /// 当前节目内容一句话描述。
    pub fn content_summary(&self) -> String {
        let hh = self.minute / 60;
        let mm = self.minute % 60;
        format!("UTC {:02}:{:02} · 秒脉冲 + 语音报时", hh, mm)
    }
}

/// 1 kHz 脉冲正弦，带起音/释音包络。
fn pulse_1k(t: f32, dur: f32) -> f32 {
    let attack = 0.002;
    let env = (t / attack).min(1.0).min((dur - t) / attack).max(0.0);
    (TAU * PULSE_HZ * t).sin() * env
}

/// 报时音节：基频 + 六次谐波 + 升落包络。
fn syllable(f0: f32, local: f32, dur: f32, phase0: f32) -> f32 {
    if local < 0.0 || local > dur {
        return 0.0;
    }
    let env = (std::f32::consts::PI * local / dur).sin().max(0.0).powi(2);
    let mut v = 0.0f32;
    for h in 1..=6 {
        v += (TAU * f0 * h as f32 * local + phase0).sin() / h as f32;
    }
    v / 2.45 * env
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREQ: u64 = 5_000_000;

    fn render_station(minute: u16, gain: f32, seconds: f32) -> Vec<Complex32> {
        let mut station = TimeStation::new(FREQ, 9);
        station.set_minute(minute);
        let n = (IQ_RATE * seconds) as usize;
        let mut out = vec![Complex32::ZERO; n];
        station.render(FREQ, gain, &mut out);
        out
    }

    /// 包络（除以增益）。
    fn envelope(iq: &[Complex32], gain: f32) -> Vec<f32> {
        iq.iter().map(|z| z.norm() / gain).collect()
    }

    /// 短时滑动平均，平滑掉音频速率的包络波纹，便于检脉冲门限。
    fn smooth(env: &[f32], win: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; env.len()];
        let mut acc = 0.0f32;
        for (i, &v) in env.iter().enumerate() {
            acc += v;
            if i >= win {
                acc -= env[i - win];
            }
            let n = (i + 1).min(win);
            out[i] = acc / n as f32;
        }
        out
    }

    /// 解调音频：由包络还原调制信号并取绝对值（模拟包络检波）。
    fn demod(env: &[f32]) -> Vec<f32> {
        env.iter().map(|e| ((e - 0.6) / 0.4).abs()).collect()
    }

    /// 枚举检波后超过阈值的脉冲起点（秒）。
    fn pulse_starts(env: &[f32], thresh: f32) -> Vec<f32> {
        let audio = demod(env);
        let smooth = smooth(&audio, (IQ_RATE * 0.004) as usize);
        let mut starts = Vec::new();
        let mut i = 0;
        while i < smooth.len() {
            if smooth[i] > thresh {
                starts.push(i as f32 / IQ_RATE);
                while i < smooth.len() && smooth[i] > thresh {
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
        starts
    }

    /// 枚举检波后超过阈值的脉冲段长度（秒）。
    fn pulse_widths(env: &[f32], thresh: f32) -> Vec<f32> {
        let audio = demod(env);
        let smooth = smooth(&audio, (IQ_RATE * 0.004) as usize);
        let mut widths = Vec::new();
        let mut i = 0;
        while i < smooth.len() {
            if smooth[i] > thresh {
                let start = i;
                while i < smooth.len() && smooth[i] > thresh {
                    i += 1;
                }
                widths.push((i - start) as f32 / IQ_RATE);
            } else {
                i += 1;
            }
        }
        widths
    }

    /// Goertzel 单频点功率。
    fn goertzel_power(x: &[f32], freq: f32, rate: f32) -> f32 {
        let coeff = 2.0 * (TAU * freq / rate).cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &v in x {
            let s0 = v + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - coeff * s1 * s2
    }

    #[test]
    fn render_is_linear_in_gain() {
        let a = render_station(35, 1.0, 0.5);
        let b = render_station(35, 2.0, 0.5);
        let mean_a = a.iter().map(|z| z.norm()).sum::<f32>() / a.len() as f32;
        let mean_b = b.iter().map(|z| z.norm()).sum::<f32>() / b.len() as f32;
        let ratio = mean_b / mean_a;
        assert!((ratio - 2.0).abs() < 0.02, "ratio={ratio}");
    }

    #[test]
    fn second_pulses_are_one_second_apart() {
        let gain = 1.0;
        let iq = render_station(35, gain, 2.0);
        let env = envelope(&iq, gain);
        let starts = pulse_starts(&env, 0.30);
        assert!(starts.len() >= 2, "starts={starts:?}");
        for pair in starts.windows(2) {
            let gap = pair[1] - pair[0];
            assert!((gap - 1.0).abs() < 0.002, "gap={gap}");
        }
    }

    #[test]
    fn minute_marker_is_longer_than_second_pulse() {
        // 整分边界：300 ms 长脉冲。
        let whole = render_station(0, 1.0, 0.6);
        let whole_env = envelope(&whole, 1.0);
        let widths = pulse_widths(&whole_env, 0.30);
        assert!(!widths.is_empty(), "no pulse at minute boundary");
        assert!(
            (widths[0] - MINUTE_PULSE).abs() < 0.03,
            "width={}",
            widths[0]
        );

        // 常规分钟：10 ms 短脉冲。
        let regular = render_station(35, 1.0, 1.0);
        let reg_env = envelope(&regular, 1.0);
        let reg_widths = pulse_widths(&reg_env, 0.30);
        assert!(!reg_widths.is_empty());
        assert!(
            reg_widths[0] < SECOND_PULSE + 0.004,
            "width={}",
            reg_widths[0]
        );
        assert!(widths[0] > reg_widths[0] * 5.0);
    }

    #[test]
    fn pulse_is_one_kilohertz() {
        let gain = 1.0;
        let iq = render_station(35, gain, 1.0);
        let env = envelope(&iq, gain);
        // 取第一个脉冲内部的样点（0.0015–0.005 s）。
        let lo = (IQ_RATE * 0.0015) as usize;
        let hi = (IQ_RATE * 0.005) as usize;
        let audio: Vec<f32> = env[lo..hi].iter().map(|e| (e - 0.6) / 0.4).collect();
        let p1k = goertzel_power(&audio, PULSE_HZ, IQ_RATE);
        let p500 = goertzel_power(&audio, 500.0, IQ_RATE);
        let p1500 = goertzel_power(&audio, 1_500.0, IQ_RATE);
        assert!(p1k > 5.0 * p500, "p1k={p1k}, p500={p500}");
        assert!(p1k > 5.0 * p1500, "p1k={p1k}, p1500={p1500}");
    }

    #[test]
    fn carrier_holds_in_pulse_gaps() {
        let gain = 1.37;
        let iq = render_station(35, gain, 1.0);
        let mut gap_env = Vec::new();
        for (i, z) in iq.iter().enumerate() {
            let t = i as f32 / IQ_RATE;
            let f = t - t.floor();
            if f > 0.05 && f < 0.09 {
                gap_env.push(z.norm());
            }
        }
        assert!(!gap_env.is_empty());
        for m in &gap_env {
            assert!((m / gain - 0.6).abs() < 0.03, "env={m}");
        }
    }

    #[test]
    fn facts_utc_follows_minute() {
        let mut station = TimeStation::new(FREQ, 3);
        station.set_minute(14 * 60 + 35);
        let facts = station.key_facts();
        let get = |key: &str| {
            facts
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert_eq!(get("呼号"), "FB-TIME");
        assert_eq!(get("报时"), "UTC 14:35");
        assert_eq!(get("频率"), "5.000 MHz 标准频率");
        assert_eq!(get("脉冲"), "每秒 10 ms · 整分 300 ms");
        assert_eq!(station.content_summary(), "UTC 14:35 · 秒脉冲 + 语音报时");

        station.set_minute(3 * 60 + 5);
        let facts2 = station.key_facts();
        assert_eq!(facts2[1].1, "UTC 03:05");
        assert!(station.content_summary().contains("UTC 03:05"));
    }

    #[test]
    fn announcement_voice_present_at_ten_second_marks() {
        let iq = render_station(35, 1.0, 12.0);
        let env = envelope(&iq, 1.0);
        let mut voiced = 0usize;
        for (i, &e) in env.iter().enumerate() {
            let t = i as f32 / IQ_RATE;
            if (10.0..11.0).contains(&t) && e > 0.65 {
                voiced += 1;
            }
        }
        assert!(voiced > 200, "voiced samples={voiced}");
    }
}
