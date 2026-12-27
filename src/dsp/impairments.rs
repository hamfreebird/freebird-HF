//! 接收机干扰模型：I/Q 镜像、三阶互调、邻道溅射、脉冲静电。
//!
//! 顺序固定：镜像 → 互调 → 邻道溅射 → 脉冲。跨块状态连续、结果确定性。
//! 本模块自包含，仅依赖 std 与 num_complex::Complex32。

use std::f32::consts::TAU;

use num_complex::Complex32;

/// 干扰配置。`f32::INFINITY` 或 `<= 0` 表示关闭对应模型。
#[derive(Clone, Copy, Debug)]
pub struct ImpairmentConfig {
    /// I/Q 镜像抑制（dB）。
    pub image_reject_db: f32,
    /// 脉冲静电平均到达率（次/秒）；0 关闭。
    pub pulse_rate_per_sec: f32,
    /// 脉冲峰值（相对底噪量级）。
    pub pulse_amplitude: f32,
    /// 三阶截点（相对强音 dB）；`f32::INFINITY` 关闭。
    pub intermod_iip3_rel_db: f32,
    /// 邻道溅射相对强音的线性幅度；0 关闭。
    pub adjacent_rel: f32,
}

impl Default for ImpairmentConfig {
    fn default() -> Self {
        Self {
            image_reject_db: 28.0,
            pulse_rate_per_sec: 0.4,
            pulse_amplitude: 0.8,
            intermod_iip3_rel_db: 18.0,
            adjacent_rel: 0.04,
        }
    }
}

/// 互调产物相位状态（按当前产物列表逐一对齐）。
#[derive(Clone, Debug, Default)]
pub struct IntermodPhases {
    pub phases: Vec<f32>,
}

/// 邻道溅射相位状态（载波、1 kHz 调制、上下边带）。
#[derive(Clone, Debug, Default)]
pub struct AdjacentPhases {
    pub carrier: Vec<f32>,
    pub modulator: Vec<f32>,
    pub upper: Vec<f32>,
    pub lower: Vec<f32>,
}

/// 单个未衰减完的宽带脉冲。
#[derive(Clone, Debug)]
pub struct PulseEntry {
    pub amp: f32,
    pub tau: f32,
    pub phase: f32,
}

/// 脉冲静电状态：PRNG 与活动脉冲列表，跨块连续。
#[derive(Clone, Debug)]
pub struct PulseState {
    pub rng: u64,
    pub pulses: Vec<PulseEntry>,
}

impl Default for PulseState {
    fn default() -> Self {
        Self {
            rng: 0x1234_5678_9ABC_DEF0,
            pulses: Vec::new(),
        }
    }
}

/// 接收机干扰模型。
pub struct Impairments {
    intermod: IntermodPhases,
    adjacent: AdjacentPhases,
    pulse: PulseState,
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn next_f32(rng: &mut u64) -> f32 {
    (xorshift64(rng) >> 40) as f32 / (1u64 << 24) as f32
}

impl Impairments {
    /// 以种子构造模型；相同种子产生相同干扰序列。
    pub fn new(seed: u64) -> Self {
        let mut pulse_rng = seed;
        let pulse = PulseState {
            rng: splitmix64(&mut pulse_rng),
            pulses: Vec::new(),
        };
        Self {
            intermod: IntermodPhases::default(),
            adjacent: AdjacentPhases::default(),
            pulse,
        }
    }

