//! M4 shortwave world: scheduled stations, propagation, fading and band noise.
//!
//! Frequency/schedule reference: HFCC B26 (Nov 2026) plus the freebird-sdr
//! receiver experiments. Station names and programme content are fictional;
//! only frequencies, times, sites and power are grounded in the reference data.

use std::f32::consts::TAU;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use bevy::log::{info, warn};
use num_complex::Complex32;
use time::OffsetDateTime;

use crate::radio::{IQ_SAMPLE_RATE, Mode};
use crate::station::{StationView, load_pcm_dir};

const PROGRAM_RATE: f32 = 12_000.0;
const STEP: f32 = PROGRAM_RATE / IQ_SAMPLE_RATE as f32;
const RECEIVER_LAT: f32 = 39.9042;
const RECEIVER_LON: f32 = 116.4074;
const DATA_PATH: &str = "assets/data/world_stations.tsv";

/// Measured antenna-noise profile from `antenna-survey-20261130`.
const NOISE_PROFILE: &[(f32, f32)] = &[
    (3.5e6, -103.8),
    (5.0e6, -103.4),
    (7.05e6, -92.1),
    (7.2e6, -91.4),
    (9.5e6, -91.5),
    (10.1e6, -88.2),
    (11.7e6, -87.0),
    (14.1e6, -91.7),
    (15.2e6, -91.4),
    (17.8e6, -89.4),
    (21.1e6, -88.3),
    (28.1e6, -92.6),
];

#[derive(Clone, Debug, Default)]
pub struct WorldStatus {
    pub sfi: f32,
    pub kp: f32,
    pub active_count: usize,
    pub utc_hhmm: u16,
    pub noise_dbfs: f32,
    pub receiver: String,
}

#[derive(Clone, Copy, Debug)]
struct Schedule {
    start_min: u16,
    end_min: u16,
}

impl Schedule {
    fn active(&self, minute: u16) -> bool {
        if self.start_min == self.end_min {
            true
        } else if self.start_min < self.end_min {
            minute >= self.start_min && minute < self.end_min
        } else {
            minute >= self.start_min || minute < self.end_min
        }
    }

    fn label(&self) -> String {
        if self.start_min == self.end_min {
            "全天".into()
        } else {
            let end_h = self.end_min / 60;
            let end_m = self.end_min % 60;
            format!(
                "{:02}{:02}–{:02}{:02} UTC",
                self.start_min / 60,
                self.start_min % 60,
                end_h,
                end_m
            )
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProgramKind {
    Music,
    News,
    Talk,
    Tones,
}

impl ProgramKind {
    fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "music" => Self::Music,
            "news" => Self::News,
            "tones" => Self::Tones,
            _ => Self::Talk,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Music => "音乐",
            Self::News => "新闻",
            Self::Talk => "谈话",
            Self::Tones => "间隔信号",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::News => "news",
            Self::Talk => "talk",
            Self::Tones => "tones",
        }
    }
}

struct WorldProgram {
    samples: Arc<Vec<f32>>,
    pos: f32,
    used_local: bool,
}

impl WorldProgram {
    fn new(kind: ProgramKind, seed: u32, local_music: Option<Arc<Vec<f32>>>) -> Self {
        if kind == ProgramKind::Music
            && let Some(samples) = local_music
        {
            return Self {
                samples,
                pos: 0.0,
                used_local: true,
            };
        }
        let samples = match kind {
            ProgramKind::Music => synth_music(seed),
            ProgramKind::News => synth_voice(seed, 10.0, true),
            ProgramKind::Talk => synth_voice(seed, 8.0, false),
            ProgramKind::Tones => synth_tones(seed),
        };
        Self {
            samples: Arc::new(samples),
            pos: 0.0,
            used_local: false,
        }
    }

