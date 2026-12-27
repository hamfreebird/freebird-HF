//! M6.5 game state: logs, QSL applications, mail delay, unlocks, tasks, save.
//!
//! Unlocks are driven only by *arrived* QSL cards. XP/level are score/title
//! only. QSL approval is probabilistic and cards arrive after an in-game mail
//! delay; pending cards are persisted.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use time::OffsetDateTime;

use crate::calendar;
use crate::dsp::Snapshot;
use crate::radio::Mode;
use crate::station::StationView;

pub const BAND_UNLOCKS: &[(&str, u32)] = &[
    ("40m", 0),
    ("41m", 0),
    ("49m", 2),
    ("31m", 4),
    ("30m", 6),
    ("20m", 9),
    ("25m", 12),
    ("22m", 15),
    ("19m", 18),
    ("16m", 22),
    ("15m", 26),
    ("12m", 30),
    ("10m", 35),
    ("80m", 40),
    ("160m", 45),
];
pub const MODE_UNLOCKS: &[(Mode, u32)] = &[
    (Mode::Am, 0),
    (Mode::Usb, 0),
    (Mode::Lsb, 0),
    (Mode::Cw, 1),
    (Mode::Fm, 35),
];

pub use crate::identify::SignalKind;

/// Signal type of a world station, widened by M7 (numbers, time, RTTY,
/// weather/VOLMET, OTH radar, FM/CB and jammers).
pub fn classify(station: &StationView) -> SignalKind {
    crate::identify::classify(&station.signal_type, station.jammed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Casual,
    Standard,
    Real,
}

impl Difficulty {
    pub fn all() -> [Self; 3] {
        [Self::Casual, Self::Standard, Self::Real]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Casual => "休闲",
            Self::Standard => "标准",
            Self::Real => "真实",
        }
    }

    pub fn factor(self) -> f32 {
        match self {
            Self::Casual => 0.5,
            Self::Standard => 0.68,
            Self::Real => 1.0,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Casual => "casual",
            Self::Standard => "standard",
            Self::Real => "real",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "casual" => Self::Casual,
            "real" => Self::Real,
            _ => Self::Standard,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QslType {
    Broadcast,
    Qso,
}

impl QslType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Broadcast => "短波电台 QSL",
            Self::Qso => "通联 QSL",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Broadcast => "broadcast",
            Self::Qso => "qso",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "qso" => Self::Qso,
            _ => Self::Broadcast,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub id: u64,
    pub date: String,
    pub utc: String,
    pub freq_hz: u64,
    pub mode: Mode,
    pub kind: SignalKind,
    pub name: String,
    pub program: String,
    pub snr_db: f32,
    pub country: String,
    pub language: String,
    pub qsl_card: bool,
}

#[derive(Clone, Debug)]
pub struct QslCard {
    pub id: u64,
    pub log_id: u64,
    pub kind: QslType,
    pub date: String,
    pub utc: String,
    pub arrived_at_secs: f64,
    pub freq_hz: u64,
    pub mode: Mode,
    pub station: String,
    pub program: String,
    pub country: String,
    pub language: String,
    pub snr_db: f32,
}

#[derive(Clone, Debug)]
pub struct PendingQsl {
    pub id: u64,
    pub log_id: u64,
    pub kind: QslType,
    pub submitted_at_secs: f64,
    pub deliver_at_secs: f64,
    pub probability: f32,
    pub log: LogEntry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplicationStatus {
    Approved,
    Rejected,
    Invalid,
}

#[derive(Clone, Debug)]
pub struct ApplicationOutcome {
    pub status: ApplicationStatus,
    pub message: String,
    pub probability: f32,
    pub delay_secs: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Task {
    pub title: &'static str,
    pub detail: &'static str,
    pub target: u32,
    pub progress: u32,
    pub done: bool,
    pub reward: u32,
}

#[derive(Clone, Debug)]
pub struct UnlockGoal {
    pub label: String,
    pub detail: String,
    pub progress: u32,
    pub target: u32,
    pub done: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct IdentifyOutcome {
    pub correct: bool,
    pub already: bool,
    pub kind: SignalKind,
    pub xp_delta: i32,
    pub message: String,
}

pub struct Game {
    pub xp: u32,
    pub level: u32,
    pub streak: u32,
    pub log: Vec<LogEntry>,
    pub identified: HashSet<u64>,
    pub tasks: Vec<Task>,
    pub qsl_cards: Vec<QslCard>,
    pub pending_qsl: Vec<PendingQsl>,
    pub difficulty: Difficulty,
    pub hint: bool,
    pub tutorial_step: u8,
    pub tutorial_done: bool,
    pub audio_enabled: bool,
    pub last_message: String,
    pub game_time_secs: f64,
    pub start_minute: u16,
    pub seed: u64,
    next_log_id: u64,
    next_qsl_id: u64,
    save_path: PathBuf,
}

impl Game {
    pub fn new() -> Self {
        let now = OffsetDateTime::now_utc();
        let seed = now.unix_timestamp_nanos() as u64;
        let start_minute = now.hour() as u16 * 60 + now.minute() as u16;
        Self {
            xp: 0,
            level: 1,
            streak: 0,
            log: Vec::new(),
            identified: HashSet::new(),
            tasks: default_tasks(),
            qsl_cards: Vec::new(),
            pending_qsl: Vec::new(),
            difficulty: Difficulty::Standard,
            hint: true,
            tutorial_step: 0,
            tutorial_done: false,
            audio_enabled: true,
            last_message: "调到 40m 或 41m，按 I 识别第一个信号。".into(),
            game_time_secs: 0.0,
            start_minute,
            seed: seed.max(1),
            next_log_id: 1,
            next_qsl_id: 1,
            save_path: PathBuf::new(),
        }
    }

    pub fn world_day(&self) -> u8 {
        let total_minutes = self.start_minute as f64 + self.game_time_secs / 60.0;
        ((total_minutes / 1_440.0).floor() as u8)
            .saturating_add(1)
            .clamp(1, calendar::DAYS)
    }

    pub fn date_label(&self) -> String {
        calendar::date_label(self.world_day())
    }

    pub fn month_finished(&self) -> bool {
        self.start_minute as f64 + self.game_time_secs / 60.0 >= calendar::DAYS as f64 * 1_440.0
    }

    pub fn advance_day(&mut self) {
        let next = (self.world_day() + 1).min(calendar::DAYS);
        let target_minutes = (next as f64 - 1.0) * 1_440.0;
        self.game_time_secs = ((target_minutes - self.start_minute as f64).max(0.0)) * 60.0;
        self.last_message = format!("调试：世界日期跳到 {}", self.date_label());
        self.save();
    }

    pub fn attach_save_path(&mut self, path: PathBuf) {
        self.save_path = path;
    }

    pub fn save(&self) {
        if self.save_path.as_os_str().is_empty() {
            return;
        }
        if let Err(error) = self.save_to(&self.save_path) {
            bevy::log::warn!("save failed: {error}");
        }
    }

    pub fn is_known(&self, freq_hz: u64) -> bool {
        self.identified.contains(&freq_hz)
    }

    pub fn xp_to_next(&self) -> u32 {
        let next = level_start_xp(self.level + 1);
        next.saturating_sub(self.xp)
    }

    pub fn qsl_count(&self) -> usize {
        self.qsl_cards.len()
    }

    pub fn pending_count(&self) -> usize {
        self.pending_qsl.len()
    }

    pub fn band_required_qsl(name: &str) -> u32 {
        BAND_UNLOCKS
            .iter()
            .find(|(band, _)| *band == name)
            .map(|(_, count)| *count)
            .unwrap_or(0)
    }

    pub fn mode_required_qsl(mode: Mode) -> u32 {
        MODE_UNLOCKS
            .iter()
            .find(|(candidate, _)| *candidate == mode)
            .map(|(_, count)| *count)
            .unwrap_or(0)
    }

    /// Backwards-compatible name used by the old UI lock text.
    #[allow(dead_code)]
    pub fn band_required_level(name: &str) -> u32 {
        Self::band_required_qsl(name)
    }

    pub fn band_unlocked(&self, name: &str) -> bool {
        self.qsl_count() >= Self::band_required_qsl(name) as usize
    }

    pub fn mode_unlocked(&self, mode: Mode) -> bool {
        self.qsl_count() >= Self::mode_required_qsl(mode) as usize
    }

    pub fn audio_enabled(&self) -> bool {
        self.audio_enabled
    }

    pub fn set_audio_enabled(&mut self, enabled: bool) {
        self.audio_enabled = enabled;
        self.save();
    }

    pub fn unlock_goals(&self) -> Vec<UnlockGoal> {
        let count = self.qsl_count() as u32;
        let mut goals = Vec::new();
        for (band, target) in BAND_UNLOCKS.iter().skip(2) {
            goals.push(UnlockGoal {
                label: format!("解锁 {band}"),
                detail: format!("收集 {target} 张已到货 QSL"),
                progress: count.min(*target),
                target: *target,
                done: count >= *target,
            });
        }
        for (mode, target) in MODE_UNLOCKS.iter().filter(|(_, count)| *count > 0) {
            goals.push(UnlockGoal {
                label: format!("解锁 {}", mode.label()),
                detail: format!("收集 {target} 张已到货 QSL"),
                progress: count.min(*target),
                target: *target,
                done: count >= *target,
            });
        }
        goals.sort_by_key(|goal| goal.target);
        goals
    }

    pub fn active_station(snapshot: &Snapshot) -> Option<&StationView> {
        snapshot
            .stations
            .iter()
            .filter(|station| station.active && station.on_air)
            .max_by(|a, b| {
                a.snr_db
                    .partial_cmp(&b.snr_db)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    }

    pub fn update_from_snapshot(&mut self, snapshot: &Snapshot) {
        let Some(station) = Self::active_station(snapshot) else {
            return;
        };
        if classify(station) == SignalKind::Broadcast && station.snr_db > 5.0 {
            self.complete(0);
        }
    }

    pub fn identify(&mut self, station: &StationView, choice: SignalKind) -> IdentifyOutcome {
        let truth = classify(station);
        if self.is_known(station.freq_hz) {
            return IdentifyOutcome {
                correct: true,
                already: true,
                kind: truth,
                xp_delta: 0,
                message: format!("{} 已在日志中。", station.name),
            };
        }
        if choice != truth {
            self.xp = self.xp.saturating_sub(20);
            self.streak = 0;
            self.last_message = format!("识别错误，正确答案是 {}。−20 XP", truth.label());
            self.save();
            return IdentifyOutcome {
                correct: false,
                already: false,
                kind: truth,
                xp_delta: -20,
                message: self.last_message.clone(),
            };
        }

        let snr_factor = (1.6 - station.snr_db / 30.0).clamp(0.6, 2.0);
        let mode_factor = truth.mode_factor();
        let streak_factor = 1.0 + 0.1 * self.streak.min(10) as f32;
        let assist = self.difficulty.factor() * if self.hint { 0.8 } else { 1.0 };
        let xp_gain = (100.0 * snr_factor * mode_factor * streak_factor * assist).round() as u32;
        self.xp = self.xp.saturating_add(xp_gain);
        self.streak = (self.streak + 1).min(10);
        self.level = self.level.max(level_for_xp(self.xp));
        self.identified.insert(station.freq_hz);
        let id = self.next_log_id;
        self.next_log_id += 1;
        self.log.push(LogEntry {
            id,
            date: if station.date.is_empty() {
                self.date_label()
            } else {
                station.date.clone()
            },
            utc: utc_stamp(),
            freq_hz: station.freq_hz,
            mode: station.mode,
            kind: truth,
            name: station.name.clone(),
            program: station.program.clone(),
            snr_db: station.snr_db,
            country: station.country.clone(),
            language: station.language.clone(),
            qsl_card: false,
        });
        self.complete(1);
        self.last_message = format!(
            "识别正确：{} · {} +{} XP{}。日志 #{id} 可申请 QSL。",
            truth.label(),
            station.name,
            xp_gain,
            if self.level > 1 {
                format!(" · Lv{}", self.level)
            } else {
                String::new()
            }
        );
        self.save();
        IdentifyOutcome {
            correct: true,
            already: false,
            kind: truth,
            xp_delta: xp_gain as i32,
            message: self.last_message.clone(),
        }
    }

    pub fn eligible_logs(&self, kind: QslType) -> Vec<&LogEntry> {
        self.log
            .iter()
            .filter(|entry| !entry.qsl_card)
            .filter(|entry| match kind {
                QslType::Broadcast => entry.kind.is_broadcast(),
                QslType::Qso => entry.kind.is_qso(),
            })
            .filter(|entry| {
                !self
                    .pending_qsl
                    .iter()
                    .any(|pending| pending.log_id == entry.id)
            })
            .collect()
    }

    pub fn has_pending_for_log(&self, log_id: u64) -> bool {
        self.pending_qsl
            .iter()
            .any(|pending| pending.log_id == log_id)
    }

    pub fn preview_probability(&self, log_id: u64, kind: QslType) -> Option<f32> {
        let entry = self.log.iter().find(|entry| entry.id == log_id)?;
        let type_ok = match kind {
            QslType::Broadcast => entry.kind.is_broadcast(),
            QslType::Qso => entry.kind.is_qso(),
        };
        type_ok.then(|| self.review_probability(entry, kind))
    }

    /// Submit a QSL application. Tests use `submit_qsl_with_roll` to control
    /// the probability roll; production uses a seeded RNG.
    pub fn submit_qsl(&mut self, log_id: u64, kind: QslType) -> ApplicationOutcome {
        let mut rng = StdRng::seed_from_u64(
            self.seed
                ^ log_id.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ self.next_qsl_id.wrapping_mul(0xBF58_476D_1CE4_E5B9),
        );
        let roll = rng.random::<f32>() * 100.0;
        self.submit_qsl_with_roll(log_id, kind, roll, &mut rng)
    }

    fn submit_qsl_with_roll(
        &mut self,
        log_id: u64,
        kind: QslType,
        roll: f32,
        rng: &mut StdRng,
    ) -> ApplicationOutcome {
        let Some(entry) = self.log.iter().find(|entry| entry.id == log_id).cloned() else {
            return invalid("没有找到这条日志");
        };
        if entry.qsl_card {
            return invalid("这条日志已经发过 QSL 卡");
        }
        if self.has_pending_for_log(log_id) {
            return invalid("这张 QSL 已在邮路中");
        }
        let type_ok = match kind {
            QslType::Broadcast => entry.kind.is_broadcast(),
            QslType::Qso => entry.kind.is_qso(),
        };
        if !type_ok {
            return invalid("申请类型与日志信号类型不符");
        }

        let probability = self.review_probability(&entry, kind);
        if roll > probability {
            self.last_message = format!(
                "QSL 审核未通过（{:.0}%），不扣任何进度。可修改报告后重试。",
                probability
            );
            self.save();
            return ApplicationOutcome {
                status: ApplicationStatus::Rejected,
                message: self.last_message.clone(),
                probability,
                delay_secs: None,
            };
        }

        let minutes = match kind {
            QslType::Broadcast => 20 + rng.random::<u32>() % 71,
            QslType::Qso => 40 + rng.random::<u32>() % 141,
        };
        let delay_secs = minutes as f64 * 60.0;
        let id = self.next_qsl_id;
        self.next_qsl_id += 1;
        self.pending_qsl.push(PendingQsl {
            id,
            log_id,
            kind,
            submitted_at_secs: self.game_time_secs,
            deliver_at_secs: self.game_time_secs + delay_secs,
            probability,
            log: entry,
        });
        self.complete(2);
        self.last_message = format!(
            "QSL 审核通过（{:.0}%）。已进入邮路，约 {} 分钟后到货。",
            probability, minutes
        );
        self.save();
        ApplicationOutcome {
            status: ApplicationStatus::Approved,
            message: self.last_message.clone(),
            probability,
            delay_secs: Some(delay_secs),
        }
    }

    fn review_probability(&self, entry: &LogEntry, kind: QslType) -> f32 {
        let mut probability: f32 = match kind {
            QslType::Broadcast => 65.0,
            QslType::Qso => 60.0,
        };
        if entry.snr_db >= 20.0 {
            probability += 10.0;
        }
        let first_to_station = !self
            .log
            .iter()
            .filter(|other| other.id != entry.id)
            .any(|other| other.name == entry.name);
        if first_to_station && self.qsl_cards.is_empty() && self.pending_qsl.is_empty() {
            probability += 5.0;
        }
        probability.clamp(35.0, 90.0)
    }

    /// Advance game clock and deliver due QSL cards. Returns newly arrived cards.
    pub fn tick(&mut self, dt_secs: f32) -> Vec<QslCard> {
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return Vec::new();
        }
        let previous_day = self.world_day();
        self.game_time_secs += dt_secs as f64;
        let mut arrived = Vec::new();
        let mut index = 0;
        while index < self.pending_qsl.len() {
            if self.pending_qsl[index].deliver_at_secs <= self.game_time_secs {
                let pending = self.pending_qsl.remove(index);
                let card = QslCard {
                    id: pending.id,
                    log_id: pending.log_id,
                    kind: pending.kind,
                    date: pending.log.date.clone(),
                    utc: pending.log.utc.clone(),
                    arrived_at_secs: self.game_time_secs,
                    freq_hz: pending.log.freq_hz,
                    mode: pending.log.mode,
                    station: pending.log.name.clone(),
                    program: pending.log.program.clone(),
                    country: pending.log.country.clone(),
                    language: pending.log.language.clone(),
                    snr_db: pending.log.snr_db,
                };
                if let Some(entry) = self.log.iter_mut().find(|entry| entry.id == pending.log_id) {
                    entry.qsl_card = true;
                }
                self.last_message = format!(
                    "QSL 到货：{} · {:.1} kHz",
                    card.station,
                    card.freq_hz as f32 / 1000.0
                );
                self.qsl_cards.insert(0, card.clone());
                arrived.push(card);
            } else {
                index += 1;
            }
        }
        if !arrived.is_empty() {
            if !self.tasks[3].done {
                self.tasks[3].progress = 1;
                self.complete(3);
            }
            self.tasks[4].progress = self.qsl_count().min(self.tasks[4].target as usize) as u32;
            if self.tasks[4].progress >= self.tasks[4].target {
                self.complete(4);
            }
            self.save();
        }
        if self.world_day() != previous_day && arrived.is_empty() {
            self.last_message = format!("世界日期：{}", self.date_label());
            self.save();
        }
        arrived
    }

    pub fn advance_tutorial(&mut self) {
        if self.tutorial_step < 5 {
            self.tutorial_step += 1;
        }
        if self.tutorial_step >= 5 {
            self.tutorial_done = true;
        }
        self.save();
    }

    pub fn finish_tutorial(&mut self) {
        self.tutorial_step = 5;
        self.tutorial_done = true;
        self.save();
    }

    pub fn set_difficulty(&mut self, difficulty: Difficulty) {
        self.difficulty = difficulty;
        self.save();
    }

    pub fn set_hint(&mut self, hint: bool) {
        self.hint = hint;
        self.save();
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = String::from("FREEBIRD_GAME\t3\n");
        out.push_str(&format!("seed\t{}\n", self.seed));
        out.push_str(&format!("game_time\t{:.1}\n", self.game_time_secs));
        out.push_str(&format!("start_minute\t{}\n", self.start_minute));
        out.push_str(&format!("xp\t{}\n", self.xp));
        out.push_str(&format!("level\t{}\n", self.level));
        out.push_str(&format!("streak\t{}\n", self.streak));
        out.push_str(&format!("next_log\t{}\n", self.next_log_id));
        out.push_str(&format!("next_qsl\t{}\n", self.next_qsl_id));
        out.push_str(&format!("audio\t{}\n", u8::from(self.audio_enabled)));
        out.push_str(&format!("tutorial_step\t{}\n", self.tutorial_step));
        out.push_str(&format!(
            "tutorial_done\t{}\n",
            u8::from(self.tutorial_done)
        ));
        out.push_str(&format!("difficulty\t{}\n", self.difficulty.key()));
        out.push_str(&format!("hint\t{}\n", u8::from(self.hint)));
        let mut frequencies: Vec<String> = self
            .identified
            .iter()
            .map(|freq| freq.to_string())
            .collect();
        frequencies.sort();
        out.push_str(&format!("identified\t{}\n", frequencies.join(",")));
        for (index, task) in self.tasks.iter().enumerate() {
            out.push_str(&format!(
                "task\t{}\t{}\t{}\n",
                index,
                task.progress,
                u8::from(task.done)
            ));
        }
        for entry in &self.log {
            out.push_str(&format!(
                "log\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{}\t{}\t{}\t{}\n",
                entry.id,
                entry.freq_hz,
                escape(&entry.utc),
                mode_key(entry.mode),
                entry.kind.key(),
                escape(&entry.name),
                escape(&entry.program),
                entry.snr_db,
                escape(&entry.country),
                escape(&entry.language),
                u8::from(entry.qsl_card),
                escape(&entry.date),
            ));
        }
        for card in &self.qsl_cards {
            out.push_str(&card_line("qsl", card));
        }
        for pending in &self.pending_qsl {
            out.push_str(&format!(
                "pending\t{}\t{}\t{}\t{:.1}\t{:.1}\t{:.1}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{}\t{}\t{}\n",
                pending.id,
                pending.kind.key(),
                pending.log_id,
                pending.submitted_at_secs,
                pending.deliver_at_secs,
                pending.probability,
                pending.log.id,
                pending.log.freq_hz,
                escape(&pending.log.utc),
                mode_key(pending.log.mode),
                pending.log.kind.key(),
                escape(&pending.log.name),
                escape(&pending.log.program),
                pending.log.snr_db,
                escape(&pending.log.country),
                escape(&pending.log.language),
                escape(&pending.log.date),
            ));
        }
        fs::write(path, out)
    }

    pub fn load_from(&mut self, path: &Path) -> io::Result<()> {
        let text = fs::read_to_string(path)?;
        let mut lines = text.lines();
        let header = lines
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "empty save"))?;
        if header != "FREEBIRD_GAME\t3"
            && header != "FREEBIRD_GAME\t2"
            && header != "FREEBIRD_GAME\t1"
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown save version",
            ));
        }
        let version = if header.ends_with("\t3") {
            3
        } else if header.ends_with("\t2") {
            2
        } else {
            1
        };
        let mut log = Vec::new();
        let mut identified = HashSet::new();
        let mut cards = Vec::new();
        let mut pending = Vec::new();
        for line in lines {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                ["seed", value] => self.seed = value.parse().unwrap_or(self.seed),
                ["game_time", value] => {
                    self.game_time_secs = value.parse().unwrap_or(self.game_time_secs)
                }
                ["start_minute", value] => {
                    self.start_minute = value.parse().unwrap_or(self.start_minute)
                }
                ["xp", value] => self.xp = value.parse().unwrap_or(self.xp),
                ["level", value] => self.level = value.parse().unwrap_or(self.level),
                ["streak", value] => self.streak = value.parse().unwrap_or(self.streak),
                ["next_log", value] => self.next_log_id = value.parse().unwrap_or(self.next_log_id),
                ["next_qsl", value] => self.next_qsl_id = value.parse().unwrap_or(self.next_qsl_id),
                ["audio", value] => self.audio_enabled = *value == "1",
                ["tutorial_step", value] => {
                    self.tutorial_step = value.parse().unwrap_or(self.tutorial_step)
                }
                ["tutorial_done", value] => self.tutorial_done = *value == "1",
                ["difficulty", value] => self.difficulty = Difficulty::parse(value),
                ["hint", value] => self.hint = *value == "1",
                ["identified", value] => {
                    identified = value
                        .split(',')
                        .filter_map(|item| item.parse().ok())
                        .collect();
                }
                ["task", index, progress, done] => {
                    if let Ok(index) = index.parse::<usize>()
                        && let Some(task) = self.tasks.get_mut(index)
                    {
                        task.progress = progress.parse().unwrap_or(task.progress);
                        task.done = *done == "1";
                    }
                }
                [
                    "log",
                    id,
                    freq,
                    utc,
                    mode,
                    kind,
                    name,
                    program,
                    snr,
                    country,
                    language,
                    qsl,
                    date,
                ] => {
                    if let Ok(freq_hz) = freq.parse::<u64>() {
                        log.push(LogEntry {
                            id: id.parse().unwrap_or(0),
                            date: unescape(date),
                            utc: unescape(utc),
                            freq_hz,
                            mode: parse_mode(mode),
                            kind: SignalKind::parse(kind),
                            name: unescape(name),
                            program: unescape(program),
                            snr_db: snr.parse().unwrap_or(0.0),
                            country: unescape(country),
                            language: unescape(language),
                            qsl_card: *qsl == "1",
                        });
                    }
                }
                [
                    "log",
                    id,
                    freq,
                    utc,
                    mode,
                    kind,
                    name,
                    program,
                    snr,
                    country,
                    language,
                    qsl,
                ] => {
                    if let Ok(freq_hz) = freq.parse::<u64>() {
                        log.push(LogEntry {
                            id: id.parse().unwrap_or(0),
                            date: calendar::date_label(1),
                            utc: unescape(utc),
                            freq_hz,
                            mode: parse_mode(mode),
                            kind: SignalKind::parse(kind),
                            name: unescape(name),
                            program: unescape(program),
                            snr_db: snr.parse().unwrap_or(0.0),
                            country: unescape(country),
                            language: unescape(language),
                            qsl_card: *qsl == "1",
                        });
                    }
                }
                [
                    "log",
                    freq,
                    utc,
                    mode,
                    kind,
                    name,
                    program,
                    snr,
                    country,
                    language,
                ] => {
                    let _ = version;
                    if let Ok(freq_hz) = freq.parse::<u64>() {
                        let id = self.next_log_id;
                        self.next_log_id += 1;
                        log.push(LogEntry {
                            id,
                            date: calendar::date_label(1),
                            utc: unescape(utc),
                            freq_hz,
                            mode: parse_mode(mode),
                            kind: SignalKind::parse(kind),
                            name: unescape(name),
                            program: unescape(program),
                            snr_db: snr.parse().unwrap_or(0.0),
                            country: unescape(country),
                            language: unescape(language),
                            qsl_card: false,
                        });
                    }
                }
                [
                    "qsl",
                    id,
                    log_id,
                    kind,
                    utc,
                    freq,
                    mode,
                    station,
                    program,
                    country,
                    language,
                    snr,
                    date,
                    arrived,
                ] => {
                    if let (Ok(id), Ok(log_id), Ok(freq_hz)) = (
                        id.parse::<u64>(),
                        log_id.parse::<u64>(),
                        freq.parse::<u64>(),
                    ) {
                        cards.push(QslCard {
                            id,
                            log_id,
                            kind: QslType::parse(kind),
                            date: unescape(date),
                            utc: unescape(utc),
                            arrived_at_secs: arrived.parse().unwrap_or(0.0),
                            freq_hz,
                            mode: parse_mode(mode),
                            station: unescape(station),
                            program: unescape(program),
                            country: unescape(country),
                            language: unescape(language),
                            snr_db: snr.parse().unwrap_or(0.0),
                        });
                    }
                }
                [
                    "qsl",
                    id,
                    log_id,
                    kind,
                    utc,
                    freq,
                    mode,
                    station,
                    program,
                    country,
                    language,
                    snr,
                ] => {
                    if let (Ok(id), Ok(log_id), Ok(freq_hz)) = (
                        id.parse::<u64>(),
                        log_id.parse::<u64>(),
                        freq.parse::<u64>(),
                    ) {
                        cards.push(QslCard {
                            id,
                            log_id,
                            kind: QslType::parse(kind),
                            date: calendar::date_label(1),
                            utc: unescape(utc),
                            arrived_at_secs: 0.0,
                            freq_hz,
                            mode: parse_mode(mode),
                            station: unescape(station),
                            program: unescape(program),
                            country: unescape(country),
                            language: unescape(language),
                            snr_db: snr.parse().unwrap_or(0.0),
                        });
                    }
                }
                [
                    "pending",
                    id,
                    kind,
                    log_id,
                    submitted,
                    deliver,
                    probability,
                    log_pk,
                    freq,
                    utc,
                    mode,
                    signal,
                    name,
                    program,
                    snr,
                    country,
                    language,
                    date,
                ] => {
                    if let (Ok(id), Ok(log_id), Ok(freq_hz)) = (
                        id.parse::<u64>(),
                        log_id.parse::<u64>(),
                        freq.parse::<u64>(),
                    ) {
                        pending.push(PendingQsl {
                            id,
                            log_id,
                            kind: QslType::parse(kind),
                            submitted_at_secs: submitted.parse().unwrap_or(0.0),
                            deliver_at_secs: deliver.parse().unwrap_or(0.0),
                            probability: probability.parse().unwrap_or(0.0),
                            log: LogEntry {
                                id: log_pk.parse().unwrap_or(log_id),
                                date: unescape(date),
                                utc: unescape(utc),
                                freq_hz,
                                mode: parse_mode(mode),
                                kind: SignalKind::parse(signal),
                                name: unescape(name),
                                program: unescape(program),
                                snr_db: snr.parse().unwrap_or(0.0),
                                country: unescape(country),
                                language: unescape(language),
                                qsl_card: false,
                            },
                        });
                    }
                }
                [
                    "pending",
                    id,
                    kind,
                    log_id,
                    submitted,
                    deliver,
                    probability,
                    log_pk,
                    freq,
                    utc,
                    mode,
                    signal,
                    name,
                    program,
                    snr,
                    country,
                    language,
                ] => {
                    if let (Ok(id), Ok(log_id), Ok(freq_hz)) = (
                        id.parse::<u64>(),
                        log_id.parse::<u64>(),
                        freq.parse::<u64>(),
                    ) {
                        pending.push(PendingQsl {
                            id,
                            log_id,
                            kind: QslType::parse(kind),
                            submitted_at_secs: submitted.parse().unwrap_or(0.0),
                            deliver_at_secs: deliver.parse().unwrap_or(0.0),
                            probability: probability.parse().unwrap_or(0.0),
                            log: LogEntry {
                                id: log_pk.parse().unwrap_or(log_id),
                                date: calendar::date_label(1),
                                utc: unescape(utc),
                                freq_hz,
                                mode: parse_mode(mode),
                                kind: SignalKind::parse(signal),
                                name: unescape(name),
                                program: unescape(program),
                                snr_db: snr.parse().unwrap_or(0.0),
                                country: unescape(country),
                                language: unescape(language),
                                qsl_card: false,
                            },
                        });
                    }
                }
                _ => {}
            }
        }
        self.log = log;
        self.identified = identified;
        self.qsl_cards = cards;
        self.pending_qsl = pending;
        self.level = self.level.max(level_for_xp(self.xp));
        Ok(())
    }

    fn complete(&mut self, index: usize) -> bool {
        let Some(task) = self.tasks.get_mut(index) else {
            return false;
        };
        if task.done {
            return false;
        }
        task.progress = task.target;
        task.done = true;
        let reward = task.reward;
        let title = task.title;
        self.xp = self.xp.saturating_add(reward);
        self.level = self.level.max(level_for_xp(self.xp));
        self.last_message = format!("任务完成：{title} +{reward} XP（不解锁波段）");
        true
    }
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

fn invalid(message: &str) -> ApplicationOutcome {
    ApplicationOutcome {
        status: ApplicationStatus::Invalid,
        message: message.into(),
        probability: 0.0,
        delay_secs: None,
    }
}

fn card_line(prefix: &str, card: &QslCard) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\n",
        prefix,
        card.id,
        card.log_id,
        card.kind.key(),
        escape(&card.utc),
        card.freq_hz,
        mode_key(card.mode),
        escape(&card.station),
        escape(&card.program),
        escape(&card.country),
        escape(&card.language),
        card.snr_db,
        escape(&card.date),
        card.arrived_at_secs
    )
}