    /// 按固定顺序向整块 IQ 叠加干扰：镜像 → 互调 → 邻道溅射 → 脉冲。
    pub fn apply(
        &mut self,
        iq: &mut [Complex32],
        vfo_hz: f64,
        sample_rate: f32,
        tones: &[(f64, f32)],
        cfg: &ImpairmentConfig,
    ) {
        apply_image(iq, cfg.image_reject_db);
        add_intermod(
            iq,
            vfo_hz,
            sample_rate,
            tones,
            cfg.intermod_iip3_rel_db,
            &mut self.intermod,
        );
        add_adjacent_splatter(
            iq,
            vfo_hz,
            sample_rate,
            tones,
            cfg.adjacent_rel,
            &mut self.adjacent,
        );
        add_pulse_noise(
            iq,
            &mut self.pulse,
            cfg.pulse_rate_per_sec,
            cfg.pulse_amplitude,
            sample_rate,
        );
    }
}

/// I/Q 不平衡：每个样点叠加 `alpha * conj(z)`，`alpha = 10^(-reject_db/20)`。
pub fn apply_image(iq: &mut [Complex32], reject_db: f32) {
    if !reject_db.is_finite() || reject_db <= 0.0 {
        return;
    }
    let alpha = 10f32.powf(-reject_db / 20.0);
    for z in iq.iter_mut() {
        *z += alpha * z.conj();
    }
}

/// 选取带宽内、幅度显著的强音（相对 vfo 的频偏与线性幅度）。
fn active_tones(tones: &[(f64, f32)], vfo_hz: f64, half_band: f64) -> Vec<(f64, f32)> {
    let amps: Vec<f32> = tones.iter().map(|(_, a)| *a).collect();
    let max_amp = amps.iter().copied().fold(0.0f32, f32::max);
    if max_amp <= 0.0 {
        return Vec::new();
    }
    tones
        .iter()
        .map(|(f, a)| (f - vfo_hz, *a))
        .filter(|(off, a)| off.abs() <= half_band && *a > 0.02 * max_amp)
        .collect()
}

/// 三阶互调：2f1−f2、2f2−f1，三音时另加 f1+f2−f3。产物只落在基带带宽内。
pub fn add_intermod(
    iq: &mut [Complex32],
    vfo_hz: f64,
    sample_rate: f32,
    tones: &[(f64, f32)],
    iip3_rel_db: f32,
    phases: &mut IntermodPhases,
) {
    if !iip3_rel_db.is_finite() || iip3_rel_db <= 0.0 {
        return;
    }
    let half_band = sample_rate as f64 / 2.0;
    let active = active_tones(tones, vfo_hz, half_band);
    if active.len() < 2 {
        return;
    }
    let a_ref = active.iter().map(|(_, a)| *a).fold(0.0f32, f32::max);
    let backoff = 10f32.powf(iip3_rel_db / 10.0);

    let mut products: Vec<(f64, f32)> = Vec::new();
    let n = active.len();
    for i in 0..n {
        for j in (i + 1)..n {
            let (oi, ai) = active[i];
            let (oj, aj) = active[j];
            let b = a_ref * (ai / a_ref) * (aj / a_ref) / backoff;
            for p in [2.0 * oi - oj, 2.0 * oj - oi] {
                if p.abs() <= half_band {
                    products.push((p, b));
                }
            }
        }
    }
    if n >= 3 {
        for i in 0..n {
            for j in (i + 1)..n {
                for k in (j + 1)..n {
                    let p = active[i].0 + active[j].0 - active[k].0;
                    if p.abs() <= half_band {
                        let b = a_ref
                            * (active[i].1 / a_ref)
                            * (active[j].1 / a_ref)
                            * (active[k].1 / a_ref)
                            / backoff;
                        products.push((p, b));
                    }
                }
            }
        }
    }

    if phases.phases.len() != products.len() {
        phases.phases.resize(products.len(), 0.0);
    }
    let rate = sample_rate as f64;
    for z in iq.iter_mut() {
        for (k, &(p, b)) in products.iter().enumerate() {
            phases.phases[k] = (phases.phases[k] + TAU * (p / rate) as f32).rem_euclid(TAU);
            *z += Complex32::from_polar(b, phases.phases[k]);
        }
    }
}

/// 邻道溅射：对频偏 5–15 kHz 的强音叠加 AM 污染（载波 + 1 kHz 调制 + 弱边带）。
pub fn add_adjacent_splatter(
    iq: &mut [Complex32],
    vfo_hz: f64,
    sample_rate: f32,
    tones: &[(f64, f32)],
    rel: f32,
    phases: &mut AdjacentPhases,
) {
    if rel <= 0.0 {
        return;
    }
    let half_band = sample_rate as f64 / 2.0;
    let active: Vec<(f64, f32)> = tones
        .iter()
        .map(|(f, a)| (f - vfo_hz, *a))
        .filter(|(off, _)| off.abs() >= 5_000.0 && off.abs() <= 15_000.0 && off.abs() <= half_band)
        .collect();
    if active.is_empty() {
        return;
    }
    if phases.carrier.len() != active.len() {
        phases.carrier.resize(active.len(), 0.0);
        phases.modulator.resize(active.len(), 0.0);
        phases.upper.resize(active.len(), 0.0);
        phases.lower.resize(active.len(), 0.0);
    }
    let rate = sample_rate as f64;
    let side = 1_200.0_f64;
    for z in iq.iter_mut() {
        for (k, &(off, a)) in active.iter().enumerate() {
            let b = rel * a;
            phases.carrier[k] = (phases.carrier[k] + TAU * (off / rate) as f32).rem_euclid(TAU);
            phases.modulator[k] =
                (phases.modulator[k] + TAU * 1_000.0 / rate as f32).rem_euclid(TAU);
            phases.upper[k] =
                (phases.upper[k] + TAU * ((off + side) / rate) as f32).rem_euclid(TAU);
            phases.lower[k] =
                (phases.lower[k] + TAU * ((off - side) / rate) as f32).rem_euclid(TAU);
            let env = 1.0 + 0.5 * phases.modulator[k].cos();
            *z += Complex32::from_polar(b * env, phases.carrier[k]);
            *z += Complex32::from_polar(b * 0.25, phases.upper[k]);
            *z += Complex32::from_polar(b * 0.25, phases.lower[k]);
        }
    }
}

/// 脉冲静电：泊松到达的宽带指数衰减脉冲，跨块保持未衰减脉冲。
pub fn add_pulse_noise(
    iq: &mut [Complex32],
    state: &mut PulseState,
    rate_per_sec: f32,
    amplitude: f32,
    sample_rate: f32,
) {
    if rate_per_sec <= 0.0 || amplitude <= 0.0 {
        return;
    }
    let p_arrival = 1.0f32 - (-rate_per_sec / sample_rate).exp();
    let dt = 1.0 / sample_rate;
    for z in iq.iter_mut() {
        for pulse in state.pulses.iter_mut() {
            pulse.amp *= (-dt / pulse.tau).exp();
            *z += Complex32::from_polar(pulse.amp, pulse.phase);
        }
        state.pulses.retain(|p| p.amp > 1e-4);

        if next_f32(&mut state.rng) < p_arrival {
            let amp_jitter = 0.6 + 0.8 * next_f32(&mut state.rng);
            let tau = 0.5e-3 + 1.5e-3 * next_f32(&mut state.rng);
            let phase = TAU * next_f32(&mut state.rng);
            state.pulses.push(PulseEntry {
                amp: amplitude * amp_jitter,
                tau,
                phase,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 96_000.0;
    const N: usize = 1_920;

    fn tone(n: usize, freq_hz: f64, amp: f32) -> Complex32 {
        let phase = std::f64::consts::TAU * freq_hz * n as f64 / RATE as f64;
        Complex32::from_polar(amp, phase as f32)
    }

    fn make_iq(tones: &[(f64, f32)]) -> Vec<Complex32> {
        (0..N)
            .map(|n| {
                let mut z = Complex32::ZERO;
                for &(f, a) in tones {
                    z += tone(n, f, a);
                }
                z
            })
            .collect()
    }

    /// 单频点 DFT 幅度估计。
    fn dft_amp(iq: &[Complex32], freq_hz: f64) -> f32 {
        let mut re = 0.0f32;
        let mut im = 0.0f32;
        for (n, z) in iq.iter().enumerate() {
            let phase = -std::f64::consts::TAU * freq_hz * n as f64 / RATE as f64;
            re += z.re * (phase as f32).cos() - z.im * (phase as f32).sin();
            im += z.re * (phase as f32).sin() + z.im * (phase as f32).cos();
        }
        (re * re + im * im).sqrt() / iq.len() as f32
    }

    #[test]
    fn image_rejection_matches_db() {
        let mut iq = make_iq(&[(3_000.0, 1.0)]);
        apply_image(&mut iq, 28.0);
        let main = dft_amp(&iq, 3_000.0);
        let image = dft_amp(&iq, -3_000.0);
        let db = 20.0 * (main / image).log10();
        assert!((db - 28.0).abs() < 1.5, "db={db}");
    }

    #[test]
    fn image_disabled_leaves_iq_unchanged() {
        let mut infinite = make_iq(&[(3_000.0, 1.0)]);
        let original = infinite.clone();
        apply_image(&mut infinite, f32::INFINITY);
        assert_eq!(infinite, original);

        let mut non_positive = make_iq(&[(3_000.0, 1.0)]);
        apply_image(&mut non_positive, -6.0);
        assert_eq!(non_positive, original);
    }

    #[test]
    fn intermod_two_tone_products_present() {
        let vfo = 100_000.0;
        let tones = [(vfo + 1_500.0, 1.0), (vfo + 2_200.0, 1.0)];
        let mut iq = make_iq(&[(1_500.0, 1.0), (2_200.0, 1.0)]);
        let mut phases = IntermodPhases::default();
        add_intermod(&mut iq, vfo, RATE, &tones, 18.0, &mut phases);

        let fundamental = dft_amp(&iq, 1_500.0);
        let product_low = dft_amp(&iq, 800.0); // 2*1500-2200
        let product_high = dft_amp(&iq, 2_900.0); // 2*2200-1500
        assert!(product_low > 1e-4, "low={product_low}");
        assert!(product_high > 1e-4, "high={product_high}");
        // 产物弱于强音 20 dB 以上（幅度比 < 0.1）。
        assert!(
            product_low < 0.1 * fundamental,
            "low={product_low}, f={fundamental}"
        );
        assert!(product_high < 0.1 * fundamental, "high={product_high}");
    }

    #[test]
    fn intermod_three_tone_product() {
        let vfo = 100_000.0;
        let tones = [
            (vfo + 1_500.0, 1.0),
            (vfo + 2_200.0, 1.0),
            (vfo + 3_000.0, 1.0),
        ];
        let mut iq = make_iq(&[(1_500.0, 1.0), (2_200.0, 1.0), (3_000.0, 1.0)]);
        let mut phases = IntermodPhases::default();
        add_intermod(&mut iq, vfo, RATE, &tones, 18.0, &mut phases);
        // f1 + f2 - f3 = 700 Hz
        let product = dft_amp(&iq, 700.0);
        let fundamental = dft_amp(&iq, 1_500.0);
        assert!(product > 1e-4, "product={product}");
        assert!(product < 0.1 * fundamental);
    }

    #[test]
    fn adjacent_splatter_only_at_offset() {
        let vfo = 100_000.0;
        let tones = [(vfo + 8_000.0, 1.0)];
        let mut iq = make_iq(&[(8_000.0, 1.0)]);
        let mut phases = AdjacentPhases::default();
        add_adjacent_splatter(&mut iq, vfo, RATE, &tones, 0.04, &mut phases);

        let at_offset = dft_amp(&iq, 8_000.0);
        let near_dc = dft_amp(&iq, 200.0);
        assert!(at_offset > 0.02, "offset={at_offset}");
        assert!(near_dc < 1e-3, "dc={near_dc}");
    }

    #[test]
    fn pulse_noise_has_high_kurtosis() {
        let mut state = PulseState::default();
        let samples = (RATE * 2.0) as usize;
        let mut iq = vec![Complex32::ZERO; samples];
        add_pulse_noise(&mut iq, &mut state, 2.0, 0.8, RATE);

        let real: Vec<f32> = iq.iter().map(|z| z.re).collect();
        let mean = real.iter().sum::<f32>() / real.len() as f32;
        let m2 = real.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / real.len() as f32;
        let m4 = real.iter().map(|x| (x - mean).powi(4)).sum::<f32>() / real.len() as f32;
        let kurtosis = m4 / m2.powi(2);
        // 高斯信号峭度约 3，脉冲尖峰显著抬高。
        assert!(kurtosis > 6.0, "kurtosis={kurtosis}");
    }

    #[test]
    fn deterministic_same_seed() {
        let vfo = 100_000.0;
        let tones = [(vfo + 1_500.0, 1.0), (vfo + 8_000.0, 0.8)];
        let cfg = ImpairmentConfig::default();

        let iq_tones = [(1_500.0, 1.0), (8_000.0, 0.8)];
        let mut first = make_iq(&iq_tones);
        let mut model_a = Impairments::new(42);
        model_a.apply(&mut first, vfo, RATE, &tones, &cfg);

        let mut second = make_iq(&iq_tones);
        let mut model_b = Impairments::new(42);
        model_b.apply(&mut second, vfo, RATE, &tones, &cfg);

        assert_eq!(first.len(), second.len());
        for (a, b) in first.iter().zip(second.iter()) {
            assert_eq!(a.re, b.re);
            assert_eq!(a.im, b.im);
        }
    }

    #[test]
    fn disabled_config_leaves_iq_unchanged() {
        let vfo = 100_000.0;
        let tones = [(vfo + 1_500.0, 1.0), (vfo + 8_000.0, 0.8)];
        let mut iq = make_iq(&tones);
        let original = iq.clone();
        let cfg = ImpairmentConfig {
            image_reject_db: f32::INFINITY,
            pulse_rate_per_sec: 0.0,
            pulse_amplitude: 0.0,
            intermod_iip3_rel_db: f32::INFINITY,
            adjacent_rel: 0.0,
        };
        let mut model = Impairments::new(7);
        model.apply(&mut iq, vfo, RATE, &tones, &cfg);
        assert_eq!(iq, original);
    }
}