    fn next_sample(&mut self) -> f32 {
        let len = self.samples.len();
        if len < 2 {
            return 0.0;
        }
        let index = self.pos as usize;
        let frac = self.pos - index as f32;
        let sample =
            self.samples[index] + (self.samples[(index + 1) % len] - self.samples[index]) * frac;
        self.pos += STEP;
        if self.pos >= len as f32 {
            self.pos -= len as f32;
        }
        sample
    }
}

struct WorldStation {
    name: String,
    country: String,
    city: String,
    lat: f32,
    lon: f32,
    language: String,
    frequency_hz: u64,
    power_kw: f32,
    schedule: Schedule,
    program_kind: ProgramKind,
    jammed: bool,
    program: WorldProgram,
    phase: f32,
    jam_phase: f32,
    fade_phase: f32,
    fade_rate: f32,
    fade_depth: f32,
    audio_phase: f32,
    distance_km: f32,
    base_snr: f32,
    level: f32,
    depth: f32,
}

impl WorldStation {
    #[allow(clippy::too_many_arguments)]
    fn new(
        name: String,
        country: String,
        city: String,
        lat: f32,
        lon: f32,
        language: String,
        frequency_hz: u64,
        power_kw: f32,
        schedule: Schedule,
        program_kind: ProgramKind,
        seed: u32,
        local_music: Option<Arc<Vec<f32>>>,
        jammed: bool,
    ) -> Self {
        let distance_km = haversine(RECEIVER_LAT, RECEIVER_LON, lat, lon);
        let phase = (seed as f32 * 0.618_034) % TAU;
        let fade_phase = (seed as f32 * 0.137) % TAU;
        let fade_rate = 0.03 + (seed % 7) as f32 * 0.009;
        let fade_depth = 0.18 + (seed % 5) as f32 * 0.055;
        Self {
            name,
            country,
            city,
            lat,
            lon,
            language,
            frequency_hz,
            power_kw,
            schedule,
            program_kind,
            jammed,
            program: WorldProgram::new(program_kind, seed, local_music),
            phase,
            jam_phase: phase * 1.7,
            fade_phase,
            fade_rate,
            fade_depth,
            audio_phase: 0.0,
            distance_km,
            base_snr: 0.0,
            level: 0.0,
            depth: 0.72 + (seed % 4) as f32 * 0.03,
        }
    }

    fn on_air(&self, minute: u16) -> bool {
        self.schedule.active(minute)
    }

    fn update(&mut self, minute: u16, sfi: f32) {
        self.base_snr = estimate_snr(
            self.frequency_hz,
            self.power_kw,
            self.distance_km,
            self.lat,
            self.lon,
            sfi,
            utc_minutes_to_now(minute),
        );
        if self.jammed {
            self.base_snr -= 14.0;
        }
        let noise = noise_amplitude(self.frequency_hz as f32);
        self.level = (0.028 * noise * 10.0f32.powf(self.base_snr / 20.0)).clamp(0.01, 3.2);
    }

    fn fade_gain(&self) -> f32 {
        let fade = 1.0
            + self.fade_depth
                * (self.fade_phase.sin() + 0.45 * (self.fade_phase * 2.3 + 0.7).sin());
        fade.clamp(0.22, 2.0)
    }

