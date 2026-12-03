//! Minimal M1 receiver chain: channel filter -> decimate -> demod -> AGC.
//!
//! No stations yet; the input is receiver noise (plus an optional debug tone
//! injected by the DSP engine). This is deliberately small so M2 can grow it
//! into AM/SSB/CW with real filters and AGC curves.

use std::f32::consts::PI;

use num_complex::Complex32;

use crate::radio::{AgcMode, Mode, Settings};

use super::filter::{Agc, Fir, LowPass4};

const DECIM: usize = 8;
const FILTER_TAPS: usize = 129;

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
    am_dc: f32,
    bfo_phase: f32,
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
            filter: Fir::lowpass(
                bw * 0.5,
                crate::radio::IQ_SAMPLE_RATE as f32,
                FILTER_TAPS,
                DECIM,
            ),
            filter_bw: bw,
            filter_mode: mode,
            filtered: Vec::with_capacity(64),
            audio_lp: LowPass4::new(crate::radio::CHANNEL_SAMPLE_RATE as f32, 4500.0),
            audio_lp_mode: mode,
            am_dc: 0.0,
            bfo_phase: 0.0,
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
            self.filter = Fir::lowpass(
                (settings.bandwidth_hz * 0.5).max(100.0),
                crate::radio::IQ_SAMPLE_RATE as f32,
                FILTER_TAPS,
                DECIM,
            );
            self.filter_bw = settings.bandwidth_hz;
            self.filter_mode = settings.mode;
        }
        if settings.mode != self.audio_lp_mode {
            let cutoff = match settings.mode {
                Mode::Am => 4500.0,
                Mode::Usb | Mode::Lsb => 2400.0,
                Mode::Cw => 900.0,
            };
            self.audio_lp = LowPass4::new(crate::radio::CHANNEL_SAMPLE_RATE as f32, cutoff);
            self.audio_lp_mode = settings.mode;
            self.am_dc = 0.0;
        }
        if settings.agc != self.agc_mode {
            self.agc = Agc::new(
                crate::radio::CHANNEL_SAMPLE_RATE as f32,
                settings.agc == AgcMode::Fast,
            );
            self.agc_mode = settings.agc;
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
            };
            let filtered = self.audio_lp.process(demodulated);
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
        let s_dbm = -100.0 + 10.0 * (channel_power.max(1e-12)).log10() + rf_db;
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
}
