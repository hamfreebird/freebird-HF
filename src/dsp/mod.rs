//! M1 DSP engine.
//!
//! A dedicated thread generates 96 kHz complex noise (later: stations), runs the
//! receiver chain, resamples to the device rate and pushes audio into the SPSC
//! ring. It also publishes a spectrum snapshot for the UI.

pub mod filter;
pub mod impairments;
pub mod receiver;
pub mod spectrum;

use std::f32::consts::PI;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use num_complex::Complex32;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::audio;
use crate::radio::{CHANNEL_SAMPLE_RATE, IQ_SAMPLE_RATE, RadioState, SPECTRUM_BINS};
use crate::station::{StationView, StationWorld};
use crate::world::{World, WorldStatus};

use impairments::{ImpairmentConfig, Impairments};
use receiver::Receiver;
use spectrum::SpectrumAnalyzer;

const BLOCK_SAMPLES: usize = 480; // 5 ms at 96 kHz
const DEBUG_TONE_HZ: f32 = 6_031_500.0;

#[derive(Clone)]
pub struct Snapshot {
    pub spectrum_db: Vec<f32>,
    pub s_units: f32,
    pub s_dbm: f32,
    pub audio_rms: f32,
    pub channel_power: f32,
    pub noise_floor_db: f32,
    pub agc_gain: f32,
    pub block_us: f32,
    pub fft_us: f32,
    pub frames: u64,
    pub iq_rate: u32,
    pub out_rate: u32,
    pub stations: Vec<StationView>,
    pub world: WorldStatus,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            spectrum_db: vec![-140.0; SPECTRUM_BINS],
            s_units: 0.0,
            s_dbm: -140.0,
            audio_rms: 0.0,
            channel_power: 0.0,
            noise_floor_db: -140.0,
            agc_gain: 1.0,
            block_us: 0.0,
            fft_us: 0.0,
            frames: 0,
            iq_rate: IQ_SAMPLE_RATE,
            out_rate: 48_000,
            stations: Vec::new(),
            world: WorldStatus::default(),
        }
    }
}

pub fn spawn(
    state: Arc<RadioState>,
    snapshot: Arc<Mutex<Snapshot>>,
    producer: audio::Producer,
    out_rate: u32,
    stations: StationWorld,
    world: World,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("freebird-dsp".into())
        .spawn(move || run(state, snapshot, producer, out_rate, stations, world))
        .expect("spawn dsp thread")
}