pub fn default_save_path() -> PathBuf {
    save_dir().join("save.tsv")
}

pub fn save_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("freebird-hf")
    } else {
        PathBuf::from("freebird-hf-save")
    }
}

pub fn slot_path(slot: u8) -> PathBuf {
    save_dir().join(format!("slot{slot}.tsv"))
}

pub fn level_start_xp(level: u32) -> u32 {
    if level <= 1 {
        return 0;
    }
    let mut total = 0;
    let mut step = 200;
    for current in 2..=level {
        total += step;
        step += 50;
        if current >= 50 {
            break;
        }
    }
    total
}

pub fn level_for_xp(xp: u32) -> u32 {
    let mut level = 1;
    while level < 50 && xp >= level_start_xp(level + 1) {
        level += 1;
    }
    level
}

pub const TUTORIAL: [(&str, &str); 5] = [
    ("听见", "调到 40m 或 41m，找到一个信号。"),
    ("识别", "按 I 识别广播/SSB/CW，写入日志。"),
    ("申请", "点击桌上的书，提交第一张 QSL 申请。"),
    ("邮路", "QSL 审核通过后等待邮路，到货才进墙。"),
    ("成长", "收集 2 张到货 QSL，解锁 49m；CW 需要 1 张。"),
];

fn default_tasks() -> Vec<Task> {
    vec![
        Task {
            title: "听见",
            detail: "在 40m/41m 调准任意一个广播信号",
            target: 1,
            progress: 0,
            done: false,
            reward: 50,
        },
        Task {
            title: "识别",
            detail: "正确识别任意一个信号",
            target: 1,
            progress: 0,
            done: false,
            reward: 100,
        },
        Task {
            title: "第一张申请",
            detail: "通过书提交第一张 QSL 申请",
            target: 1,
            progress: 0,
            done: false,
            reward: 150,
        },
        Task {
            title: "等待邮路",
            detail: "收到第一张到货 QSL 卡",
            target: 1,
            progress: 0,
            done: false,
            reward: 150,
        },
        Task {
            title: "解锁 49m",
            detail: "收集 2 张到货 QSL",
            target: 2,
            progress: 0,
            done: false,
            reward: 100,
        },
    ]
}