    fn render(&mut self, vfo_hz: u64, out: &mut [Complex32]) {
        if !self.on_air(utc_minutes_now()) {
            return;
        }
        let offset = self.frequency_hz as f32 - vfo_hz as f32;
        let audible = offset.abs() < IQ_SAMPLE_RATE as f32 * 0.5;
        let phase_step = TAU * offset / IQ_SAMPLE_RATE as f32;
        let fade = self.fade_gain();
        for value in out {
            let audio = self.program.next_sample();
            self.audio_phase = (self.audio_phase + TAU * 0.7 / IQ_SAMPLE_RATE as f32) % TAU;
            if audible {
                self.phase = (self.phase + phase_step) % TAU;
                self.fade_phase =
                    (self.fade_phase + TAU * self.fade_rate / IQ_SAMPLE_RATE as f32) % TAU;
                let selective = 1.0 + 0.1 * self.audio_phase.sin();
                let envelope = (1.0 + self.depth * audio * selective).max(0.0);
                let gain = self.level * fade * envelope;
                *value += Complex32::new(gain * self.phase.cos(), gain * self.phase.sin());
                if self.jammed {
                    self.jam_phase =
                        (self.jam_phase + TAU * (offset + 850.0) / IQ_SAMPLE_RATE as f32) % TAU;
                    let buzz = 0.55 + 0.45 * (self.audio_phase * 19.0).sin().abs();
                    let jam_gain = self.level * 0.3 * buzz;
                    *value += Complex32::new(
                        jam_gain * self.jam_phase.cos(),
                        jam_gain * self.jam_phase.sin(),
                    );
                }
            }
        }
    }

    fn view(&self, vfo_hz: u64, bandwidth_hz: f32, minute: u16) -> Option<StationView> {
        if !self.on_air(minute) {
            return None;
        }
        let offset = self.frequency_hz as f32 - vfo_hz as f32;
        let snr = self.base_snr + 20.0 * self.fade_gain().log10();
        Some(StationView {
            name: self.name.clone(),
            freq_hz: self.frequency_hz,
            mode: Mode::Am,
            program: self.program_kind.label().to_string(),
            offset_hz: offset,
            active: offset.abs() <= bandwidth_hz * 0.5,
            local_audio: self.program.used_local,
            on_air: true,
            snr_db: snr,
            power_kw: self.power_kw,
            distance_km: self.distance_km,
            language: self.language.clone(),
            country: self.country.clone(),
            city: self.city.clone(),
            schedule: self.schedule.label(),
            program_kind: self.program_kind.id().to_string(),
            jammed: self.jammed,
        })
    }
}

pub struct World {
    stations: Vec<WorldStation>,
    sfi: f32,
    kp: f32,
}

impl World {
    pub fn new() -> Self {
        let music = load_music();
        let mut stations = Vec::new();
        match fs::read_to_string(Path::new(DATA_PATH)) {
            Ok(text) => stations = parse_world(&text, music.clone()),
            Err(error) => warn!("world data unavailable: {error}"),
        }
        if stations.is_empty() {
            stations = parse_world(BUILTIN, music);
        }
        info!("world: {} stations", stations.len());
        let now = OffsetDateTime::now_utc();
        let sfi = solar_flux(now);
        let kp = 1.0 + 2.0 * ((now.ordinal() as f32 * 0.37).sin().abs());
        Self { stations, sfi, kp }
    }

    pub fn render(&mut self, vfo_hz: u64, out: &mut [Complex32]) {
        let minute = utc_minutes_now();
        let sfi = self.sfi;
        for station in &mut self.stations {
            station.update(minute, sfi);
            station.render(vfo_hz, out);
        }
    }

    pub fn views(&self, vfo_hz: u64, bandwidth_hz: f32) -> Vec<StationView> {
        let minute = utc_minutes_now();
        self.stations
            .iter()
            .filter_map(|station| station.view(vfo_hz, bandwidth_hz, minute))
            .collect()
    }

    pub fn status(&self, vfo_hz: u64) -> WorldStatus {
        let minute = utc_minutes_now();
        WorldStatus {
            sfi: self.sfi,
            kp: self.kp,
            active_count: self.stations.iter().filter(|s| s.on_air(minute)).count(),
            utc_hhmm: minute,
            noise_dbfs: noise_dbfs(vfo_hz as f32),
            receiver: "北京".into(),
        }
    }

    /// Relative receiver noise for the current VFO, calibrated to the measured
    /// antenna survey. 7.2 MHz is the reference (1.0).
    pub fn noise_amplitude(&self, vfo_hz: u64) -> f32 {
        noise_amplitude(vfo_hz as f32)
    }

