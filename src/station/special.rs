//! M7 信号源统一包装：特殊台站（数字台、授时台、RTTY、气象/VOLMET、
//! OTH 雷达、干扰源、FM/CB、AM 音乐台）的自包含合成器都收在这一个枚举里，
//! 由 `world::SpecialStation` 驱动。

use std::f32::consts::TAU;

use num_complex::Complex32;

pub use super::jammer::JammerKind;
use super::{
    IQ_RATE, digital::NumbersStation, fm::FmStation, jammer::Jammer, radar::OthRadar,
    rtty::RttyStation, time::TimeStation, weather::WeatherStation,
};

/// 所有 M7 特殊信号源的统一枚举。
pub enum SignalGen {
    Numbers(NumbersStation),
    Time(TimeStation),
    Radar(OthRadar),
    Jammer(Jammer),
    Rtty(RttyStation),
    Weather(WeatherStation),
    Fm(FmStation),
    AmMusic(AmMusic),
}

impl SignalGen {
    pub fn numbers(freq_hz: u64, seed: u32) -> Self {
        Self::Numbers(NumbersStation::new(freq_hz, seed))
    }
    pub fn time(freq_hz: u64, seed: u32) -> Self {
        Self::Time(TimeStation::new(freq_hz, seed))
    }
    pub fn radar(freq_hz: u64, seed: u32) -> Self {
        Self::Radar(OthRadar::new(freq_hz, seed))
    }
    pub fn jammer(freq_hz: u64, kind: JammerKind, seed: u32) -> Self {
        Self::Jammer(Jammer::with_kind(freq_hz, kind, seed))
    }
    pub fn rtty(freq_hz: u64, seed: u32) -> Self {
        Self::Rtty(RttyStation::new(freq_hz, seed))
    }
    pub fn weather(freq_hz: u64, seed: u32) -> Self {
        Self::Weather(WeatherStation::new(freq_hz, seed))
    }
    pub fn fm(freq_hz: u64, seed: u32) -> Self {
        Self::Fm(FmStation::new(freq_hz, seed))
    }
    pub fn am_music(freq_hz: u64, seed: u32) -> Self {
        Self::AmMusic(AmMusic::new(freq_hz, seed))
    }

    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        match self {
            Self::Numbers(g) => g.render(vfo_hz, gain, out),
            Self::Time(g) => g.render(vfo_hz, gain, out),
            Self::Radar(g) => g.render(vfo_hz, gain, out),
            Self::Jammer(g) => g.render(vfo_hz, gain, out),
            Self::Rtty(g) => g.render(vfo_hz, gain, out),
            Self::Weather(g) => g.render(vfo_hz, gain, out),
            Self::Fm(g) => g.render(vfo_hz, gain, out),
            Self::AmMusic(g) => g.render(vfo_hz, gain, out),
        }
    }

    pub fn set_minute(&mut self, minute: u16) {
        match self {
            Self::Numbers(g) => g.set_minute(minute),
            Self::Time(g) => g.set_minute(minute),
            Self::Radar(g) => g.set_minute(minute),
            Self::Jammer(g) => g.set_minute(minute),
            Self::Rtty(g) => g.set_minute(minute),
            Self::Weather(g) => g.set_minute(minute),
            Self::Fm(g) => g.set_minute(minute),
            Self::AmMusic(g) => g.set_minute(minute),
        }
    }

    pub fn key_facts(&self) -> Vec<(String, String)> {
        match self {
            Self::Numbers(g) => g.key_facts(),
            Self::Time(g) => g.key_facts(),
            Self::Radar(g) => g.key_facts(),
            Self::Jammer(g) => g.key_facts(),
            Self::Rtty(g) => g.key_facts(),
            Self::Weather(g) => g.key_facts(),
            Self::Fm(g) => g.key_facts(),
            Self::AmMusic(g) => g.key_facts(),
        }
    }

    pub fn content_summary(&self) -> String {
        match self {
            Self::Numbers(g) => g.content_summary(),
            Self::Time(g) => g.content_summary(),
            Self::Radar(g) => g.content_summary(),
            Self::Jammer(g) => g.content_summary(),
            Self::Rtty(g) => g.content_summary(),
            Self::Weather(g) => g.content_summary(),
            Self::Fm(g) => g.content_summary(),
            Self::AmMusic(g) => g.content_summary(),
        }
    }

    /// Signal type id understood by `identify::classify`.
    pub fn signal_type(&self) -> &'static str {
        match self {
            Self::Numbers(_) => "numbers",
            Self::Time(_) => "time",
            Self::Radar(_) => "radar",
            Self::Jammer(_) => "jammer",
            Self::Rtty(_) => "rtty",
            Self::Weather(g) => {
                if matches!(g.kind(), super::weather::WeatherKind::Volmet) {
                    "volmet"
                } else {
                    "weather"
                }
            }
            Self::Fm(_) => "fm",
            Self::AmMusic(_) => "broadcast",
        }
    }
}