fn utc_stamp() -> String {
    let now = OffsetDateTime::now_utc();
    format!("{:02}:{:02} UTC", now.hour(), now.minute())
}

fn mode_key(mode: Mode) -> &'static str {
    match mode {
        Mode::Am => "am",
        Mode::Usb => "usb",
        Mode::Lsb => "lsb",
        Mode::Cw => "cw",
        Mode::Fm => "fm",
    }
}

fn parse_mode(value: &str) -> Mode {
    match value {
        "usb" => Mode::Usb,
        "lsb" => Mode::Lsb,
        "cw" => Mode::Cw,
        "fm" => Mode::Fm,
        _ => Mode::Am,
    }
}

fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

fn unescape(value: &str) -> String {
    value
        .replace("\\t", "\t")
        .replace("\\n", "\n")
        .replace("\\\\", "\\")
}
#[cfg(test)]
mod tests {
    use super::*;

    fn station(freq_hz: u64, name: &str) -> StationView {
        StationView {
            name: name.into(),
            date: String::new(),
            freq_hz,
            mode: Mode::Am,
            program: "测试节目".into(),
            offset_hz: 0.0,
            active: true,
            local_audio: false,
            on_air: true,
            snr_db: 24.0,
            power_kw: 100.0,
            distance_km: 100.0,
            language: "共通语".into(),
            country: "北岸".into(),
            city: "雾湾".into(),
            schedule: "全天".into(),
            program_kind: "news".into(),
            signal_type: "broadcast".into(),
            facts: Vec::new(),
            jammed: false,
        }
    }

