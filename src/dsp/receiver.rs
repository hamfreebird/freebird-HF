//! Minimal M1 receiver chain: channel filter -> decimate -> demod -> AGC.
//!
//! No stations yet; the input is receiver noise (plus an optional debug tone
//! injected by the DSP engine). This is deliberately small so M2 can grow it
//! into AM/SSB/CW with real filters and AGC curves.

use std::f32::consts::PI;

use num_complex::Complex32;

use crate::radio::{AgcMode, Mode, NOTCH_DEFAULT_HZ, Settings};

use super::filter::{Agc, Biquad, Fir, LowPass4};

const DECIM: usize = 8;
const FILTER_TAPS: usize = 129;
/// Audio notch sharpness (DESIGN §4.8: Q = 30).
const NOTCH_Q: f32 = 30.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Metrics {
    pub channel_power: f32,
    pub audio_rms: f32,
    pub s_dbm: f32,
    pub s_units: f32,
    pub agc_gain: f32,
}

pub struct Receiver {
    filter: Fir,
    filter_bw: f32,
    filter_mode: Mode,
    filtered: Vec<Complex32>,
    audio_lp: LowPass4,
    audio_lp_mode: Mode,
    notch: Biquad,
    notch_hz: f32,
    notch_on: bool,
    am_dc: f32,
    bfo_phase: f32,
    fm_prev: Complex32,
    agc: Agc,
    agc_mode: AgcMode,
    audio_rms: f32,
    metrics: Metrics,
}

impl Receiver {
    pub fn new() -> Self {
        let mode = Mode::Am;
        let bw = 6000.0;
        Self {
            filter: build_filter(mode, bw),
            filter_bw: bw,
            filter_mode: mode,
            filtered: Vec::with_capacity(64),
            audio_lp: LowPass4::new(crate::radio::CHANNEL_SAMPLE_RATE as f32, 4500.0),
            audio_lp_mode: mode,
            notch: Biquad::notch(
                crate::radio::CHANNEL_SAMPLE_RATE as f32,
                NOTCH_DEFAULT_HZ,
                NOTCH_Q,
            ),
            notch_hz: NOTCH_DEFAULT_HZ,
            notch_on: false,
            am_dc: 0.0,
            bfo_phase: 0.0,
            fm_prev: Complex32::ZERO,
            agc: Agc::new(crate::radio::CHANNEL_SAMPLE_RATE as f32, true),
            agc_mode: AgcMode::Fast,
            audio_rms: 0.0,
            metrics: Metrics::default(),
        }
    }

    pub fn process(
        &mut self,
        settings: &Settings,
        iq: &[Complex32],
        out: &mut Vec<f32>,
    ) -> Metrics {
        if (settings.bandwidth_hz - self.filter_bw).abs() > 1.0 || settings.mode != self.filter_mode
        {
            self.filter = build_filter(settings.mode, settings.bandwidth_hz);
            self.filter_bw = settings.bandwidth_hz;
            self.filter_mode = settings.mode;
        }
        if settings.mode != self.audio_lp_mode {
            let cutoff = match settings.mode {
                Mode::Am => 4500.0,
                Mode::Usb | Mode::Lsb => 2400.0,
                Mode::Cw => 900.0,
                Mode::Fm => 3000.0,
            };
            self.audio_lp = LowPass4::new(crate::radio::CHANNEL_SAMPLE_RATE as f32, cutoff);
            self.audio_lp_mode = settings.mode;
            self.am_dc = 0.0;
            self.fm_prev = Complex32::ZERO;
        }
        if settings.agc != self.agc_mode {
            self.agc = Agc::new(
                crate::radio::CHANNEL_SAMPLE_RATE as f32,
                settings.agc == AgcMode::Fast,
            );
            self.agc_mode = settings.agc;
        }
        if settings.notch_on {
            if !self.notch_on || (settings.notch_hz - self.notch_hz).abs() > 1.0 {
                self.notch = Biquad::notch(
                    crate::radio::CHANNEL_SAMPLE_RATE as f32,
                    settings.notch_hz,
                    NOTCH_Q,
                );
                self.notch_hz = settings.notch_hz;
            }
            self.notch_on = true;
        } else {
            self.notch_on = false;
        }

        self.filter.process(iq, &mut self.filtered);
        out.clear();

        let mut power = 0.0f32;
        let mut sum_sq = 0.0f32;
        let bfo_step = 2.0 * PI * 700.0 / crate::radio::CHANNEL_SAMPLE_RATE as f32;

        for &z in &self.filtered {
            power += z.norm_sqr();
            let demodulated = match settings.mode {
                Mode::Am => {
                    let mag = z.norm();
                    self.am_dc += 0.004 * (mag - self.am_dc);
                    mag - self.am_dc
                }
                Mode::Usb => z.re,
                Mode::Lsb => z.im,
                Mode::Cw => {
                    self.bfo_phase = (self.bfo_phase + bfo_step) % (2.0 * PI);
                    let lo = Complex32::new(self.bfo_phase.cos(), -self.bfo_phase.sin());
                    (z * lo).re
                }
                Mode::Fm => {
                    // Quadrature discriminator: d(arg z)/dt scaled to a 5 kHz
                    // peak-deviation audio range, then de-emphasised by the LP.
                    let delta = z * self.fm_prev.conj();
                    self.fm_prev = z;
                    delta.arg() * (crate::radio::CHANNEL_SAMPLE_RATE as f32 / (2.0 * PI * 5_000.0))
                }
            };
            let filtered = self.audio_lp.process(demodulated);
            let filtered = if self.notch_on {
                self.notch.process(filtered)
            } else {
                filtered
            };
            let with_agc = if settings.agc == AgcMode::Off {
                filtered
            } else {
                self.agc.process(filtered)
            };
            sum_sq += with_agc * with_agc;
            out.push(with_agc);
        }

        let n = self.filtered.len().max(1) as f32;
        let channel_power = power / n;
        self.audio_rms = (sum_sq / out.len().max(1) as f32).sqrt();
        // Calibrate: 2.4 kHz noise bandwidth with unity noise -> about -110 dBm.
        let rf_db = (settings.rf_gain - 0.7) * 30.0;
        let s_dbm = -97.0 + 10.0 * (channel_power.max(1e-12)).log10() + rf_db;
        let s_units = (9.0 + (s_dbm + 73.0) / 6.0).clamp(0.0, 19.0);

        self.metrics = Metrics {
            channel_power,
            audio_rms: self.audio_rms,
            s_dbm,
            s_units,
            agc_gain: self.agc.gain(),
        };
        self.metrics
    }
}