/// 用于 40m 展示集群的固定频率 AM 音乐/播音台（合成和弦循环）。
pub struct AmMusic {
    freq_hz: u64,
    samples: Vec<f32>,
    pos: f32,
    phase: f32,
    qsb_phase: f32,
}

impl AmMusic {
    pub fn new(freq_hz: u64, seed: u32) -> Self {
        let rate = 12_000.0f32;
        let len = (rate * 8.0) as usize;
        let chords: [[f32; 4]; 4] = [
            [220.0, 277.18, 329.63, 440.0],
            [196.0, 246.94, 293.66, 392.0],
            [174.61, 220.0, 261.63, 349.23],
            [185.0, 233.08, 277.18, 369.99],
        ];
        let mut samples = vec![0.0f32; len];
        for (i, sample) in samples.iter_mut().enumerate() {
            let t = i as f32 / rate;
            let chord = ((t / 2.0) as usize) % 4;
            let mut value = 0.0f32;
            for (k, tone) in chords[chord].iter().enumerate() {
                let detune = 1.0 + 0.003 * (((seed as f32 * 0.37 + k as f32) % 3.0) - 1.0);
                value += (TAU * tone * detune * t + k as f32 * 1.3).sin() * (0.6 - 0.08 * k as f32);
            }
            let bass = (TAU * chords[chord][0] * 0.5 * t).sin() * 0.5;
            let tremolo = 0.75 + 0.25 * (TAU * 2.5 * t).sin();
            *sample = (value * 0.22 + bass * 0.35) * tremolo;
        }
        let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
        for sample in &mut samples {
            *sample *= 0.7 / peak;
        }
        Self {
            freq_hz,
            samples,
            pos: 0.0,
            phase: 0.0,
            qsb_phase: 0.0,
        }
    }

    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        let offset = self.freq_hz as f32 - vfo_hz as f32;
        if offset.abs() >= IQ_RATE * 0.5 {
            return;
        }
        let step = 12_000.0 / IQ_RATE;
        let len = self.samples.len();
        for slot in out.iter_mut() {
            let index = (self.pos as usize) % len;
            let next = (index + 1) % len;
            let frac = self.pos - self.pos.floor();
            let audio = self.samples[index] * (1.0 - frac) + self.samples[next] * frac;
            self.pos = (self.pos + step) % len as f32;
            self.phase = (self.phase + TAU * offset / IQ_RATE) % TAU;
            self.qsb_phase = (self.qsb_phase + TAU * 0.11 / IQ_RATE) % TAU;
            let fade = 1.0 - 0.22 * (0.5 + 0.5 * self.qsb_phase.sin());
            let env = (0.55 + 0.45 * audio) * fade;
            *slot += Complex32::from_polar(gain * env, self.phase);
        }
    }

    pub fn set_minute(&mut self, _minute: u16) {}

    pub fn key_facts(&self) -> Vec<(String, String)> {
        vec![
            ("台名".into(), "雾湾之声".into()),
            ("节目".into(), "合成音乐与播音".into()),
            (
                "频率".into(),
                format!("{:.1} kHz", self.freq_hz as f32 / 1000.0),
            ),
        ]
    }

    pub fn content_summary(&self) -> String {
        format!(
            "雾湾之声 · 音乐与播音 · {:.1} kHz",
            self.freq_hz as f32 / 1000.0
        )
    }
}