    #[cfg(test)]
    fn station_count(&self) -> usize {
        self.stations.len()
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

fn hhmm_to_minutes(value: u16) -> u16 {
    (value / 100) * 60 + value % 100
}

fn parse_world(text: &str, music: Option<Arc<Vec<f32>>>) -> Vec<WorldStation> {
    let mut stations = Vec::new();
    let mut music = music;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('|').map(str::trim).collect();
        if fields.len() < 13 {
            warn!("world line {}: expected 13 fields", index + 1);
            continue;
        }
        let (Ok(lat), Ok(lon), Ok(power_kw), Ok(freq_khz)) = (
            fields[4].parse::<f32>(),
            fields[5].parse::<f32>(),
            fields[10].parse::<f32>(),
            fields[9].parse::<u32>(),
        ) else {
            warn!("world line {}: bad number", index + 1);
            continue;
        };
        let (Ok(start), Ok(end)) = (fields[7].parse::<u16>(), fields[8].parse::<u16>()) else {
            warn!("world line {}: bad time", index + 1);
            continue;
        };
        if fields[6] != "am" {
            continue;
        }
        let program_kind = ProgramKind::parse(fields[12]);
        let local_music = if program_kind == ProgramKind::Music {
            music.take()
        } else {
            None
        };
        let jammed = fields
            .get(13)
            .is_some_and(|value| matches!(*value, "jam" | "jammed"));
        let station = WorldStation::new(
            fields[1].to_string(),
            fields[2].to_string(),
            fields[3].to_string(),
            lat,
            lon,
            fields[11].to_string(),
            freq_khz as u64 * 1000,
            power_kw,
            Schedule {
                start_min: hhmm_to_minutes(start),
                end_min: if end == 2400 {
                    1440
                } else {
                    hhmm_to_minutes(end)
                },
            },
            program_kind,
            (index as u32 + 1).wrapping_mul(2_654_435_761),
            local_music,
            jammed,
        );
        stations.push(station);
    }
    stations
}

fn load_music() -> Option<Arc<Vec<f32>>> {
    let (mut samples, title) = load_pcm_dir("local_assets/audio/music")?;
    normalize(&mut samples, 0.12);
    info!("world music: {title}");
    Some(Arc::new(samples))
}

fn normalize(samples: &mut [f32], target_rms: f32) {
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt();
    if rms < 1e-6 {
        return;
    }
    let gain = target_rms / rms;
    for sample in samples {
        *sample = (*sample * gain).clamp(-0.9, 0.9);
    }
}

fn synth_music(seed: u32) -> Vec<f32> {
    const SECONDS: f32 = 12.0;
    let count = (PROGRAM_RATE * SECONDS) as usize;
    let root = 196.0 + (seed % 7) as f32 * 12.0;
    let ratios = [1.0, 1.25, 1.5, 1.875, 2.0];
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / PROGRAM_RATE;
        let chord = ((t / 3.0) as usize) % 4;
        let note = ((t * 1.5) as usize) % ratios.len();
        let local = (t * 1.5) % 1.0;
        let envelope = (-2.5 * local).exp();
        let frequency = root * ratios[(note + chord) % ratios.len()];
        let mut value = 0.18 * (TAU * frequency * t).sin() * envelope;
        value += 0.06 * (TAU * root * 0.5 * t).sin();
        let fade = (t / 0.05).min(1.0) * ((SECONDS - t) / 0.05).min(1.0);
        samples.push(value * fade);
    }
    normalize(&mut samples, 0.12);
    samples
}

fn synth_voice(seed: u32, seconds: f32, news: bool) -> Vec<f32> {
    let count = (PROGRAM_RATE * seconds) as usize;
    let base = 105.0 + (seed % 9) as f32 * 4.0;
    let rate = if news { 2.2 } else { 3.1 } + (seed % 5) as f32 * 0.13;
    let mut samples = Vec::with_capacity(count);
    let mut noise = seed | 1;
    for i in 0..count {
        let t = i as f32 / PROGRAM_RATE;
        let syllable = (t * rate) % 1.0;
        let envelope = (std::f32::consts::PI * syllable).sin().max(0.0).powi(2);
        let pitch = base + 12.0 * (TAU * 0.7 * t + seed as f32).sin();
        let mut voiced = 0.0;
        for harmonic in 1..9 {
            voiced += (TAU * pitch * harmonic as f32 * t).sin() / harmonic as f32;
        }
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        let consonant = (noise & 0xff) as f32 / 255.0 - 0.5;
        let consonant_gain = if syllable < 0.08 { 0.5 } else { 0.04 };
        let fade = (t / 0.04).min(1.0) * ((seconds - t) / 0.04).min(1.0);
        samples.push((0.2 * voiced + consonant * consonant_gain) * envelope * fade);
    }
    normalize(&mut samples, 0.12);
    samples
}

fn synth_tones(seed: u32) -> Vec<f32> {
    let count = (PROGRAM_RATE * 8.0) as usize;
    let root = 520.0 + (seed % 5) as f32 * 60.0;
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / PROGRAM_RATE;
        let phrase = t % 4.0;
        let active = phrase < 2.1;
        let note = if phrase < 0.7 {
            1.0
        } else if phrase < 1.4 {
            1.25
        } else {
            1.5
        };
        let local = phrase % 0.7;
        let envelope = if active {
            (std::f32::consts::PI * local / 0.7).sin().max(0.0)
        } else {
            0.0
        };
        samples.push(0.25 * (TAU * root * note * t).sin() * envelope);
    }
    normalize(&mut samples, 0.12);
    samples
}