    fn rng() -> StdRng {
        StdRng::seed_from_u64(7)
    }

    #[test]
    fn initial_unlocks_are_only_40_and_41m() {
        let game = Game::new();
        assert!(game.band_unlocked("40m"));
        assert!(game.band_unlocked("41m"));
        assert!(!game.band_unlocked("49m"));
        assert!(!game.band_unlocked("31m"));
        assert!(game.mode_unlocked(Mode::Am));
        assert!(game.mode_unlocked(Mode::Usb));
        assert!(game.mode_unlocked(Mode::Lsb));
        assert!(!game.mode_unlocked(Mode::Cw));
        assert!(!game.mode_unlocked(Mode::Fm));
    }

    #[test]
    fn approved_qsl_arrives_after_delay_and_unlocks_cw() {
        let mut game = Game::new();
        game.identify(&station(6_000_000, "雾湾之声"), SignalKind::Broadcast);
        let log_id = game.log[0].id;
        let outcome = game.submit_qsl_with_roll(log_id, QslType::Broadcast, 0.0, &mut rng());
        assert_eq!(outcome.status, ApplicationStatus::Approved);
        assert_eq!(game.qsl_count(), 0);
        assert_eq!(game.pending_count(), 1);
        let delay = outcome.delay_secs.expect("delay") as f32;
        game.tick(delay + 1.0);
        assert_eq!(game.qsl_count(), 1);
        assert!(game.mode_unlocked(Mode::Cw));
        assert!(!game.band_unlocked("49m"));
    }

