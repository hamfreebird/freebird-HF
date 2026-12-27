//! Small DSP building blocks: windowed-sinc FIR, biquad low-pass, AGC.

use std::f32::consts::PI;

use num_complex::Complex32;

/// Complex FIR with decimation. Taps may be real (low-pass) or complex
/// (single-sideband band-pass).
pub struct Fir {
    taps: Vec<Complex32>,
    history: Vec<Complex32>,
    pos: usize,
    decim: usize,
    count: usize,
}

impl Fir {
    pub fn lowpass(cutoff_hz: f32, sample_rate: f32, taps: usize, decim: usize) -> Self {
        assert!(taps > 1 && taps % 2 == 1, "FIR taps must be odd and > 1");
        let m = (taps - 1) as f32;
        let fc = (cutoff_hz / sample_rate).clamp(0.001, 0.49);
        let mut coefficients = Vec::with_capacity(taps);
        let mut sum = 0.0f32;
        for i in 0..taps {
            let n = i as f32 - m / 2.0;
            let sinc = if n.abs() < 1e-6 {
                1.0
            } else {
                let x = 2.0 * PI * fc * n;
                x.sin() / x
            };
            let value = 2.0 * fc * sinc * blackman_harris(i, taps);
            sum += value;
            coefficients.push(value);
        }
        if sum.abs() > 1e-9 {
            for value in &mut coefficients {
                *value /= sum;
            }
        }
        Self::from_complex(
            coefficients
                .into_iter()
                .map(|v| Complex32::new(v, 0.0))
                .collect(),
        )
        .with_decimation(decim)
    }

    /// Complex band-pass: pass `low_hz..high_hz` (may be negative) and reject
    /// the opposite sideband. Used for USB/LSB.
    pub fn bandpass(
        low_hz: f32,
        high_hz: f32,
        sample_rate: f32,
        taps: usize,
        decim: usize,
    ) -> Self {
        assert!(taps > 1 && taps % 2 == 1, "FIR taps must be odd and > 1");
        let low = low_hz.min(high_hz);
        let high = low_hz.max(high_hz);
        let width = ((high - low) * 0.5 / sample_rate).clamp(0.001, 0.49);
        let center = (high + low) * 0.5 / sample_rate;
        let m = (taps - 1) as f32;
        let mut coefficients = Vec::with_capacity(taps);
        for i in 0..taps {
            let n = i as f32 - m / 2.0;
            let sinc = if n.abs() < 1e-6 {
                1.0
            } else {
                let x = 2.0 * PI * width * n;
                x.sin() / x
            };
            let envelope = 2.0 * width * sinc * blackman_harris(i, taps);
            let phase = 2.0 * PI * center * n;
            coefficients.push(Complex32::from_polar(envelope, phase));
        }
        // Normalise the response at the passband centre to 1.
        let mut response = Complex32::ZERO;
        for (i, tap) in coefficients.iter().enumerate() {
            let n = i as f32 - m / 2.0;
            response += *tap * Complex32::from_polar(1.0, -2.0 * PI * center * n);
        }
        if response.norm() > 1e-9 {
            for tap in &mut coefficients {
                *tap /= response;
            }
        }
        Self::from_complex(coefficients).with_decimation(decim)
    }

    fn from_complex(taps: Vec<Complex32>) -> Self {
        let taps_count = taps.len();
        Self {
            taps,
            history: vec![Complex32::ZERO; taps_count],
            pos: 0,
            decim: 1,
            count: 0,
        }
    }

    pub fn with_decimation(mut self, decim: usize) -> Self {
        self.decim = decim.max(1);
        self
    }

    pub fn process(&mut self, input: &[Complex32], output: &mut Vec<Complex32>) {
        output.clear();
        for &sample in input {
            self.pos = (self.pos + 1) % self.history.len();
            self.history[self.pos] = sample;
            self.count += 1;
            if !self.count.is_multiple_of(self.decim) {
                continue;
            }
            let mut acc = Complex32::ZERO;
            let taps = self.taps.len();
            for (k, &tap) in self.taps.iter().enumerate() {
                let idx = (self.pos + taps - k) % taps;
                acc += self.history[idx] * tap;
            }
            output.push(acc);
        }
    }
}

pub(crate) fn blackman_harris(index: usize, len: usize) -> f32 {
    if len <= 1 {
        return 1.0;
    }
    let x = index as f32 / (len - 1) as f32;
    let a0 = 0.35875;
    let a1 = 0.48829;
    let a2 = 0.14128;
    let a3 = 0.01168;
    a0 - a1 * (2.0 * PI * x).cos() + a2 * (4.0 * PI * x).cos() - a3 * (6.0 * PI * x).cos()
}