fn noise_dbfs(freq_hz: f32) -> f32 {
    if freq_hz <= NOISE_PROFILE[0].0 {
        return NOISE_PROFILE[0].1;
    }
    for pair in NOISE_PROFILE.windows(2) {
        let (f0, db0) = pair[0];
        let (f1, db1) = pair[1];
        if freq_hz <= f1 {
            let k = (freq_hz - f0) / (f1 - f0);
            return db0 + (db1 - db0) * k;
        }
    }
    NOISE_PROFILE.last().map(|p| p.1).unwrap_or(-92.0)
}

fn noise_amplitude(freq_hz: f32) -> f32 {
    let db = noise_dbfs(freq_hz);
    10.0f32.powf((db + 91.4) / 20.0).clamp(0.12, 2.2)
}

fn utc_minutes_now() -> u16 {
    let now = OffsetDateTime::now_utc();
    now.hour() as u16 * 60 + now.minute() as u16
}

fn utc_minutes_to_now(minute: u16) -> OffsetDateTime {
    let now = OffsetDateTime::now_utc();
    now.replace_hour((minute / 60).min(23) as u8)
        .unwrap_or(now)
        .replace_minute((minute % 60) as u8)
        .unwrap_or(now)
}

fn solar_flux(now: OffsetDateTime) -> f32 {
    let day = now.ordinal() as f32;
    120.0 + 24.0 * (TAU * (day / 365.0 + 0.22)).sin() + 8.0 * (TAU * day / 27.0).sin()
}

fn haversine(lat1: f32, lon1: f32, lat2: f32, lon2: f32) -> f32 {
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat * 0.5).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon * 0.5).sin().powi(2);
    2.0 * 6_371.0 * a.sqrt().clamp(0.0, 1.0).asin()
}

fn solar_elevation(lat: f32, lon: f32, now: OffsetDateTime) -> f32 {
    let day = now.ordinal() as f32;
    let declination = 23.44f32.to_radians() * (TAU * (day - 80.0) / 365.0).sin();
    let hours = now.hour() as f32 + now.minute() as f32 / 60.0;
    let solar_time = hours + lon / 15.0;
    let hour_angle = (solar_time - 12.0) * 15.0f32.to_radians();
    let lat = lat.to_radians();
    (lat.sin() * declination.sin() + lat.cos() * declination.cos() * hour_angle.cos())
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
}