    #[test]
    fn two_arrived_qsl_unlock_49m() {
        let mut game = Game::new();
        game.identify(&station(6_000_000, "雾湾之声"), SignalKind::Broadcast);
        game.identify(&station(5_925_000, "北岸信标"), SignalKind::Broadcast);
        for index in 0..2 {
            let id = game.log[index].id;
            let outcome = game.submit_qsl_with_roll(id, QslType::Broadcast, 0.0, &mut rng());
            game.tick(outcome.delay_secs.unwrap() as f32 + 1.0);
        }
        assert_eq!(game.qsl_count(), 2);
        assert!(game.band_unlocked("49m"));
        assert!(game.band_unlocked("41m"));
        assert!(!game.band_unlocked("31m"));
    }

    #[test]
    fn rejection_has_no_penalty_and_can_retry() {
        let mut game = Game::new();
        game.identify(&station(6_000_000, "雾湾之声"), SignalKind::Broadcast);
        let xp = game.xp;
        let id = game.log[0].id;
        let rejected = game.submit_qsl_with_roll(id, QslType::Broadcast, 100.0, &mut rng());
        assert_eq!(rejected.status, ApplicationStatus::Rejected);
        assert_eq!(game.xp, xp);
        assert_eq!(game.qsl_count(), 0);
        assert_eq!(game.pending_count(), 0);
        let approved = game.submit_qsl_with_roll(id, QslType::Broadcast, 0.0, &mut rng());
        assert_eq!(approved.status, ApplicationStatus::Approved);
    }