/// RBJ biquad low-pass, transposed direct form II.
#[derive(Clone, Copy)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn lowpass(sample_rate: f32, cutoff_hz: f32, q: f32) -> Self {
        let cutoff = cutoff_hz.clamp(10.0, sample_rate * 0.49);
        let w0 = 2.0 * PI * cutoff / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.01));
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 - cos_w0) * 0.5 / a0,
            b1: (1.0 - cos_w0) / a0,
            b2: (1.0 - cos_w0) * 0.5 / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// RBJ band-stop (notch) biquad; Q controls the width of the null.
    pub fn notch(sample_rate: f32, center_hz: f32, q: f32) -> Self {
        let center = center_hz.clamp(10.0, sample_rate * 0.49);
        let w0 = 2.0 * PI * center / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.01));
        let a0 = 1.0 + alpha;
        Self {
            b0: 1.0 / a0,
            b1: (-2.0 * cos_w0) / a0,
            b2: 1.0 / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// 4th-order low-pass built from two biquads.
#[derive(Clone, Copy)]
pub struct LowPass4 {
    a: Biquad,
    b: Biquad,
}

impl LowPass4 {
    pub fn new(sample_rate: f32, cutoff_hz: f32) -> Self {
        Self {
            a: Biquad::lowpass(sample_rate, cutoff_hz, 0.5412),
            b: Biquad::lowpass(sample_rate, cutoff_hz, 1.3066),
        }
    }

    pub fn process(&mut self, x: f32) -> f32 {
        self.b.process(self.a.process(x))
    }
}

/// Simple peak AGC with independent attack/release.
pub struct Agc {
    env: f32,
    gain: f32,
    attack: f32,
    release: f32,
    target: f32,
}

impl Agc {
    pub fn new(sample_rate: f32, fast: bool) -> Self {
        let attack_ms = if fast { 3.0 } else { 10.0 };
        let release_ms = if fast { 300.0 } else { 1500.0 };
        Self {
            env: 0.0,
            gain: 1.0,
            attack: 1.0 - (-1.0 / (sample_rate * attack_ms / 1000.0)).exp(),
            release: 1.0 - (-1.0 / (sample_rate * release_ms / 1000.0)).exp(),
            target: 0.12,
        }
    }

    pub fn process(&mut self, x: f32) -> f32 {
        let level = x.abs();
        let coeff = if level * self.gain > self.target {
            self.attack
        } else {
            self.release
        };
        self.env += coeff * (level - self.env);
        let desired = (self.target / self.env.max(1e-6)).clamp(0.0, 40.0);
        let gain_coeff = if desired < self.gain {
            self.attack
        } else {
            self.release
        };
        self.gain += gain_coeff * (desired - self.gain);
        x * self.gain
    }

    pub fn gain(&self) -> f32 {
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fir_dc_gain_is_unity() {
        let mut fir = Fir::lowpass(3000.0, 96_000.0, 129, 8);
        let input = vec![Complex32::new(1.0, 0.0); 1024];
        let mut out = Vec::new();
        fir.process(&input, &mut out);
        let last = out.last().copied().unwrap();
        assert!((last.re - 1.0).abs() < 1e-3, "dc gain {}", last.re);
        assert!(last.im.abs() < 1e-6);
    }

    #[test]
    fn biquad_is_stable() {
        let mut lp = LowPass4::new(12_000.0, 4500.0);
        let mut acc = 0.0;
        for i in 0..10_000 {
            let x = if i % 100 == 0 { 1.0 } else { 0.0 };
            acc = lp.process(x);
        }
        assert!(acc.is_finite());
    }

    fn notch_gain_db(freq_hz: f32) -> f32 {
        let fs = 12_000.0f32;
        let mut notch = Biquad::notch(fs, 1000.0, 30.0);
        let mut in_power = 0.0f32;
        let mut out_power = 0.0f32;
        for i in 0..12_000 {
            let x = (2.0 * PI * freq_hz * i as f32 / fs).sin();
            let y = notch.process(x);
            if i >= 4_000 {
                in_power += x * x;
                out_power += y * y;
            }
        }
        10.0 * (out_power / in_power.max(1e-12)).max(1e-12).log10()
    }

    #[test]
    fn notch_kills_center_tone_and_passes_other() {
        let at_center = notch_gain_db(1000.0);
        let off_center = notch_gain_db(400.0);
        assert!(at_center < -20.0, "notch at 1 kHz only {at_center:.1} dB");
        assert!(
            off_center > -0.5,
            "notch too wide at 400 Hz: {off_center:.2} dB"
        );
    }
}