fn estimate_snr(
    freq_hz: u64,
    power_kw: f32,
    distance_km: f32,
    tx_lat: f32,
    tx_lon: f32,
    sfi: f32,
    now: OffsetDateTime,
) -> f32 {
    let freq_mhz = freq_hz as f32 / 1e6;
    let path_lat = (tx_lat + RECEIVER_LAT) * 0.5;
    let path_lon = (tx_lon + RECEIVER_LON) * 0.5;
    let elevation = solar_elevation(path_lat, path_lon, now);
    let day = elevation > -6.0;
    let band_bonus = if freq_mhz < 10.0 {
        if day { -2.0 } else { 6.0 }
    } else if freq_mhz < 14.0 {
        if day { 3.0 } else { 0.0 }
    } else if day {
        7.0
    } else {
        -3.0
    };
    let power = 10.0 * power_kw.max(0.1).log10();
    let distance = 20.0 * (distance_km / 500.0).max(1.0).log10();
    let frequency = 10.0 * (freq_mhz / 7.0).max(0.1).log10();
    (20.0 + power - distance - frequency + band_bonus + (sfi - 150.0) / 15.0).clamp(-8.0, 46.0)
}

const BUILTIN: &str = "\
# fallback world\n\
demo_6000|中央音乐之声|中国|北京|39.95|116.45|am|0000|2400|6000|100|中文|music\n\
demo_7300|平壤之声|朝鲜|平壤|39.02|125.75|am|1300|1400|7300|50|韩语|talk\n\
demo_15515|晨光广播|菲律宾|博卡韦|14.85|120.95|am|1000|1600|15515|100|中文|talk\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_file_has_world() {
        let world = World::new();
        assert!(
            world.station_count() >= 20,
            "count={}",
            world.station_count()
        );
    }

    #[test]
    fn jammed_station_is_flagged() {
        let world = World::new();
        let station = world
            .stations
            .iter()
            .find(|station| station.name == "华北生活台")
            .expect("jammed station");
        assert!(station.jammed);
    }

    #[test]
    fn hhmm_conversion_is_correct() {
        assert_eq!(hhmm_to_minutes(1000), 600);
        assert_eq!(hhmm_to_minutes(1705), 1025);
        assert_eq!(hhmm_to_minutes(0), 0);
    }

    #[test]
    fn overnight_schedule_wraps() {
        let schedule = Schedule {
            start_min: 23 * 60,
            end_min: 5 * 60,
        };
        assert!(schedule.active(0));
        assert!(schedule.active(4 * 60 + 59));
        assert!(!schedule.active(12 * 60));
        assert!(schedule.active(23 * 60 + 30));
    }

    #[test]
    fn low_band_noise_is_lower() {
        assert!(noise_amplitude(3.5e6) < noise_amplitude(7.2e6));
        assert!((noise_amplitude(7.2e6) - 1.0).abs() < 0.05);
    }

    #[test]
    fn measured_7300_snr_is_plausible() {
        let now = utc_minutes_to_now(13 * 60 + 30);
        let snr = estimate_snr(7_300_000, 50.0, 950.0, 39.02, 125.75, solar_flux(now), now);
        assert!((25.0..45.0).contains(&snr), "snr={snr}");
    }

    #[test]
    fn world_renders_active_station() {
        let mut world = World::new();
        let mut iq = vec![Complex32::ZERO; 480];
        world.render(6_000_000, &mut iq);
        let power = iq.iter().map(|z| z.norm_sqr()).sum::<f32>() / iq.len() as f32;
        assert!(power > 0.00001, "power={power}");
    }
}
