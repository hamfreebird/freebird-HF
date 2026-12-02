//! FFT spectrum for the panadapter.

use std::sync::Arc;
use std::time::Instant;

use num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::radio::{FFT_SIZE, IQ_SAMPLE_RATE, SPECTRUM_BINS};

use super::filter::blackman_harris;

const HOP: usize = FFT_SIZE / 2;
const DB_OFFSET: f32 = -105.0;

pub struct SpectrumFrame {
    pub bins_db: Vec<f32>,
    pub noise_floor_db: f32,
    pub fft_us: f32,
}

pub struct SpectrumAnalyzer {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    buffer: Vec<Complex32>,
    fft_buf: Vec<Complex32>,
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        Self {
            fft: planner.plan_fft_forward(FFT_SIZE),
            window: (0..FFT_SIZE)
                .map(|i| blackman_harris(i, FFT_SIZE))
                .collect(),
            buffer: Vec::with_capacity(FFT_SIZE * 2),
            fft_buf: vec![Complex32::ZERO; FFT_SIZE],
        }
    }

    /// Feed IQ samples; returns a frame once enough samples accumulated.
    pub fn push(&mut self, iq: &[Complex32]) -> Option<SpectrumFrame> {
        self.buffer.extend_from_slice(iq);
        if self.buffer.len() < FFT_SIZE {
            return None;
        }

        for i in 0..FFT_SIZE {
            self.fft_buf[i] = self.buffer[i] * self.window[i];
        }
        let started = Instant::now();
        self.fft.process(&mut self.fft_buf);
        let fft_us = started.elapsed().as_secs_f32() * 1e6;

        let mut bins = Vec::with_capacity(SPECTRUM_BINS);
        let mut sorted = Vec::with_capacity(SPECTRUM_BINS);
        let bins_per_display = FFT_SIZE / SPECTRUM_BINS;
        for i in 0..SPECTRUM_BINS {
            let freq = -(IQ_SAMPLE_RATE as f32) * 0.5
                + (i as f32 + 0.5) * IQ_SAMPLE_RATE as f32 / SPECTRUM_BINS as f32;
            let center = ((freq / IQ_SAMPLE_RATE as f32) * FFT_SIZE as f32).round() as i32;
            let start = center.rem_euclid(FFT_SIZE as i32) as usize;
            let mut power = 0.0f32;
            for k in 0..bins_per_display {
                let idx = (start + k) % FFT_SIZE;
                power += self.fft_buf[idx].norm_sqr();
            }
            power /= bins_per_display as f32 * FFT_SIZE as f32;
            let db = 10.0 * (power.max(1e-20)).log10() + DB_OFFSET;
            bins.push(db);
            sorted.push(db);
        }
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let noise_floor_db = sorted[sorted.len() / 4];

        self.buffer.drain(0..HOP);
        Some(SpectrumFrame {
            bins_db: bins,
            noise_floor_db,
            fft_us,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn tone_peaks_at_expected_bin() {
        let mut analyzer = SpectrumAnalyzer::new();
        let fs = IQ_SAMPLE_RATE as f32;
        let tone = 12_000.0f32;
        let samples: Vec<Complex32> = (0..FFT_SIZE)
            .map(|i| {
                let phase = 2.0 * PI * tone * i as f32 / fs;
                Complex32::new(phase.cos(), phase.sin())
            })
            .collect();
        let frame = analyzer.push(&samples).expect("frame");
        let peak = frame
            .bins_db
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap()
            .0;
        // 12 kHz is 60/96 of the span -> display bin ~ 640.
        assert!((peak as i32 - 640).abs() <= 2, "peak bin {peak}");
    }
}
