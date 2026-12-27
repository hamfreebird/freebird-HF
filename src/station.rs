//! M2 stations: AM music, SSB voice and CW beacons.
//!
//! Programs come from local 12 kHz mono PCM when available; otherwise original
//! synthesized test material is used so the public build never needs
//! copyrighted audio.

#[allow(dead_code)]
mod cw;
#[allow(dead_code)]
mod digital;
#[allow(dead_code)]
mod fm;
#[allow(dead_code)]
mod jammer;
#[allow(dead_code)]
mod radar;
#[allow(dead_code)]
mod rtty;
pub mod special;
mod ssb;
#[allow(dead_code)]
mod time;
#[allow(dead_code)]
mod weather;

pub use cw::CwStation;
pub use ssb::SsbStation;

use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};

use bevy::log::info;
use num_complex::Complex32;

use crate::radio::Mode;

pub(crate) const PROGRAM_RATE: f32 = 12_000.0;
pub(crate) const IQ_RATE: f32 = 96_000.0;
pub(crate) const STEP: f32 = PROGRAM_RATE / IQ_RATE;

pub const AM_FREQ_HZ: u64 = 6_030_000;
pub const SSB_FREQ_HZ: u64 = 7_060_000;
pub const CW_FREQ_HZ: u64 = 7_030_000;

#[derive(Clone)]
pub struct StationInfo {
    pub name: String,
    pub freq_hz: u64,
    pub mode: Mode,
    pub program: String,
    pub local_audio: bool,
}

#[derive(Clone, Debug)]
pub struct StationView {
    pub name: String,
    pub date: String,
    pub freq_hz: u64,
    pub mode: Mode,
    pub program: String,
    pub offset_hz: f32,
    pub active: bool,
    pub local_audio: bool,
    pub on_air: bool,
    pub snr_db: f32,
    pub power_kw: f32,
    pub distance_km: f32,
    pub language: String,
    pub country: String,
    pub city: String,
    pub schedule: String,
    pub program_kind: String,
    /// Signal type id understood by `identify` (broadcast, ssb, cw, numbers,
    /// time, rtty, weather, volmet, radar, jammer, fm).
    pub signal_type: String,
    /// Copyable key facts for the M7 identification quiz.
    pub facts: Vec<(String, String)>,
    pub jammed: bool,
}

pub(crate) struct Program {
    samples: Vec<f32>,
    pos: f32,
    pub title: String,
}

impl Program {
    pub(crate) fn new(samples: Vec<f32>, title: String) -> Self {
        Self {
            samples,
            pos: 0.0,
            title,
        }
    }

    pub(crate) fn next_sample(&mut self) -> f32 {
        let len = self.samples.len();
        if len < 2 {
            return 0.0;
        }
        let index = self.pos as usize;
        let frac = self.pos - index as f32;
        let a = self.samples[index];
        let b = self.samples[(index + 1) % len];
        self.pos += STEP;
        if self.pos >= len as f32 {
            self.pos -= len as f32;
        }
        a + (b - a) * frac
    }
}

pub(crate) fn load_pcm_dir(dir: &str) -> Option<(Vec<f32>, String)> {
    let path = Path::new(dir);
    let mut paths: Vec<PathBuf> = fs::read_dir(path)
        .ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pcm"))
        .collect();
    paths.sort();

    for path in paths {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let (chunks, _) = bytes.as_chunks::<2>();
        let samples: Vec<f32> = chunks
            .iter()
            .map(|pair| i16::from_le_bytes(*pair) as f32 / 32768.0)
            .collect();
        if samples.len() < 1_000 {
            continue;
        }
        let title = fs::read_to_string(path.with_extension("title"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("Local Program")
                    .replace(['_', '-'], " ")
            });
        return Some((samples, title));
    }
    None
}

/// A calm 16-second chord loop, original to this project (Apache-2.0).
fn synth_loop() -> Vec<f32> {
    const SECONDS: f32 = 16.0;
    let count = (PROGRAM_RATE * SECONDS) as usize;
    let chords = [
        [261.63, 329.63, 392.00, 493.88],
        [220.00, 261.63, 329.63, 392.00],
        [174.61, 220.00, 261.63, 329.63],
        [196.00, 246.94, 293.66, 392.00],
    ];
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / PROGRAM_RATE;
        let chord = ((t / 4.0) as usize) % chords.len();
        let note = ((t * 2.0) as usize) % 4;
        let local = (t * 2.0) % 1.0;
        let envelope = (-3.0 * local).exp();
        let mut value = 0.12 * (TAU * chords[chord][note] * t).sin() * envelope;
        value += 0.05 * (TAU * chords[chord][0] * 0.5 * t).sin();
        let fade_in = (t / 0.05).min(1.0);
        let fade_out = ((SECONDS - t) / 0.05).min(1.0);
        samples.push(value * fade_in * fade_out);
    }
    samples
}

fn view_for(info: &StationInfo, vfo_hz: u64, bandwidth_hz: f32) -> StationView {
    let offset = info.freq_hz as f32 - vfo_hz as f32;
    StationView {
        name: info.name.clone(),
        date: String::new(),
        freq_hz: info.freq_hz,
        mode: info.mode,
        program: info.program.clone(),
        offset_hz: offset,
        active: offset.abs() <= bandwidth_hz * 0.5,
        local_audio: info.local_audio,
        on_air: true,
        snr_db: 0.0,
        power_kw: 0.0,
        distance_km: 0.0,
        language: String::new(),
        country: String::new(),
        city: String::new(),
        schedule: "持续播出".into(),
        program_kind: "测试音".into(),
        signal_type: signal_type_for(info.mode).to_string(),
        facts: Vec::new(),
        jammed: false,
    }
}