fn build_filter(mode: Mode, bandwidth_hz: f32) -> Fir {
    let fs = crate::radio::IQ_SAMPLE_RATE as f32;
    let bw = bandwidth_hz.max(100.0);
    match mode {
        Mode::Am | Mode::Cw => Fir::lowpass(bw * 0.5, fs, FILTER_TAPS, DECIM),
        Mode::Usb => Fir::bandpass(0.0, bw, fs, FILTER_TAPS, DECIM),
        Mode::Lsb => Fir::bandpass(-bw, 0.0, fs, FILTER_TAPS, DECIM),
        Mode::Fm => Fir::bandpass(-bw * 0.5, bw * 0.5, fs, FILTER_TAPS, DECIM),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::radio::RadioState;
    use std::f32::consts::PI;

    #[test]
    fn am_chain_produces_audio() {
        let state = RadioState::default();
        let settings = state.settings();
        let mut receiver = Receiver::new();
        let mut out = Vec::new();
        let mut metrics = Metrics::default();
        let fs = crate::radio::IQ_SAMPLE_RATE as f32;
        let mut iq = Vec::with_capacity(480);
        for block in 0..80 {
            iq.clear();
            for n in 0..480 {
                let t = (block * 480 + n) as f32 / fs;
                let carrier = 2.0 * PI * 2000.0 * t;
                let envelope = 1.0 + 0.5 * (2.0 * PI * 1000.0 * t).sin();
                iq.push(Complex32::new(
                    envelope * carrier.cos(),
                    envelope * carrier.sin(),
                ));
            }
            metrics = receiver.process(&settings, &iq, &mut out);
        }
        assert_eq!(out.len(), 60);
        assert!(metrics.audio_rms > 0.01, "rms={}", metrics.audio_rms);
        assert!(metrics.s_units >= 0.0);
        assert!(metrics.channel_power >= 0.0);
    }
    #[test]
    fn station_music_reaches_audio() {
        use crate::station::Station;

        let state = RadioState::default();
        let settings = state.settings();
        let mut station = Station::new();
        let mut receiver = Receiver::new();
        let mut iq = vec![Complex32::ZERO; 480];
        let mut out = Vec::new();
        let mut levels = Vec::new();
        for _ in 0..400 {
            iq.fill(Complex32::ZERO);
            station.render(settings.freq_hz, &mut iq);
            let metrics = receiver.process(&settings, &iq, &mut out);
            levels.push(metrics.audio_rms);
        }
        let max = levels.iter().copied().fold(0.0f32, f32::max);
        let min = levels.iter().copied().fold(f32::MAX, f32::min);
        assert!(max > 0.01, "station audio too quiet: {max}");
        assert!(
            max - min > 0.002,
            "station audio is not modulated: {min}..{max}"
        );
    }

    #[test]
    fn ssb_voice_reaches_audio() {
        use crate::station::SsbStation;

        let state = RadioState::default();
        state.set_freq_hz(crate::station::SSB_FREQ_HZ);
        state.set_mode(Mode::Lsb);
        let settings = state.settings();
        let mut station = SsbStation::new();
        let mut receiver = Receiver::new();
        let mut iq = vec![Complex32::ZERO; 480];
        let mut out = Vec::new();
        let mut max = 0.0f32;
        for _ in 0..300 {
            iq.fill(Complex32::ZERO);
            station.render(settings.freq_hz, &mut iq);
            let metrics = receiver.process(&settings, &iq, &mut out);
            max = max.max(metrics.audio_rms);
        }
        assert!(max > 0.005, "SSB audio too quiet: {max}");
    }

    #[test]
    fn fm_discriminator_recovers_tone() {
        let state = RadioState::default();
        state.set_mode(Mode::Fm);
        let settings = state.settings();
        let mut receiver = Receiver::new();
        let mut out = Vec::new();
        let mut collected = Vec::new();
        let fs = crate::radio::IQ_SAMPLE_RATE as f32;
        let mut iq = Vec::with_capacity(480);
        let mut phase = 0.0f32;
        for block in 0..80 {
            iq.clear();
            for n in 0..480 {
                let t = (block * 480 + n) as f32 / fs;
                phase += 2.0 * PI * (3000.0 * (2.0 * PI * 1000.0 * t).sin()) / fs;
                iq.push(Complex32::from_polar(1.0, phase));
            }
            receiver.process(&settings, &iq, &mut out);
            if block >= 40 {
                collected.extend_from_slice(&out);
            }
        }
        let rms =
            (collected.iter().map(|s| s * s).sum::<f32>() / collected.len().max(1) as f32).sqrt();
        assert!(rms > 0.05, "fm audio too quiet: {rms}");
        let sample_rate = crate::radio::CHANNEL_SAMPLE_RATE as f32;
        let tone_power = goertzel(&collected, sample_rate, 1000.0);
        let off_power = goertzel(&collected, sample_rate, 2500.0);
        assert!(
            tone_power > off_power * 10.0,
            "tone={tone_power} off={off_power}"
        );
    }

    fn am_two_tone_powers(notch_on: bool) -> (f32, f32) {
        let state = RadioState::default();
        state.set_agc(AgcMode::Off);
        state.set_notch_on(notch_on);
        state.set_notch_hz(1000.0);
        let settings = state.settings();
        let mut receiver = Receiver::new();
        let fs = crate::radio::IQ_SAMPLE_RATE as f32;
        let mut iq = Vec::with_capacity(480);
        let mut out = Vec::new();
        let mut collected = Vec::new();
        for block in 0..80 {
            iq.clear();
            for n in 0..480 {
                let t = (block * 480 + n) as f32 / fs;
                let carrier = 2.0 * PI * 2000.0 * t;
                let envelope =
                    1.0 + 0.3 * (2.0 * PI * 400.0 * t).sin() + 0.3 * (2.0 * PI * 1000.0 * t).sin();
                iq.push(Complex32::new(
                    envelope * carrier.cos(),
                    envelope * carrier.sin(),
                ));
            }
            receiver.process(&settings, &iq, &mut out);
            if block >= 40 {
                collected.extend_from_slice(&out);
            }
        }
        let sample_rate = crate::radio::CHANNEL_SAMPLE_RATE as f32;
        (
            goertzel(&collected, sample_rate, 400.0),
            goertzel(&collected, sample_rate, 1000.0),
        )
    }

    #[test]
    fn notch_removes_audio_whistle() {
        let (off400, off1000) = am_two_tone_powers(false);
        let (on400, on1000) = am_two_tone_powers(true);
        assert!(
            off400 > 1e-4 && off1000 > 1e-4,
            "off 400={off400} 1000={off1000}"
        );
        let kill_db = 10.0 * (on1000 / off1000).max(1e-12).log10();
        assert!(kill_db < -20.0, "notch only {kill_db:.1} dB");
        let pass_db = 10.0 * (on400 / off400).max(1e-12).log10();
        assert!(pass_db.abs() < 1.0, "400 Hz affected {pass_db:.2} dB");
    }

    fn goertzel(samples: &[f32], sample_rate: f32, freq_hz: f32) -> f32 {
        let mut re = 0.0f32;
        let mut im = 0.0f32;
        for (i, &s) in samples.iter().enumerate() {
            let w = 2.0 * PI * freq_hz * i as f32 / sample_rate;
            re += s * w.cos();
            im += s * w.sin();
        }
        (re * re + im * im) / samples.len().max(1) as f32
    }

    #[test]
    fn cw_beacon_is_keyed() {
        use crate::station::CwStation;

        let state = RadioState::default();
        state.set_freq_hz(crate::station::CW_FREQ_HZ);
        state.set_mode(Mode::Cw);
        let settings = state.settings();
        let mut station = CwStation::new(crate::station::CW_FREQ_HZ, 7);
        let mut receiver = Receiver::new();
        let mut iq = vec![Complex32::ZERO; 480];
        let mut out = Vec::new();
        let mut levels = Vec::new();
        for _ in 0..400 {
            iq.fill(Complex32::ZERO);
            station.render(settings.freq_hz, 8.0, &mut iq);
            let metrics = receiver.process(&settings, &iq, &mut out);
            levels.push(metrics.audio_rms);
        }
        let max = levels.iter().copied().fold(0.0f32, f32::max);
        let min = levels.iter().copied().fold(f32::MAX, f32::min);
        assert!(max > 0.005, "CW audio too quiet: {max}");
        assert!(max - min > 0.002, "CW is not keyed: {min}..{max}");
    }
}
