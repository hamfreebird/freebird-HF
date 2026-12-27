//! OTH 雷达信号：线性 chirp 扫频，周期性斜线 + 静默间隙（架空合成信号）。
//!
//! 一个复载波相对载频的频率在每个周期内从 `-span/2` 线性扫到 `+span/2`，
//! 扫完后静默一段间隙再重来；瀑布上表现为周期性斜线。

use num_complex::Complex32;
use std::f32::consts::TAU;

pub const IQ_RATE: f32 = 96_000.0;

const LIMIT: f32 = IQ_RATE / 2.0;
const FADE_SECS: f32 = 0.005;

/// OTH 雷达台站。参数由 seed 确定性派生：扫速 15–40 kHz/s，扫宽 20–40 kHz，
/// 静默间隙 2–5 s。
pub struct OthRadar {
    freq_hz: u64,
    sweep_rate: f32,
    span: f32,
    gap: f32,
    sweep_dur: f32,
    period: f32,
    t: f32,
    phase: f32,
}

impl OthRadar {
    /// 固定载频 `freq_hz`（Hz），`seed` 决定扫速 / 扫宽 / 间隙等变体。
    pub fn new(freq_hz: u64, seed: u32) -> Self {
        let sweep_rate = 15_000.0 + (seed % 251) as f32 / 250.0 * 25_000.0;
        let span = 20_000.0 + ((seed / 251) % 201) as f32 / 200.0 * 20_000.0;
        let gap = 2.0 + ((seed / 7) % 31) as f32 / 30.0 * 3.0;
        let sweep_dur = span / sweep_rate;
        let period = sweep_dur + gap;
        Self {
            freq_hz,
            sweep_rate,
            span,
            gap,
            sweep_dur,
            period,
            t: 0.0,
            phase: 0.0,
        }
    }

    /// 扫速（Hz/s）。
    pub fn sweep_rate_hz_per_s(&self) -> f32 {
        self.sweep_rate
    }

    /// 扫宽（Hz）。
    pub fn sweep_span_hz(&self) -> f32 {
        self.span
    }

    /// 完整周期（扫频 + 静默间隙），秒。
    pub fn period_secs(&self) -> f32 {
        self.period
    }