    #[test]
    fn duplicate_log_cannot_have_two_qsl() {
        let mut game = Game::new();
        game.identify(&station(6_000_000, "雾湾之声"), SignalKind::Broadcast);
        let id = game.log[0].id;
        assert_eq!(
            game.submit_qsl_with_roll(id, QslType::Broadcast, 0.0, &mut rng())
                .status,
            ApplicationStatus::Approved
        );
        assert_eq!(
            game.submit_qsl_with_roll(id, QslType::Broadcast, 0.0, &mut rng())
                .status,
            ApplicationStatus::Invalid
        );
    }

    #[test]
    fn calendar_advances_one_day_per_24h() {
        let mut game = Game::new();
        game.start_minute = 0;
        assert_eq!(game.world_day(), 1);
        assert_eq!(game.date_label(), "2026-03-01");
        game.tick(86_400.0);
        assert_eq!(game.world_day(), 2);
        assert_eq!(game.date_label(), "2026-03-02");
        game.advance_day();
        assert_eq!(game.world_day(), 3);
        game.tick(40.0 * 86_400.0);
        assert_eq!(game.world_day(), 31);
        assert!(game.month_finished());
    }

    #[test]
    fn date_rolls_over_at_utc_midnight() {
        let mut game = Game::new();
        game.start_minute = 720;
        game.tick(12.0 * 3_600.0 - 1.0);
        assert_eq!(game.world_day(), 1);
        game.tick(1.0);
        assert_eq!(game.world_day(), 2);
        assert_eq!(game.date_label(), "2026-03-02");
    }