fn run(
    state: Arc<RadioState>,
    snapshot: Arc<Mutex<Snapshot>>,
    mut producer: audio::Producer,
    out_rate: u32,
    mut stations: StationWorld,
    mut world: World,
) {
    let mut receiver = Receiver::new();
    let mut spectrum = SpectrumAnalyzer::new();
    let mut resampler = LinearResampler::new(CHANNEL_SAMPLE_RATE as f64, out_rate as f64);

    let mut rng = StdRng::seed_from_u64(0x46_52_45_45_42_49_52_44); // "FREEBIRD"
    // M7 receiver impairments: I/Q image leak, third-order intermod, adjacent
    // splatter and pulse static, all off unless the config enables them.
    let mut impairments = Impairments::new(0x4D37_0001);
    let impairment_config = ImpairmentConfig::default();
    let mut iq = vec![Complex32::ZERO; BLOCK_SAMPLES];
    let mut audio12: Vec<f32> = Vec::with_capacity(BLOCK_SAMPLES / 8);
    let mut audio_out: Vec<f32> = Vec::with_capacity(512);
    let mut tone_phase = 0.0f32;
    let mut tone_t = 0.0f32;
    let mut frames = 0u64;
    let mut block_us = 0.0f32;
    let mut fft_us = 0.0f32;
    let iq_rate = IQ_SAMPLE_RATE as f32;

    let mut clock_start = Instant::now() - Duration::from_millis(100);
    let mut produced = 0u64;

    loop {
        if state.paused() {
            // Pause is explicit: stop producing IQ, freeze the snapshot and
            // reset the wall clock so resume does not catch up.
            clock_start = Instant::now();
            produced = 0;
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        let target = (clock_start.elapsed().as_secs_f64() / 0.005).floor() as u64;
        if target.saturating_sub(produced) > 200 {
            // The UI was suspended (debugger, sleep, ...): resync instead of spinning.
            clock_start = Instant::now();
            produced = 0;
        }
        let target = (clock_start.elapsed().as_secs_f64() / 0.005).floor() as u64;
        let mut due = target.saturating_sub(produced).min(8);
        if due == 0 {
            thread::sleep(Duration::from_millis(1));
            continue;
        }

        while due > 0 {
            let started = Instant::now();
            let settings = state.settings();
            world.set_day(state.world_day());

            let noise_scale = world.noise_amplitude(settings.freq_hz);
            for sample in iq.iter_mut() {
                // Box-Muller: two independent Gaussians form one circular complex sample.
                let u1 = rng.random::<f32>().max(1e-7);
                let u2 = rng.random::<f32>();
                let radius = (-2.0 * u1.ln()).sqrt();
                let theta = 2.0 * PI * u2;
                let mut value =
                    Complex32::new(radius * theta.cos(), radius * theta.sin()) * noise_scale;

                if settings.debug_tone {
                    let offset = DEBUG_TONE_HZ - settings.freq_hz as f32;
                    if offset.abs() < iq_rate * 0.5 {
                        tone_phase = (tone_phase + 2.0 * PI * offset / iq_rate) % (2.0 * PI);
                        let envelope = 1.0 + 0.5 * (2.0 * PI * 1_000.0 * tone_t).cos();
                        value += Complex32::new(
                            0.25 * envelope * tone_phase.cos(),
                            0.25 * envelope * tone_phase.sin(),
                        );
                    }
                    tone_t += 1.0 / iq_rate;
                }

                *sample = value;
            }

            stations.render(settings.freq_hz, &mut iq);
            world.render(settings.freq_hz, &mut iq);
            let tones = world.strong_tones(settings.freq_hz);
            impairments.apply(
                &mut iq,
                settings.freq_hz as f64,
                iq_rate,
                &tones,
                &impairment_config,
            );
            let metrics = receiver.process(&settings, &iq, &mut audio12);
            resampler.push(&audio12, &mut audio_out);
            for sample in &mut audio_out {
                *sample = (*sample * settings.volume).clamp(-1.0, 1.0);
            }
            let _ = producer.push_slice(&audio_out);

            if let Some(frame) = spectrum.push(&iq) {
                fft_us = 0.9 * fft_us + 0.1 * frame.fft_us;
                let mut snap = snapshot.lock().unwrap();
                snap.spectrum_db.copy_from_slice(&frame.bins_db);
                snap.noise_floor_db = frame.noise_floor_db;
                snap.fft_us = fft_us;
            }

            frames += 1;
            let elapsed = started.elapsed().as_secs_f32() * 1e6;
            block_us = 0.9 * block_us + 0.1 * elapsed;

            {
                let mut snap = snapshot.lock().unwrap();
                snap.s_units = metrics.s_units;
                snap.s_dbm = metrics.s_dbm;
                snap.audio_rms = metrics.audio_rms * settings.volume;
                snap.channel_power = metrics.channel_power;
                snap.agc_gain = metrics.agc_gain;
                snap.block_us = block_us;
                snap.frames = frames;
                snap.iq_rate = IQ_SAMPLE_RATE;
                snap.out_rate = out_rate;
                let mut views = stations.views(settings.freq_hz, settings.bandwidth_hz);
                views.extend(world.views(settings.freq_hz, settings.bandwidth_hz));
                snap.stations = views;
                snap.world = world.status(settings.freq_hz);
            }

            produced += 1;
            due -= 1;
        }
    }
}

/// Linear interpolation resampler with per-call state (fine for M1 audio).
struct LinearResampler {
    step: f64,
    phase: f64,
    last: f32,
}

impl LinearResampler {
    fn new(in_rate: f64, out_rate: f64) -> Self {
        Self {
            step: in_rate / out_rate.max(1.0),
            phase: 0.0,
            last: 0.0,
        }
    }

    fn push(&mut self, input: &[f32], output: &mut Vec<f32>) {
        output.clear();
        for &sample in input {
            while self.phase < 1.0 {
                let value = self.last + (sample - self.last) * self.phase as f32;
                output.push(value);
                self.phase += self.step;
            }
            self.phase -= 1.0;
            self.last = sample;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_48k_produces_four_samples_per_input() {
        let mut resampler = LinearResampler::new(12_000.0, 48_000.0);
        let mut out = Vec::new();
        resampler.push(&[0.0, 1.0, 0.0, -1.0], &mut out);
        assert_eq!(out.len(), 16);
    }

    #[test]
    fn snapshot_default_has_expected_bins() {
        let snap = Snapshot::default();
        assert_eq!(snap.spectrum_db.len(), SPECTRUM_BINS);
        assert_eq!(snap.iq_rate, IQ_SAMPLE_RATE);
    }
}
