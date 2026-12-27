//! Radio state shared between the UI thread and the DSP thread.
//!
//! M1 only needs a handful of parameters; they are atomics so the UI can change
//! them without locking and the DSP thread sees them at the next block boundary.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

pub const IQ_SAMPLE_RATE: u32 = 96_000;
pub const CHANNEL_SAMPLE_RATE: u32 = 12_000;
pub const FFT_SIZE: usize = 4096;
pub const SPECTRUM_BINS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    Am = 0,
    Usb = 1,
    Lsb = 2,
    Cw = 3,
    Fm = 4,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::Am, Mode::Usb, Mode::Lsb, Mode::Cw, Mode::Fm];

    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Mode::Usb,
            2 => Mode::Lsb,
            3 => Mode::Cw,
            4 => Mode::Fm,
            _ => Mode::Am,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Am => "AM",
            Mode::Usb => "USB",
            Mode::Lsb => "LSB",
            Mode::Cw => "CW",
            Mode::Fm => "FM",
        }
    }

    pub fn default_bandwidth(self) -> f32 {
        match self {
            Mode::Am => 6000.0,
            Mode::Usb | Mode::Lsb => 2400.0,
            Mode::Cw => 500.0,
            Mode::Fm => 8000.0,
        }
    }

    pub fn bandwidths(self) -> &'static [f32] {
        match self {
            Mode::Am => &[3000.0, 6000.0, 9000.0],
            Mode::Usb | Mode::Lsb => &[1800.0, 2400.0, 3000.0],
            Mode::Cw => &[200.0, 500.0, 1000.0],
            Mode::Fm => &[5000.0, 8000.0, 12000.0],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum AgcMode {
    Off = 0,
    Fast = 1,
    Slow = 2,
}

impl AgcMode {
    pub const ALL: [AgcMode; 3] = [AgcMode::Off, AgcMode::Fast, AgcMode::Slow];

    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => AgcMode::Off,
            2 => AgcMode::Slow,
            _ => AgcMode::Fast,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AgcMode::Off => "OFF",
            AgcMode::Fast => "FAST",
            AgcMode::Slow => "SLOW",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Band {
    pub name: &'static str,
    pub start_hz: u64,
    pub end_hz: u64,
    pub default_hz: u64,
}

pub const BANDS: &[Band] = &[
    Band {
        name: "49m",
        start_hz: 5_900_000,
        end_hz: 6_200_000,
        default_hz: 6_030_000,
    },
    Band {
        name: "41m",
        start_hz: 7_100_000,
        end_hz: 7_350_000,
        default_hz: 7_200_000,
    },
    Band {
        name: "40m",
        start_hz: 7_000_000,
        end_hz: 7_200_000,
        default_hz: 7_060_000,
    },
    Band {
        name: "31m",
        start_hz: 9_400_000,
        end_hz: 9_900_000,
        default_hz: 9_650_000,
    },
    Band {
        name: "30m",
        start_hz: 10_100_000,
        end_hz: 10_150_000,
        default_hz: 10_120_000,
    },
    Band {
        name: "25m",
        start_hz: 11_600_000,
        end_hz: 12_100_000,
        default_hz: 11_850_000,
    },
    Band {
        name: "22m",
        start_hz: 13_570_000,
        end_hz: 13_870_000,
        default_hz: 13_700_000,
    },
    Band {
        name: "20m",
        start_hz: 14_000_000,
        end_hz: 14_350_000,
        default_hz: 14_270_000,
    },
    Band {
        name: "19m",
        start_hz: 15_100_000,
        end_hz: 15_800_000,
        default_hz: 15_500_000,
    },
    Band {
        name: "16m",
        start_hz: 17_480_000,
        end_hz: 17_900_000,
        default_hz: 17_700_000,
    },
    Band {
        name: "15m",
        start_hz: 21_000_000,
        end_hz: 21_450_000,
        default_hz: 21_200_000,
    },
    Band {
        name: "12m",
        start_hz: 24_890_000,
        end_hz: 24_990_000,
        default_hz: 24_940_000,
    },
    Band {
        name: "10m",
        start_hz: 28_000_000,
        end_hz: 29_700_000,
        default_hz: 28_500_000,
    },
    Band {
        name: "80m",
        start_hz: 3_500_000,
        end_hz: 3_800_000,
        default_hz: 3_700_000,
    },
    Band {
        name: "160m",
        start_hz: 1_800_000,
        end_hz: 2_000_000,
        default_hz: 1_900_000,
    },
];

pub const STEPS_HZ: &[u64] = &[1, 10, 100, 1_000, 5_000, 10_000];

/// Front-end attenuator steps (DESIGN §4.4: 0 / −10 / −20 dB).
pub const ATT_STEPS_DB: [u8; 3] = [0, 10, 20];
/// Front-end preamp steps (DESIGN §4.4: 0 / +10 / +20 dB).
pub const PRE_STEPS_DB: [u8; 3] = [0, 10, 20];
pub const SQUELCH_MIN_DBM: f32 = -120.0;
pub const SQUELCH_MAX_DBM: f32 = -40.0;
pub const SQUELCH_DEFAULT_DBM: f32 = -90.0;
/// Squelch hysteresis around the threshold (DESIGN §4.8 / SIGNAL_MODEL).
pub const SQUELCH_HYSTERESIS_DB: f32 = 3.0;
pub const NOTCH_MIN_HZ: f32 = 300.0;
pub const NOTCH_MAX_HZ: f32 = 3500.0;
pub const NOTCH_DEFAULT_HZ: f32 = 1000.0;

fn snap_step(steps: &[u8], value: u8) -> u8 {
    steps
        .iter()
        .copied()
        .min_by_key(|&step| step.abs_diff(value))
        .unwrap_or(0)
}

/// Shared receiver parameters.
pub struct RadioState {
    freq_hz: AtomicU64,
    step_hz: AtomicU64,
    mode: AtomicU8,
    bandwidth_hz: AtomicU32,
    agc: AtomicU8,
    rf_gain: AtomicU32,
    volume: AtomicU32,
    debug_tone: AtomicBool,
    time_scale: AtomicU32,
    world_day: AtomicU8,
    paused: AtomicBool,
    att_db: AtomicU8,
    pre_db: AtomicU8,
    squelch_on: AtomicBool,
    squelch_dbm: AtomicU32,
    notch_on: AtomicBool,
    notch_hz: AtomicU32,
}

impl Default for RadioState {
    fn default() -> Self {
        Self {
            freq_hz: AtomicU64::new(BANDS[0].default_hz),
            step_hz: AtomicU64::new(100),
            mode: AtomicU8::new(Mode::Am as u8),
            bandwidth_hz: AtomicU32::new(6000.0f32.to_bits()),
            agc: AtomicU8::new(AgcMode::Fast as u8),
            rf_gain: AtomicU32::new(700), // 0..1000
            volume: AtomicU32::new(600),
            debug_tone: AtomicBool::new(false),
            time_scale: AtomicU32::new(1),
            world_day: AtomicU8::new(1),
            paused: AtomicBool::new(false),
            att_db: AtomicU8::new(0),
            pre_db: AtomicU8::new(0),
            squelch_on: AtomicBool::new(false),
            squelch_dbm: AtomicU32::new(SQUELCH_DEFAULT_DBM.to_bits()),
            notch_on: AtomicBool::new(false),
            notch_hz: AtomicU32::new(NOTCH_DEFAULT_HZ.to_bits()),
        }
    }
}

impl RadioState {
    pub fn new_shared() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn freq_hz(&self) -> u64 {
        self.freq_hz.load(Ordering::Relaxed)
    }

    pub fn set_freq_hz(&self, value: u64) {
        self.freq_hz
            .store(value.clamp(100_000, 60_000_000), Ordering::Relaxed);
    }

    pub fn nudge_freq(&self, steps: i64) {
        let step = self.step_hz.load(Ordering::Relaxed) as i64;
        let next = self.freq_hz() as i64 + steps * step;
        self.set_freq_hz(next.max(100_000) as u64);
    }

    pub fn step_hz(&self) -> u64 {
        self.step_hz.load(Ordering::Relaxed)
    }

    pub fn set_step_hz(&self, value: u64) {
        self.step_hz.store(value, Ordering::Relaxed);
    }

    pub fn mode(&self) -> Mode {
        Mode::from_u8(self.mode.load(Ordering::Relaxed))
    }

    pub fn set_mode(&self, mode: Mode) {
        self.mode.store(mode as u8, Ordering::Relaxed);
        self.bandwidth_hz
            .store(mode.default_bandwidth().to_bits(), Ordering::Relaxed);
    }

    #[allow(dead_code)]
    pub fn cycle_mode(&self) {
        let modes = Mode::ALL;
        let index = modes.iter().position(|&m| m == self.mode()).unwrap_or(0);
        self.set_mode(modes[(index + 1) % modes.len()]);
    }

    pub fn bandwidth_hz(&self) -> f32 {
        f32::from_bits(self.bandwidth_hz.load(Ordering::Relaxed))
    }

    pub fn set_bandwidth_hz(&self, value: f32) {
        self.bandwidth_hz.store(value.to_bits(), Ordering::Relaxed);
    }

    pub fn cycle_bandwidth(&self) {
        let list = self.mode().bandwidths();
        let current = self.bandwidth_hz();
        let index = list
            .iter()
            .position(|&b| (b - current).abs() < 1.0)
            .unwrap_or(0);
        self.set_bandwidth_hz(list[(index + 1) % list.len()]);
    }

    pub fn agc(&self) -> AgcMode {
        AgcMode::from_u8(self.agc.load(Ordering::Relaxed))
    }

    pub fn set_agc(&self, agc: AgcMode) {
        self.agc.store(agc as u8, Ordering::Relaxed);
    }

    pub fn cycle_agc(&self) {
        let all = AgcMode::ALL;
        let index = all.iter().position(|&a| a == self.agc()).unwrap_or(1);
        self.set_agc(all[(index + 1) % all.len()]);
    }

    pub fn rf_gain(&self) -> f32 {
        self.rf_gain.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn set_rf_gain(&self, value: f32) {
        self.rf_gain
            .store((value.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
    }

    pub fn volume(&self) -> f32 {
        self.volume.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn set_volume(&self, value: f32) {
        self.volume
            .store((value.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
    }

    pub fn debug_tone(&self) -> bool {
        self.debug_tone.load(Ordering::Relaxed)
    }

    pub fn set_debug_tone(&self, value: bool) {
        self.debug_tone.store(value, Ordering::Relaxed);
    }

    pub fn time_scale(&self) -> u32 {
        self.time_scale.load(Ordering::Relaxed)
    }

    pub fn world_day(&self) -> u8 {
        self.world_day.load(Ordering::Relaxed).clamp(1, 31)
    }

    pub fn set_world_day(&self, day: u8) {
        self.world_day.store(day.clamp(1, 31), Ordering::Relaxed);
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn set_time_scale(&self, value: u32) {
        self.time_scale
            .store(value.clamp(1, 3600), Ordering::Relaxed);
    }

    pub fn cycle_time_scale(&self) {
        let next = match self.time_scale() {
            1 => 60,
            60 => 600,
            _ => 1,
        };
        self.set_time_scale(next);
    }

    /// Front-end attenuation in dB: 0 / 10 / 20.
    pub fn att_db(&self) -> u8 {
        self.att_db.load(Ordering::Relaxed)
    }

    pub fn set_att_db(&self, db: u8) {
        self.att_db
            .store(snap_step(&ATT_STEPS_DB, db), Ordering::Relaxed);
    }

    pub fn cycle_att(&self) {
        let index = ATT_STEPS_DB
            .iter()
            .position(|&step| step == self.att_db())
            .unwrap_or(0);
        self.set_att_db(ATT_STEPS_DB[(index + 1) % ATT_STEPS_DB.len()]);
    }

    /// Front-end preamp in dB: 0 / 10 / 20.
    pub fn pre_db(&self) -> u8 {
        self.pre_db.load(Ordering::Relaxed)
    }

    pub fn set_pre_db(&self, db: u8) {
        self.pre_db
            .store(snap_step(&PRE_STEPS_DB, db), Ordering::Relaxed);
    }

    pub fn cycle_pre(&self) {
        let index = PRE_STEPS_DB
            .iter()
            .position(|&step| step == self.pre_db())
            .unwrap_or(0);
        self.set_pre_db(PRE_STEPS_DB[(index + 1) % PRE_STEPS_DB.len()]);
    }

    pub fn squelch_on(&self) -> bool {
        self.squelch_on.load(Ordering::Relaxed)
    }

    pub fn set_squelch_on(&self, on: bool) {
        self.squelch_on.store(on, Ordering::Relaxed);
    }

    pub fn toggle_squelch(&self) {
        self.set_squelch_on(!self.squelch_on());
    }

    pub fn squelch_dbm(&self) -> f32 {
        f32::from_bits(self.squelch_dbm.load(Ordering::Relaxed))
    }

    pub fn set_squelch_dbm(&self, dbm: f32) {
        let clamped = dbm.clamp(SQUELCH_MIN_DBM, SQUELCH_MAX_DBM);
        self.squelch_dbm.store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn notch_on(&self) -> bool {
        self.notch_on.load(Ordering::Relaxed)
    }

    pub fn set_notch_on(&self, on: bool) {
        self.notch_on.store(on, Ordering::Relaxed);
    }

    pub fn toggle_notch(&self) {
        self.set_notch_on(!self.notch_on());
    }

    pub fn notch_hz(&self) -> f32 {
        f32::from_bits(self.notch_hz.load(Ordering::Relaxed))
    }

    pub fn set_notch_hz(&self, hz: f32) {
        let clamped = hz.clamp(NOTCH_MIN_HZ, NOTCH_MAX_HZ);
        self.notch_hz.store(clamped.to_bits(), Ordering::Relaxed);
    }

    /// Snapshot read once per DSP block.
    pub fn settings(&self) -> Settings {
        Settings {
            freq_hz: self.freq_hz(),
            mode: self.mode(),
            bandwidth_hz: self.bandwidth_hz(),
            agc: self.agc(),
            rf_gain: self.rf_gain(),
            volume: self.volume(),
            debug_tone: self.debug_tone(),
            att_db: self.att_db(),
            pre_db: self.pre_db(),
            squelch_on: self.squelch_on(),
            squelch_dbm: self.squelch_dbm(),
            notch_on: self.notch_on(),
            notch_hz: self.notch_hz(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub freq_hz: u64,
    pub mode: Mode,
    pub bandwidth_hz: f32,
    pub agc: AgcMode,
    pub rf_gain: f32,
    pub volume: f32,
    pub debug_tone: bool,
    pub att_db: u8,
    pub pre_db: u8,
    pub squelch_on: bool,
    pub squelch_dbm: f32,
    pub notch_on: bool,
    pub notch_hz: f32,
}

impl Settings {
    /// Net front-end gain in dB: PRE adds, ATT subtracts (DESIGN §4.4).
    pub fn front_end_gain_db(&self) -> f32 {
        self.pre_db as f32 - self.att_db as f32
    }

    /// Linear voltage gain applied to the IQ stream before the channel filter.
    pub fn front_end_linear_gain(&self) -> f32 {
        10.0f32.powf(self.front_end_gain_db() / 20.0)
    }
}

pub fn band_for_freq(freq_hz: u64) -> Option<&'static Band> {
    BANDS
        .iter()
        .find(|band| freq_hz >= band.start_hz && freq_hz <= band.end_hz)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_transparent() {
        let state = RadioState::default();
        let settings = state.settings();
        assert_eq!(settings.att_db, 0);
        assert_eq!(settings.pre_db, 0);
        assert!(!settings.squelch_on);
        assert!((settings.squelch_dbm - SQUELCH_DEFAULT_DBM).abs() < 1e-3);
        assert!(!settings.notch_on);
        assert!((settings.notch_hz - NOTCH_DEFAULT_HZ).abs() < 1e-3);
        assert!((settings.front_end_gain_db()).abs() < 1e-6);
        assert!((settings.front_end_linear_gain() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn att_pre_cycle_and_gain() {
        let state = RadioState::default();
        state.cycle_att();
        assert_eq!(state.att_db(), 10);
        state.cycle_att();
        assert_eq!(state.att_db(), 20);
        state.cycle_att();
        assert_eq!(state.att_db(), 0);
        state.set_att_db(19);
        assert_eq!(state.att_db(), 20);
        state.set_att_db(250);
        assert_eq!(state.att_db(), 20);

        state.cycle_pre();
        assert_eq!(state.pre_db(), 10);
        let settings = state.settings();
        assert!((settings.front_end_gain_db() + 10.0).abs() < 1e-6);
        assert!((settings.front_end_linear_gain() - 10f32.powf(-0.5)).abs() < 1e-4);

        state.set_att_db(0);
        state.set_pre_db(20);
        let settings = state.settings();
        assert!((settings.front_end_linear_gain() - 10.0).abs() < 1e-4);
    }

    #[test]
    fn squelch_and_notch_clamp_and_toggle() {
        let state = RadioState::default();
        state.set_squelch_dbm(-500.0);
        assert!((state.squelch_dbm() - SQUELCH_MIN_DBM).abs() < 1e-4);
        state.set_squelch_dbm(20.0);
        assert!((state.squelch_dbm() - SQUELCH_MAX_DBM).abs() < 1e-4);
        state.set_squelch_dbm(-95.0);
        assert!((state.squelch_dbm() + 95.0).abs() < 1e-4);
        state.toggle_squelch();
        assert!(state.squelch_on());
        state.toggle_squelch();
        assert!(!state.squelch_on());

        state.set_notch_hz(10.0);
        assert!((state.notch_hz() - NOTCH_MIN_HZ).abs() < 1e-4);
        state.set_notch_hz(99_000.0);
        assert!((state.notch_hz() - NOTCH_MAX_HZ).abs() < 1e-4);
        state.set_notch_hz(1500.0);
        assert!((state.notch_hz() - 1500.0).abs() < 1e-4);
        state.toggle_notch();
        assert!(state.notch_on());
        assert!(state.settings().notch_on);
    }
}
