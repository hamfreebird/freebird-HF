//! M4 shortwave world: scheduled stations, propagation, fading and band noise.
//!
//! Fictional world generation: 240 scheduled station/QSO events per band per
//! 24-hour cycle. Frequencies and propagation are physically plausible, but
//! every station, region, call sign and programme is invented.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::fs;
use std::sync::Arc;

use num_complex::Complex32;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use time::OffsetDateTime;

use crate::calendar;
use crate::content::ContentLibrary;
use crate::radio::{BANDS, IQ_SAMPLE_RATE, Mode, band_for_freq};
use crate::station::StationView;
use crate::station::signal_type_for;
use crate::station::special::{JammerKind, SignalGen};

const PROGRAM_RATE: f32 = 12_000.0;
const STEP: f32 = PROGRAM_RATE / IQ_SAMPLE_RATE as f32;
const RECEIVER_LAT: f32 = 12.0;
const RECEIVER_LON: f32 = 34.0;
const EVENTS_PER_BAND: usize = 240;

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
    pub date: String,
    pub day: u8,
    pub sfi: f32,
    pub kp: f32,
    pub active_count: usize,
    pub utc_hhmm: u16,
    pub noise_dbfs: f32,
    pub receiver: String,
    pub band_counts: Vec<(String, usize)>,
    pub todays_authored: Vec<String>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ProgramKind {
    Music,
    News,
    Talk,
    Tones,
}