    /// 向 `out` 累加基带 IQ 样点；跨调用相位连续。
    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        let offset = self.freq_hz as f32 - vfo_hz as f32;
        let dt = 1.0 / IQ_RATE;
        for value in out.iter_mut() {
            self.t = (self.t + dt) % self.period;
            let cycle = self.t;
            let mut f_inst = offset;
            let mut env = 0.0f32;
            if cycle < self.sweep_dur {
                let f_rel = -self.span * 0.5 + self.sweep_rate * cycle;
                f_inst = offset + f_rel;
                let fade_in = (cycle / FADE_SECS).clamp(0.0, 1.0);
                let fade_out = ((self.sweep_dur - cycle) / FADE_SECS).clamp(0.0, 1.0);
                env = fade_in * fade_out;
            }
            self.phase = (self.phase + TAU * f_inst / IQ_RATE).rem_euclid(TAU);
            if env > 0.0 && f_inst.abs() < LIMIT {
                *value += Complex32::from_polar(gain * env, self.phase);
            }
        }
    }

    /// 世界 UTC 分钟；本信号不依赖时钟。
    pub fn set_minute(&mut self, _minute: u16) {}

    /// 识别题库事实。
    pub fn key_facts(&self) -> Vec<(String, String)> {
        vec![
            (
                "扫速".into(),
                format!("{:.0} kHz/s", self.sweep_rate / 1000.0),
            ),
            ("扫宽".into(), format!("{:.0} kHz", self.span / 1000.0)),
            ("周期".into(), format!("{:.1} s", self.period)),
            ("形态".into(), "线性斜线扫频 · 无语音".into()),
        ]
    }

    /// 节目内容摘要。
    pub fn content_summary(&self) -> String {
        format!(
            "OTH 雷达 · {:.0} kHz/s · {:.0} kHz 扫宽",
            self.sweep_rate / 1000.0,
            self.span / 1000.0
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_secs(r: &mut OthRadar, secs: f32, vfo: u64, gain: f32) -> Vec<Complex32> {
        let n = (secs * IQ_RATE) as usize;
        let mut out = vec![Complex32::ZERO; n];
        for chunk in out.chunks_mut(480) {
            r.render(vfo, gain, chunk);
        }
        out
    }

    fn instant_freq(a: Complex32, b: Complex32) -> f32 {
        let z = b * a.conj();
        z.im.atan2(z.re) * IQ_RATE / TAU
    }

    #[test]
    fn gain_is_linear() {
        let mut a = OthRadar::new(7_000_000, 1234);
        let mut b = OthRadar::new(7_000_000, 1234);
        let va = render_secs(&mut a, 0.3, 7_000_000, 1.0);
        let vb = render_secs(&mut b, 0.3, 7_000_000, 2.0);
        let pa: f32 = va.iter().map(|z| z.norm_sqr()).sum();
        let pb: f32 = vb.iter().map(|z| z.norm_sqr()).sum();
        assert!(pa > 1e-6, "reference energy too small");
        assert!((pb / pa - 4.0).abs() < 0.05, "ratio={}", pb / pa);
    }

    #[test]
    fn sweep_frequency_is_linear_and_centered() {
        let mut r = OthRadar::new(7_000_000, 777);
        let out = render_secs(&mut r, 1.0, 7_000_000, 1.0);

        let mut freq = Vec::with_capacity(out.len());
        for k in 1..out.len() {
            if out[k - 1].norm_sqr() < 1e-6 || out[k].norm_sqr() < 1e-6 {
                freq.push(0.0);
            } else {
                freq.push(instant_freq(out[k - 1], out[k]));
            }
        }
        let n = freq.len();
        let lo = n / 20;
        let hi = 19 * n / 20;
        let f_start = freq[lo];
        let f_end = freq[hi];
        let slope = (f_end - f_start) / ((hi - lo) as f32 / IQ_RATE);

        assert!(
            slope.abs() > r.sweep_rate * 0.95 && slope.abs() < r.sweep_rate * 1.05,
            "slope={} rate={}",
            slope,
            r.sweep_rate
        );
        assert!(f_start < -r.span * 0.3, "f_start={}", f_start);
        assert!(f_end > r.span * 0.3, "f_end={}", f_end);
        assert!(f_start.abs() <= r.span * 0.5 * 1.15);
        assert!(f_end.abs() <= r.span * 0.5 * 1.15);
    }

    #[test]
    fn period_boundary_has_silence_gap() {
        let mut r = OthRadar::new(7_000_000, 42);
        let sweep_n = (r.sweep_dur * IQ_RATE) as usize;
        let gap_n = (r.gap * IQ_RATE) as usize;
        let mut out = vec![Complex32::ZERO; sweep_n + gap_n];
        for chunk in out.chunks_mut(480) {
            r.render(7_000_000, 1.0, chunk);
        }
        assert!(
            out[sweep_n / 2].norm() > 0.5,
            "mid-sweep sample should be alive"
        );
        let silent_end = sweep_n + gap_n - 1000;
        assert!(
            out[sweep_n..silent_end].iter().all(|z| z.norm_sqr() < 1e-9),
            "gap must be silent"
        );
    }

    #[test]
    fn non_sweeping_period_output_is_zero() {
        let mut r = OthRadar::new(7_000_000, 99);
        let sweep_n = (r.sweep_dur * IQ_RATE) as usize;
        let mut warm = vec![Complex32::ZERO; sweep_n + 2 * 480];
        for chunk in warm.chunks_mut(480) {
            r.render(7_000_000, 1.0, chunk);
        }
        let mut gap = vec![Complex32::ZERO; (r.gap * IQ_RATE) as usize];
        for chunk in gap.chunks_mut(480) {
            r.render(7_000_000, 1.0, chunk);
        }
        let half = gap.len() / 2;
        assert!(gap[..half].iter().all(|z| z.norm_sqr() < 1e-9));
    }

    #[test]
    fn emitted_frequency_stays_within_limits() {
        let mut r = OthRadar::new(7_000_000, 5);
        let vfo = 6_960_000; // offset +40 kHz，chirp 上端会越界被停发
        let sweep_dur = r.sweep_dur;
        let out = render_secs(&mut r, sweep_dur + 0.2, vfo, 1.0);
        for (k, z) in out.iter().enumerate() {
            if z.norm_sqr() < 1e-9 {
                continue;
            }
            if k > 0 && out[k - 1].norm_sqr() > 1e-9 {
                let f = instant_freq(out[k - 1], *z);
                assert!(f.abs() < LIMIT, "out-of-band f={}", f);
            }
        }
    }

    #[test]
    fn facts_match_signal() {
        let r = OthRadar::new(7_000_000, 7);
        let facts = r.key_facts();
        assert!(
            facts
                .iter()
                .any(|(k, v)| k == "扫速" && v.contains("kHz/s"))
        );
        assert!(facts.iter().any(|(k, v)| k == "扫宽" && v.contains("kHz")));
        assert!(facts.iter().any(|(k, v)| k == "形态" && v.contains("斜线")));
        assert!(r.content_summary().contains("OTH 雷达"));
    }
}