/// Default signal type of a plain modulation mode (world stations override
/// this with the specific M7 signal type id).
pub fn signal_type_for(mode: Mode) -> &'static str {
    match mode {
        Mode::Am => "broadcast",
        Mode::Usb | Mode::Lsb => "ssb",
        Mode::Cw => "cw",
        Mode::Fm => "fm",
    }
}

/// AM music station at 6.030 MHz.
pub struct Station {
    info: StationInfo,
    program: Program,
    phase: f32,
    qsb_phase: f32,
    level: f32,
    depth: f32,
}

impl Station {
    pub fn new() -> Self {
        let (program, local_audio) = match load_pcm_dir("local_assets/audio/music") {
            Some((samples, title)) => {
                info!("AM music loaded: {title}");
                (Program::new(samples, title), true)
            }
            None => (
                Program::new(synth_loop(), "Internal Test Loop".into()),
                false,
            ),
        };
        Self {
            info: StationInfo {
                name: "Freebird 音乐台".into(),
                freq_hz: AM_FREQ_HZ,
                mode: Mode::Am,
                program: program.title.clone(),
                local_audio,
            },
            program,
            phase: 0.0,
            qsb_phase: 0.0,
            level: 1.8,
            depth: 0.75,
        }
    }

    pub fn view(&self, vfo_hz: u64, bandwidth_hz: f32) -> StationView {
        let mut view = view_for(&self.info, vfo_hz, bandwidth_hz);
        view.facts = vec![
            ("台名".into(), self.info.name.clone()),
            ("节目".into(), self.info.program.clone()),
            (
                "频率".into(),
                format!("{:.3} MHz", self.info.freq_hz as f32 / 1e6),
            ),
        ];
        view
    }

    pub fn render(&mut self, vfo_hz: u64, out: &mut [Complex32]) {
        let offset = self.info.freq_hz as f32 - vfo_hz as f32;
        let audible = offset.abs() < IQ_RATE * 0.5;
        let phase_step = TAU * offset / IQ_RATE;
        for value in out {
            let audio = self.program.next_sample();
            if audible {
                self.phase = (self.phase + phase_step) % TAU;
                self.qsb_phase = (self.qsb_phase + TAU * 0.11 / IQ_RATE) % TAU;
                let envelope = (1.0 + self.depth * audio).max(0.0);
                let gain = self.level * envelope * (1.0 + 0.05 * self.qsb_phase.sin());
                *value += Complex32::new(gain * self.phase.cos(), gain * self.phase.sin());
            }
        }
    }
}

impl Default for Station {
    fn default() -> Self {
        Self::new()
    }
}

pub struct StationWorld {
    am: Station,
    ssb: SsbStation,
    cw: CwStation,
}

impl StationWorld {
    pub fn new() -> Self {
        Self {
            am: Station::new(),
            ssb: SsbStation::new(),
            cw: CwStation::new(CW_FREQ_HZ, 0x00C0_0073),
        }
    }

    pub fn render(&mut self, vfo_hz: u64, out: &mut [Complex32]) {
        self.am.render(vfo_hz, out);
        self.ssb.render(vfo_hz, out);
        self.cw.render(vfo_hz, 8.0, out);
    }

    fn cw_view(&self, vfo_hz: u64, bandwidth_hz: f32) -> StationView {
        let info = StationInfo {
            name: "Freebird CW 信标".into(),
            freq_hz: CW_FREQ_HZ,
            mode: Mode::Cw,
            program: self.cw.content_summary(),
            local_audio: false,
        };
        let mut view = view_for(&info, vfo_hz, bandwidth_hz);
        view.facts = self.cw.key_facts();
        view
    }

    pub fn views(&self, vfo_hz: u64, bandwidth_hz: f32) -> Vec<StationView> {
        vec![
            self.am.view(vfo_hz, bandwidth_hz),
            self.ssb.view(vfo_hz, bandwidth_hz),
            self.cw_view(vfo_hz, bandwidth_hz),
        ]
    }
}

impl Default for StationWorld {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synth_loop_is_audible() {
        let samples = synth_loop();
        assert_eq!(samples.len(), (PROGRAM_RATE * 16.0) as usize);
        let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
        assert!(rms > 0.01, "rms={rms}");
    }

    #[test]
    fn station_renders_a_carrier() {
        let mut station = Station::new();
        let mut iq = vec![Complex32::ZERO; 480];
        station.render(AM_FREQ_HZ, &mut iq);
        let power = iq.iter().map(|z| z.norm_sqr()).sum::<f32>() / iq.len() as f32;
        assert!(power > 0.001, "power={power}");
    }

    #[test]
    fn world_has_three_stations() {
        let world = StationWorld::new();
        let views = world.views(AM_FREQ_HZ, 6000.0);
        assert_eq!(views.len(), 3);
        assert!(views[0].active);
        assert_eq!(views[1].mode, Mode::Lsb);
        assert_eq!(views[2].mode, Mode::Cw);
    }
}