impl ProgramKind {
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

#[derive(Default)]
struct ProgramCache {
    samples: HashMap<(ProgramKind, u32), Arc<Vec<f32>>>,
}

struct WorldProgram {
    samples: Arc<Vec<f32>>,
    title: String,
    pos: f32,
    used_local: bool,
}

impl WorldProgram {
    fn new(
        kind: ProgramKind,
        seed: u32,
        content: &ContentLibrary,
        cache: &mut ProgramCache,
    ) -> Self {
        let kind_id = match kind {
            ProgramKind::Music => "music",
            ProgramKind::News => "news",
            ProgramKind::Talk => "talk",
            ProgramKind::Tones => "tones",
        };
        if let Some(track) = content.choose(kind_id, seed) {
            return Self {
                samples: track.samples.clone(),
                title: track.title.clone(),
                pos: 0.0,
                used_local: true,
            };
        }
        let variant = seed % 8;
        let samples = cache
            .samples
            .entry((kind, variant))
            .or_insert_with(|| {
                Arc::new(match kind {
                    ProgramKind::Music => synth_music(seed),
                    ProgramKind::News => synth_voice(seed, 10.0, true),
                    ProgramKind::Talk => synth_voice(seed, 8.0, false),
                    ProgramKind::Tones => synth_tones(seed),
                })
            })
            .clone();
        Self {
            samples,
            title: format!("合成{} #{}", kind.label(), variant),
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
    mode: Mode,
    power_kw: f32,
    schedule: Schedule,
    program_kind: ProgramKind,
    band: String,
    signal_type: String,
    jammed: bool,
    day: Option<u8>,
    qso_seed: u64,
    qso_duration: u16,
    program_title: String,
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
        mode: Mode,
        power_kw: f32,
        schedule: Schedule,
        program_kind: ProgramKind,
        band: String,
        day: Option<u8>,
        qso_seed: u64,
        qso_duration: u16,
        seed: u32,
        content: &ContentLibrary,
        cache: &mut ProgramCache,
        jammed: bool,
    ) -> Self {
        let distance_km = haversine(RECEIVER_LAT, RECEIVER_LON, lat, lon);
        let phase = (seed as f32 * 0.618_034) % TAU;
        let fade_phase = (seed as f32 * 0.137) % TAU;
        let fade_rate = 0.03 + (seed % 7) as f32 * 0.009;
        let fade_depth = 0.18 + (seed % 5) as f32 * 0.055;
        let mut station = Self {
            name,
            country,
            city,
            lat,
            lon,
            language,
            frequency_hz,
            mode,
            power_kw,
            schedule,
            program_kind,
            band,
            signal_type: signal_type_for(mode).to_string(),
            jammed,
            day,
            qso_seed,
            qso_duration,
            program_title: String::new(),
            program: WorldProgram::new(program_kind, seed, content, cache),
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
        };
        station.program_title = station.program.title.clone();
        station
    }

    #[cfg(test)]
    fn date_label_for(&self, day: u8) -> String {
        calendar::date_label(self.day.unwrap_or(day))
    }

    fn on_air(&self, day: u8, minute: u16) -> bool {
        if self.day.is_some_and(|only| only != day) {
            return false;
        }
        self.schedule.active(minute)
    }

    fn apply_day(&mut self, day: u8) {
        if self.qso_seed == 0 || self.qso_duration == 0 {
            return;
        }
        let mut hash = self.qso_seed ^ (day as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        hash ^= hash >> 30;
        hash = hash.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        hash ^= hash >> 27;
        hash = hash.wrapping_mul(0x94D0_49BB_1331_11EB);
        hash ^= hash >> 31;
        let start = (hash % 1_440) as u16;
        self.schedule = Schedule {
            start_min: start,
            end_min: (start + self.qso_duration) % 1_440,
        };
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

    fn render(&mut self, vfo_hz: u64, day: u8, minute: u16, out: &mut [Complex32]) {
        if !self.on_air(day, minute) {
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

    fn view(&self, vfo_hz: u64, bandwidth_hz: f32, day: u8, minute: u16) -> Option<StationView> {
        if !self.on_air(day, minute) {
            return None;
        }
        let offset = self.frequency_hz as f32 - vfo_hz as f32;
        let snr = self.base_snr + 20.0 * self.fade_gain().log10();
        Some(StationView {
            name: self.name.clone(),
            date: calendar::date_label(self.day.unwrap_or(day)),
            freq_hz: self.frequency_hz,
            mode: self.mode,
            program: self.program_title.clone(),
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
            signal_type: self.signal_type.clone(),
            facts: vec![
                ("台名".into(), self.name.clone()),
                (
                    "频率".into(),
                    format!("{:.1} kHz", self.frequency_hz as f32 / 1000.0),
                ),
                ("节目".into(), self.program_title.clone()),
            ],
            jammed: self.jammed,
        })
    }
}

/// Fixed-frequency M7 showcase stations (numbers, time, RTTY, weather/VOLMET,
/// OTH radar, jammers, FM/CB and an AM music station). Always on air so the
/// 40m cluster and the utility spots are visible at any UTC minute.
struct SpecialStation {
    name: String,
    country: String,
    city: String,
    lat: f32,
    lon: f32,
    language: String,
    frequency_hz: u64,
    mode: Mode,
    power_kw: f32,
    signal_type: &'static str,
    program_kind: &'static str,
    generator: SignalGen,
    fade_phase: f32,
    fade_rate: f32,
    fade_depth: f32,
    distance_km: f32,
    base_snr: f32,
    level: f32,
}

impl SpecialStation {
    #[allow(clippy::too_many_arguments)]
    fn new(
        name: &str,
        country: &str,
        city: &str,
        lat: f32,
        lon: f32,
        language: &str,
        frequency_hz: u64,
        mode: Mode,
        power_kw: f32,
        signal_type: &'static str,
        program_kind: &'static str,
        seed: u32,
        generator: SignalGen,
    ) -> Self {
        debug_assert_eq!(signal_type, generator.signal_type());
        Self {
            name: name.to_string(),
            country: country.to_string(),
            city: city.to_string(),
            lat,
            lon,
            language: language.to_string(),
            frequency_hz,
            mode,
            power_kw,
            signal_type,
            program_kind,
            generator,
            fade_phase: (seed as f32 * 0.137) % TAU,
            fade_rate: 0.05 + (seed % 5) as f32 * 0.011,
            fade_depth: 0.12 + (seed % 4) as f32 * 0.04,
            distance_km: haversine(RECEIVER_LAT, RECEIVER_LON, lat, lon),
            base_snr: 0.0,
            level: 0.0,
        }
    }

    fn on_air(&self) -> bool {
        true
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
        let noise = noise_amplitude(self.frequency_hz as f32);
        self.level = (0.028 * noise * 10.0f32.powf(self.base_snr / 20.0)).clamp(0.01, 3.2);
    }

    fn fade_gain(&self) -> f32 {
        let fade = 1.0
            + self.fade_depth
                * (self.fade_phase.sin() + 0.45 * (self.fade_phase * 2.3 + 0.7).sin());
        fade.clamp(0.35, 1.6)
    }

    fn render(&mut self, vfo_hz: u64, minute: u16, sfi: f32, out: &mut [Complex32]) {
        self.update(minute, sfi);
        self.generator.set_minute(minute);
        let gain = self.level * self.fade_gain();
        self.generator.render(vfo_hz, gain, out);
        self.fade_phase = (self.fade_phase
            + TAU * self.fade_rate * out.len() as f32 / IQ_SAMPLE_RATE as f32)
            % TAU;
    }

    fn view(&self, vfo_hz: u64, bandwidth_hz: f32, day: u8) -> StationView {
        let offset = self.frequency_hz as f32 - vfo_hz as f32;
        let snr = self.base_snr + 20.0 * self.fade_gain().log10();
        StationView {
            name: self.name.clone(),
            date: calendar::date_label(day),
            freq_hz: self.frequency_hz,
            mode: self.mode,
            program: self.generator.content_summary(),
            offset_hz: offset,
            active: offset.abs() <= bandwidth_hz * 0.5,
            local_audio: false,
            on_air: true,
            snr_db: snr,
            power_kw: self.power_kw,
            distance_km: self.distance_km,
            language: self.language.clone(),
            country: self.country.clone(),
            city: self.city.clone(),
            schedule: "全天".into(),
            program_kind: self.program_kind.to_string(),
            signal_type: self.signal_type.to_string(),
            facts: self.generator.key_facts(),
            jammed: false,
        }
    }
}

/// The M7 showcase roster: a 40m cluster (7002.5–7048.5 kHz) that puts nine
/// distinct signal forms in one 96 kHz waterfall view, plus utility spots
/// (10 MHz time station, 27 MHz CB, 29.6 MHz 10m FM repeater).
fn special_stations() -> Vec<SpecialStation> {
    let mut stations = vec![
        SpecialStation::new(
            "雾湾之声音乐台",
            "雾湾",
            "白潮",
            14.2,
            35.4,
            "共通语",
            7_002_500,
            Mode::Am,
            80.0,
            "broadcast",
            "music",
            0x4D37_0001,
            SignalGen::am_music(7_002_500, 0x4D37_0001),
        ),
        SpecialStation::new(
            "雾湾数字电台",
            "雾湾",
            "白潮",
            14.4,
            36.8,
            "共通语",
            7_006_500,
            Mode::Am,
            60.0,
            "numbers",
            "numbers",
            0x4D37_0002,
            SignalGen::numbers(7_006_500, 0x4D37_0002),
        ),
        SpecialStation::new(
            "压制干扰源（噪声）",
            "雾湾",
            "白潮",
            13.4,
            33.2,
            "共通语",
            7_010_500,
            Mode::Am,
            50.0,
            "jammer",
            "jammer",
            0x4D37_0003,
            SignalGen::jammer(7_010_500, JammerKind::Noise, 0x4D37_0003),
        ),
        SpecialStation::new(
            "雾湾气象广播",
            "雾湾",
            "白潮",
            14.9,
            38.1,
            "中文",
            7_014_500,
            Mode::Am,
            70.0,
            "weather",
            "weather",
            0x4D37_0004,
            SignalGen::weather(7_014_500, 0x4D37_0004),
        ),
        SpecialStation::new(
            "雾湾 VOLMET",
            "雾湾",
            "白潮",
            14.6,
            37.3,
            "English",
            7_018_500,
            Mode::Am,
            65.0,
            "volmet",
            "volmet",
            0x4D37_0005,
            SignalGen::weather(7_018_500, 0x4D37_0005),
        ),
        SpecialStation::new(
            "雾湾 RTTY 台",
            "雾湾",
            "白潮",
            14.1,
            36.0,
            "English",
            7_022_500,
            Mode::Usb,
            55.0,
            "rtty",
            "rtty",
            0x4D37_0006,
            SignalGen::rtty(7_022_500, 0x4D37_0006),
        ),
        SpecialStation::new(
            "雾湾 OTH 雷达",
            "雾湾",
            "白潮",
            14.3,
            36.4,
            "共通语",
            7_040_500,
            Mode::Am,
            90.0,
            "radar",
            "radar",
            0x4D37_0007,
            SignalGen::radar(7_040_500, 0x4D37_0007),
        ),
        SpecialStation::new(
            "压制干扰源（音乐）",
            "雾湾",
            "白潮",
            13.7,
            34.1,
            "共通语",
            7_044_500,
            Mode::Am,
            45.0,
            "jammer",
            "jammer",
            0x4D37_0008,
            SignalGen::jammer(7_044_500, JammerKind::Music, 0x4D37_0008),
        ),
        SpecialStation::new(
            "压制干扰源（扫频）",
            "雾湾",
            "白潮",
            13.9,
            34.8,
            "共通语",
            7_048_500,
            Mode::Am,
            45.0,
            "jammer",
            "jammer",
            0x4D37_0009,
            SignalGen::jammer(7_048_500, JammerKind::Sweep, 0x4D37_0009),
        ),
        SpecialStation::new(
            "契约授时台",
            "雾湾",
            "白潮",
            14.0,
            35.0,
            "共通语",
            10_000_000,
            Mode::Am,
            500.0,
            "time",
            "time",
            0x4D37_000A,
            SignalGen::time(10_000_000, 0x4D37_000A),
        ),
        SpecialStation::new(
            "雾湾 CB 台",
            "雾湾",
            "白潮",
            13.2,
            35.6,
            "共通语",
            27_065_000,
            Mode::Fm,
            40.0,
            "fm",
            "fm",
            0x4D37_000B,
            SignalGen::fm(27_065_000, 0x4D37_000B),
        ),
        SpecialStation::new(
            "雾湾 10m 中继",
            "雾湾",
            "白潮",
            13.8,
            35.2,
            "共通语",
            29_600_000,
            Mode::Fm,
            40.0,
            "fm",
            "fm",
            0x4D37_000C,
            SignalGen::fm(29_600_000, 0x4D37_000C),
        ),
    ];
    let minute = utc_minutes_now();
    for station in &mut stations {
        station.generator.set_minute(minute);
    }
    stations
}

pub struct World {
    stations: Vec<WorldStation>,
    specials: Vec<SpecialStation>,
    sfi: f32,
    kp: f32,
    day: u8,
}

impl World {
    pub fn new() -> Self {
        let content = ContentLibrary::new();
        let mut stations = generate_world(&content);
        for station in &mut stations {
            station.apply_day(1);
        }
        let now = OffsetDateTime::now_utc();
        let sfi = solar_flux(now);
        let kp = 1.0 + 2.0 * ((now.ordinal() as f32 * 0.37).sin().abs());
        Self {
            stations,
            specials: special_stations(),
            sfi,
            kp,
            day: 1,
        }
    }

    pub fn set_day(&mut self, day: u8) {
        let day = day.clamp(1, calendar::DAYS);
        if day == self.day {
            return;
        }
        self.day = day;
        for station in &mut self.stations {
            station.apply_day(day);
        }
    }

    pub fn render(&mut self, vfo_hz: u64, out: &mut [Complex32]) {
        let minute = utc_minutes_now();
        let sfi = self.sfi;
        let day = self.day;
        for station in &mut self.stations {
            if station.on_air(day, minute) {
                station.update(minute, sfi);
                station.render(vfo_hz, day, minute, out);
            }
        }
        for station in &mut self.specials {
            if station.on_air() {
                station.render(vfo_hz, minute, sfi, out);
            }
        }
    }

    pub fn views(&self, vfo_hz: u64, bandwidth_hz: f32) -> Vec<StationView> {
        let minute = utc_minutes_now();
        let mut views: Vec<StationView> = self
            .stations
            .iter()
            .filter_map(|station| station.view(vfo_hz, bandwidth_hz, self.day, minute))
            .collect();
        views.extend(
            self.specials
                .iter()
                .filter(|station| station.on_air())
                .map(|station| station.view(vfo_hz, bandwidth_hz, self.day)),
        );
        views
    }

    /// Amplitudes of strong stations near `vfo_hz`, feeding the M7 receiver
    /// impairment models (third-order intermod and adjacent-channel splatter).
    /// Call after `render` so the propagation levels are current.
    pub fn strong_tones(&self, vfo_hz: u64) -> Vec<(f64, f32)> {
        let limit = IQ_SAMPLE_RATE as f32 * 0.5;
        let mut tones = Vec::new();
        for station in &self.stations {
            if !station.on_air(self.day, utc_minutes_now()) {
                continue;
            }
            if (station.frequency_hz as f32 - vfo_hz as f32).abs() >= limit {
                continue;
            }
            let amplitude = station.level * station.fade_gain();
            if amplitude > 0.35 {
                tones.push((station.frequency_hz as f64, amplitude));
            }
        }
        for station in &self.specials {
            if (station.frequency_hz as f32 - vfo_hz as f32).abs() >= limit {
                continue;
            }
            let amplitude = station.level * station.fade_gain();
            if amplitude > 0.35 {
                tones.push((station.frequency_hz as f64, amplitude));
            }
        }
        tones
    }

    pub fn status(&self, vfo_hz: u64) -> WorldStatus {
        let minute = utc_minutes_now();
        WorldStatus {
            date: calendar::date_label(self.day),
            day: self.day,
            sfi: self.sfi,
            kp: self.kp,
            active_count: self
                .stations
                .iter()
                .filter(|station| station.on_air(self.day, minute))
                .count()
                + self
                    .specials
                    .iter()
                    .filter(|station| station.on_air())
                    .count(),
            utc_hhmm: minute,
            noise_dbfs: noise_dbfs(vfo_hz as f32),
            receiver: "雾湾".into(),
            band_counts: BANDS
                .iter()
                .map(|band| {
                    let count = self
                        .stations
                        .iter()
                        .filter(|station| station.band == band.name)
                        .count();
                    (band.name.to_string(), count)
                })
                .collect(),
            todays_authored: self
                .stations
                .iter()
                .filter(|station| station.day == Some(self.day))
                .map(|station| {
                    format!(
                        "{:02}:{:02}–{:02}:{:02}  {:>6.1} kHz  {}  {}",
                        station.schedule.start_min / 60,
                        station.schedule.start_min % 60,
                        station.schedule.end_min / 60,
                        station.schedule.end_min % 60,
                        station.frequency_hz as f32 / 1000.0,
                        station.name,
                        station.program_title
                    )
                })
                .collect(),
        }
    }

    /// Relative receiver noise for the current VFO, calibrated to the measured
    /// antenna survey. 7.2 MHz is the reference (1.0).
    pub fn noise_amplitude(&self, vfo_hz: u64) -> f32 {
        noise_amplitude(vfo_hz as f32)
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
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

const REGIONS: &[(&str, &str, f32, f32, &str)] = &[
    ("雾湾", "白潮", 12.0, 34.0, "共通语"),
    ("北岸", "赤岭", -8.0, 20.0, "北岸语"),
    ("青岬", "远星", 25.0, -40.0, "青岬语"),
    ("霜原", "镜湖", 45.0, 60.0, "霜原语"),
    ("南礁", "风港", -25.0, 130.0, "南礁语"),
];
const STATION_SUFFIX: &[&str] = &["之声", "广播", "信标", "电台", "短波"];
const QSO_HANDLES: &[&str] = &["Aster", "Morrow", "Kestrel", "Lumen", "Vela", "Orin"];
const BROADCAST_PROGRAMS: &[ProgramKind] = &[
    ProgramKind::Music,
    ProgramKind::News,
    ProgramKind::Talk,
    ProgramKind::Tones,
];

fn generate_world(content: &ContentLibrary) -> Vec<WorldStation> {
    let mut rng = StdRng::seed_from_u64(0x46_52_45_45_42_49_52_44);
    let mut cache = ProgramCache::default();
    let mut stations = Vec::with_capacity(BANDS.len() * EVENTS_PER_BAND);
    for (band_index, band) in BANDS.iter().enumerate() {
        let span = band.end_hz.saturating_sub(band.start_hz).max(5_000);
        let steps = span / 5_000 + 1;
        for event_index in 0..EVENTS_PER_BAND {
            let seed = rng.random::<u32>();
            let region = REGIONS[rng.random::<u32>() as usize % REGIONS.len()];
            let is_qso = rng.random::<f32>() < 0.28;
            let mode = if is_qso {
                match rng.random::<u32>() % 10 {
                    0 => Mode::Cw,
                    1..=4 => Mode::Usb,
                    _ => Mode::Lsb,
                }
            } else {
                Mode::Am
            };
            let program_kind = if is_qso {
                ProgramKind::Talk
            } else {
                BROADCAST_PROGRAMS[rng.random::<u32>() as usize % BROADCAST_PROGRAMS.len()]
            };
            let callsign = format!(
                "FB-{:03}",
                (band_index * EVENTS_PER_BAND + event_index) % 1000
            );
            let name = if is_qso {
                let handle = QSO_HANDLES[rng.random::<u32>() as usize % QSO_HANDLES.len()];
                format!("{callsign} · {handle}")
            } else {
                format!(
                    "{}{}",
                    region.0,
                    STATION_SUFFIX[rng.random::<u32>() as usize % STATION_SUFFIX.len()]
                )
            };
            let offset = rng.random::<u64>() % steps;
            let frequency_hz =
                (band.start_hz + offset * 5_000).min(band.end_hz.saturating_sub(5_000));
            let start_min = rng.random::<u16>() % 1_440;
            let duration = 10 + rng.random::<u16>() % 171;
            let end_min = (start_min + duration) % 1_440;
            let end_min = if end_min == start_min {
                (start_min + 1) % 1_440
            } else {
                end_min
            };
            let power_kw = if is_qso {
                2.0 + rng.random::<f32>() * 48.0
            } else {
                10.0 + rng.random::<f32>() * 290.0
            };
            let jammed = !is_qso && rng.random::<f32>() < 0.015;
            stations.push(WorldStation::new(
                name,
                region.0.to_string(),
                region.1.to_string(),
                region.2,
                region.3,
                region.4.to_string(),
                frequency_hz,
                mode,
                power_kw,
                Schedule { start_min, end_min },
                program_kind,
                band.name.to_string(),
                None,
                if is_qso { seed as u64 } else { 0 },
                if is_qso { duration } else { 0 },
                seed,
                content,
                &mut cache,
                jammed,
            ));
        }
    }
    stations.extend(load_p3_stations(content, &mut cache));
    stations
}

fn load_p3_stations(content: &ContentLibrary, cache: &mut ProgramCache) -> Vec<WorldStation> {
    let station_text = fs::read_to_string("assets/data/p3_stations.tsv").unwrap_or_default();
    let mut meta: HashMap<String, (String, String, String, f32)> = HashMap::new();
    for (index, line) in station_text.lines().enumerate() {
        if index == 0 || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 16 {
            continue;
        }
        let power = fields[6].parse::<f32>().unwrap_or(300.0);
        meta.insert(
            fields[0].to_string(),
            (
                fields[1].to_string(),
                fields[3].to_string(),
                fields[5].to_string(),
                power,
            ),
        );
    }
    let schedule_text = fs::read_to_string("assets/data/p3_schedule.tsv").unwrap_or_default();
    let mut stations = Vec::new();
    for (index, line) in schedule_text.lines().enumerate() {
        if index == 0 || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 15 || fields[14] != "written" {
            continue;
        }
        let Some(day) = calendar::day_from_iso(fields[0]) else {
            continue;
        };
        let Ok(freq) = fields[9].parse::<u64>() else {
            continue;
        };
        let Ok(start) = fields[6].parse::<u16>() else {
            continue;
        };
        let Ok(end) = fields[7].parse::<u16>() else {
            continue;
        };
        let Some((name, country, city, power)) = meta.get(fields[2]) else {
            continue;
        };
        let mut station = WorldStation::new(
            name.clone(),
            country.clone(),
            city.clone(),
            34.5,
            118.2,
            fields[3].to_string(),
            freq * 1_000,
            Mode::Am,
            *power,
            Schedule {
                start_min: start,
                end_min: end.max(start + 1),
            },
            ProgramKind::News,
            band_for_freq(freq * 1_000)
                .map(|band| band.name.to_string())
                .unwrap_or_else(|| "OUT".into()),
            Some(day),
            0,
            0,
            0x5033_0000 + index as u32,
            content,
            cache,
            false,
        );
        station.program_title = format!("{} · {}", fields[11], fields[12]);
        stations.push(station);
    }
    stations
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
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_band_has_at_least_240_daily_events() {
        let world = World::new();
        for band in BANDS {
            let count = world
                .stations
                .iter()
                .filter(|station| station.band == band.name)
                .count();
            assert!(count >= EVENTS_PER_BAND, "{} has {count} events", band.name);
        }
    }

    #[test]
    fn p3_authored_station_is_present() {
        let world = World::new();
        assert!(
            world
                .stations
                .iter()
                .any(|station| station.name.contains("东华之声"))
        );
    }

    #[test]
    fn p3_authored_events_cover_all_31_days() {
        let world = World::new();
        let days: std::collections::BTreeSet<u8> = world
            .stations
            .iter()
            .filter_map(|station| station.day)
            .collect();
        assert_eq!(days.len(), 31);
        assert_eq!(
            world
                .stations
                .iter()
                .filter(|station| station.day.is_some())
                .count(),
            124
        );
    }

    #[test]
    fn authored_program_is_date_scoped() {
        let world = World::new();
        let station = world
            .stations
            .iter()
            .find(|station| station.day == Some(1))
            .expect("day 1 authored event");
        assert!(station.on_air(1, 720));
        assert!(!station.on_air(2, 720));
        assert!(station.date_label_for(1) == "2026-03-01");
    }

    #[test]
    fn qso_schedule_reshuffles_by_day() {
        let mut world = World::new();
        let index = world
            .stations
            .iter()
            .position(|station| station.qso_seed != 0)
            .expect("qso");
        let before = world.stations[index].schedule.start_min;
        world.set_day(2);
        let after = world.stations[index].schedule.start_min;
        assert_ne!(before, after);
    }

    #[test]
    fn world_is_fictional() {
        let world = World::new();
        assert_eq!(world.status(7_200_000).receiver, "雾湾");
        assert!(
            world
                .stations
                .iter()
                .all(|station| !station.name.contains("北京") && !station.name.contains("中国"))
        );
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
    fn world_renders_a_currently_active_station() {
        let mut world = World::new();
        let minute = utc_minutes_now();
        let freq = world
            .stations
            .iter()
            .find(|station| station.on_air(1, minute))
            .map(|station| station.frequency_hz)
            .expect("at least one active event per day");
        let mut iq = vec![Complex32::ZERO; 480];
        world.render(freq, &mut iq);
        let power = iq.iter().map(|sample| sample.norm_sqr()).sum::<f32>() / iq.len() as f32;
        assert!(power > 0.0, "power={power}");
    }

    #[test]
    fn m7_cluster_shows_eight_distinct_forms_in_one_window() {
        let world = World::new();
        let vfo = 7_040_000u64;
        let half_span = IQ_SAMPLE_RATE as f32 * 0.5;
        let mut kinds = std::collections::BTreeSet::new();
        for station in &world.specials {
            if (station.frequency_hz as f32 - vfo as f32).abs() < half_span {
                kinds.insert(station.signal_type.to_string());
            }
        }
        let stations = crate::station::StationWorld::new();
        for view in stations.views(vfo, 6000.0) {
            if view.offset_hz.abs() < half_span {
                kinds.insert(view.signal_type);
            }
        }
        assert!(kinds.len() >= 8, "kind count={} {kinds:?}", kinds.len());
        for expected in [
            "broadcast",
            "numbers",
            "jammer",
            "weather",
            "volmet",
            "rtty",
            "radar",
            "cw",
            "ssb",
        ] {
            assert!(kinds.contains(expected), "missing {expected} in {kinds:?}");
        }
    }

    #[test]
    fn m7_world_covers_all_signal_types() {
        let world = World::new();
        let mut types: std::collections::BTreeSet<String> = world
            .specials
            .iter()
            .map(|station| station.signal_type.to_string())
            .collect();
        let stations = crate::station::StationWorld::new();
        for view in stations.views(7_000_000, 6000.0) {
            types.insert(view.signal_type);
        }
        for id in crate::identify::SIGNAL_TYPES {
            assert!(types.contains(*id), "missing signal type {id}: {types:?}");
        }
    }

    #[test]
    fn m7_specials_render_audio_and_expose_facts() {
        let mut world = World::new();
        for freq in [7_010_500u64, 10_000_000, 27_065_000, 29_600_000] {
            let mut iq = vec![Complex32::ZERO; 480];
            for _ in 0..8 {
                iq.fill(Complex32::ZERO);
                world.render(freq, &mut iq);
            }
            let power = iq.iter().map(|s| s.norm_sqr()).sum::<f32>() / iq.len() as f32;
            assert!(power > 0.01, "freq {freq} power={power}");
        }
        for station in &world.specials {
            let view = station.view(7_040_000, 6000.0, 1);
            assert!(!view.facts.is_empty(), "{} has no key facts", view.name);
            assert!(!view.program.is_empty(), "{} has no summary", view.name);
            let kind = crate::identify::classify(&view.signal_type, view.jammed);
            assert_ne!(kind, crate::identify::SignalKind::Unknown);
            if let Some(quiz) = crate::identify::quiz_from_facts(kind, &view.facts) {
                assert!(quiz.choices.contains(&quiz.answer));
                assert_eq!(quiz.kind, kind);
            }
        }
    }

    #[test]
    fn m7_strong_tones_collect_nearby_stations() {
        let mut world = World::new();
        let mut iq = vec![Complex32::ZERO; 480];
        world.render(7_040_500, &mut iq);
        let tones = world.strong_tones(7_040_500);
        assert!(tones.len() >= 8, "tones={tones:?}");
        assert!(tones.iter().any(|(f, _)| (*f - 7_040_500.0).abs() < 1.0));
    }
}
