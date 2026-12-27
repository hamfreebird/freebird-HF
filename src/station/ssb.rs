//! SSB voice station: suppressed-carrier LSB at 7.060 MHz.
//!
//! If `local_assets/audio/ssb/*.pcm` exists (a TTS test line, local only) it is
//! used; otherwise an original voice-like test signal is generated.

use std::f32::consts::TAU;

use bevy::log::info;
use num_complex::Complex32;

use crate::dsp::filter::blackman_harris;
use crate::radio::Mode;

use super::{
    IQ_RATE, PROGRAM_RATE, SSB_FREQ_HZ, STEP, StationInfo, StationView, load_pcm_dir, view_for,
};

pub struct SsbStation {
    info: StationInfo,
    analytic: Vec<Complex32>,
    pos: f32,
    phase: f32,
    qsb_phase: f32,
    level: f32,
}

impl SsbStation {
    pub fn new() -> Self {
        let (samples, program, local_audio) = match load_pcm_dir("local_assets/audio/ssb") {
            Some((samples, title)) => {
                info!("SSB voice loaded: {title}");
                (samples, title, true)
            }
            None => (
                synth_voice(),
                "Synthesized SSB Test Voice".to_string(),
                false,
            ),
        };
        Self {
            info: StationInfo {
                name: "Freebird 通联台".into(),
                freq_hz: SSB_FREQ_HZ,
                mode: Mode::Lsb,
                program,
                local_audio,
            },
            analytic: analytic_signal(&samples),
            pos: 0.0,
            phase: 0.0,
            qsb_phase: 0.37,
            level: 12.0,
        }
    }

    pub fn view(&self, vfo_hz: u64, bandwidth_hz: f32) -> StationView {
        let mut view = view_for(&self.info, vfo_hz, bandwidth_hz);
        view.facts = vec![
            ("模式".into(), "LSB".into()),
            (
                "频率".into(),
                format!("{:.3} MHz", self.info.freq_hz as f32 / 1e6),
            ),
            ("节目".into(), self.info.program.clone()),
        ];
        view
    }

    pub fn render(&mut self, vfo_hz: u64, out: &mut [Complex32]) {
        let offset = self.info.freq_hz as f32 - vfo_hz as f32;
        let audible = offset.abs() < IQ_RATE * 0.5;
        let phase_step = TAU * offset / IQ_RATE;
        let len = self.analytic.len();
        if len < 2 {
            return;
        }
        for value in out {
            let index = self.pos as usize;
            let frac = self.pos - index as f32;
            let a = self.analytic[index];
            let b = self.analytic[(index + 1) % len];
            let mut audio = a + (b - a) * frac;
            self.pos += STEP;
            if self.pos >= len as f32 {
                self.pos -= len as f32;
            }
            if audible {
                self.phase = (self.phase + phase_step) % TAU;
                self.qsb_phase = (self.qsb_phase + TAU * 0.17 / IQ_RATE) % TAU;
                if self.info.mode == Mode::Lsb {
                    audio = audio.conj();
                }
                let gain = self.level * (1.0 + 0.06 * self.qsb_phase.sin());
                *value += Complex32::from_polar(gain, self.phase) * audio;
            }
        }
    }
}

fn analytic_signal(samples: &[f32]) -> Vec<Complex32> {
    const TAPS: usize = 63;
    const MID: usize = TAPS / 2;
    let mut taps = vec![0.0f32; TAPS];
    for (i, tap) in taps.iter_mut().enumerate() {
        let n = i as f32 - MID as f32;
        if n.abs() < 0.5 {
            continue;
        }
        let ideal = if (i % 2) == 1 {
            0.0
        } else {
            2.0 / (std::f32::consts::PI * n)
        };
        *tap = ideal * blackman_harris(i, TAPS);
    }

    let mut analytic = Vec::with_capacity(samples.len());
    for i in 0..samples.len() {
        let mut imag = 0.0f32;
        for (k, &tap) in taps.iter().enumerate() {
            if i >= k {
                imag += samples[i - k] * tap;
            }
        }
        let real = if i >= MID { samples[i - MID] } else { 0.0 };
        analytic.push(Complex32::new(real, imag));
    }
    analytic
}

fn synth_voice() -> Vec<f32> {
    const SECONDS: f32 = 8.0;
    let count = (PROGRAM_RATE * SECONDS) as usize;
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / PROGRAM_RATE;
        let syllable = (t * 3.2) % 1.0;
        let envelope = (std::f32::consts::PI * syllable).sin().max(0.0).powi(2);
        let pitch = 118.0 + 14.0 * (TAU * 0.6 * t).sin();
        let mut voiced = 0.0;
        for harmonic in 1..12 {
            voiced += (TAU * pitch * harmonic as f32 * t).sin() / harmonic as f32;
        }
        let fade = (t / 0.05).min(1.0) * ((SECONDS - t) / 0.05).min(1.0);
        samples.push(0.18 * voiced * envelope * fade);
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analytic_signal_has_energy() {
        let samples: Vec<f32> = (0..4096)
            .map(|i| (TAU * 440.0 * i as f32 / PROGRAM_RATE).cos())
            .collect();
        let analytic = analytic_signal(&samples);
        let energy: f32 = analytic.iter().skip(64).map(|z| z.norm_sqr()).sum();
        assert!(energy > 100.0, "energy={energy}");
    }

    #[test]
    fn ssb_station_renders() {
        let mut station = SsbStation::new();
        let mut iq = vec![Complex32::ZERO; 96_000];
        station.render(SSB_FREQ_HZ, &mut iq);
        let power = iq.iter().map(|z| z.norm_sqr()).sum::<f32>() / iq.len() as f32;
        assert!(power > 0.0001, "power={power}");
    }
}