    #[test]
    fn save_roundtrip_preserves_dates() {
        let path = std::env::temp_dir().join(format!(
            "freebird-date-{}-{}.tsv",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp()
        ));
        let mut game = Game::new();
        game.start_minute = 0;
        game.advance_day();
        game.identify(&station(6_000_000, "雾湾之声"), SignalKind::Broadcast);
        let first = game.log[0].id;
        let outcome = game.submit_qsl_with_roll(first, QslType::Broadcast, 0.0, &mut rng());
        game.tick(outcome.delay_secs.unwrap() as f32 + 1.0);
        assert_eq!(game.log[0].date, "2026-03-02");
        assert_eq!(game.qsl_cards[0].date, "2026-03-02");
        game.save_to(&path).unwrap();
        let mut loaded = Game::new();
        loaded.load_from(&path).unwrap();
        assert_eq!(loaded.log[0].date, "2026-03-02");
        assert_eq!(loaded.qsl_cards[0].date, "2026-03-02");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn save_roundtrip_preserves_cards_and_pending() {
        let path = std::env::temp_dir().join(format!(
            "freebird-m65-{}-{}.tsv",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp()
        ));
        let mut game = Game::new();
        game.identify(&station(6_000_000, "雾湾之声"), SignalKind::Broadcast);
        game.identify(&station(5_925_000, "北岸信标"), SignalKind::Broadcast);
        let first = game.log[0].id;
        let second = game.log[1].id;
        let outcome = game.submit_qsl_with_roll(first, QslType::Broadcast, 0.0, &mut rng());
        game.tick(outcome.delay_secs.unwrap() as f32 + 1.0);
        game.submit_qsl_with_roll(second, QslType::Broadcast, 0.0, &mut rng());
        game.save_to(&path).unwrap();
        let mut loaded = Game::new();
        loaded.load_from(&path).unwrap();
        assert_eq!(loaded.qsl_count(), 1);
        assert_eq!(loaded.pending_count(), 1);
        assert_eq!(loaded.log.len(), 2);
        assert!(loaded.band_unlocked("40m"));
        assert!(!loaded.band_unlocked("49m"));
        let _ = std::fs::remove_file(path);
    }

    fn m7_station(view: StationView, signal_type: &str, mode: Mode) -> StationView {
        StationView {
            signal_type: signal_type.into(),
            mode,
            ..view
        }
    }

    #[test]
    fn m7_signal_kinds_identify_and_qsl_mapping() {
        let mut game = Game::new();
        let numbers = m7_station(station(7_006_000, "雾湾数字台"), "numbers", Mode::Am);
        assert_eq!(classify(&numbers), SignalKind::Numbers);
        let outcome = game.identify(&numbers, SignalKind::Numbers);
        assert!(outcome.correct, "{}", outcome.message);
        assert!(outcome.xp_delta > 0);
        assert_eq!(game.log[0].kind, SignalKind::Numbers);
        let numbers_id = game.log[0].id;
        assert!(
            game.preview_probability(numbers_id, QslType::Broadcast)
                .is_none()
        );
        assert!(game.preview_probability(numbers_id, QslType::Qso).is_none());

        let rtty = m7_station(station(7_022_000, "雾湾 RTTY 台"), "rtty", Mode::Usb);
        assert!(game.identify(&rtty, SignalKind::Rtty).correct);
        let rtty_id = game.log[1].id;
        assert!(game.preview_probability(rtty_id, QslType::Qso).is_some());

        let weather = m7_station(station(7_014_000, "雾湾气象台"), "weather", Mode::Am);
        assert!(game.identify(&weather, SignalKind::Weather).correct);
        let weather_id = game.log[2].id;
        assert!(
            game.preview_probability(weather_id, QslType::Broadcast)
                .is_some()
        );

        let mut jammed = m7_station(station(7_002_000, "受扰广播台"), "broadcast", Mode::Am);
        jammed.jammed = true;
        assert_eq!(classify(&jammed), SignalKind::Jammer);

        let fm = m7_station(station(29_600_000, "雾湾中继"), "fm", Mode::Fm);
        assert_eq!(classify(&fm), SignalKind::Fm);
        assert!(game.identify(&fm, SignalKind::Fm).correct);
        assert_eq!(game.log[3].kind, SignalKind::Fm);

        assert!(SignalKind::Numbers.mode_factor() > SignalKind::Broadcast.mode_factor());
        assert!(SignalKind::Jammer.mode_factor() > SignalKind::Broadcast.mode_factor());
        assert!(!crate::identify::question_bank().is_empty());
    }
}
