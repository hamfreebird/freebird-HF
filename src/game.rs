//! M6 game state: identification, XP, tasks, logbook, unlocks, tutorial, save.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use time::OffsetDateTime;

use crate::dsp::Snapshot;
use crate::radio::{Mode, band_for_freq};
use crate::station::StationView;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalKind {
    Broadcast,
    Ssb,
    Cw,
    Jammer,
    Unknown,
}

impl SignalKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Broadcast => "广播",
            Self::Ssb => "SSB 通联",
            Self::Cw => "CW",
            Self::Jammer => "干扰",
            Self::Unknown => "未知",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Broadcast => "broadcast",
            Self::Ssb => "ssb",
            Self::Cw => "cw",
            Self::Jammer => "jammer",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "broadcast" => Self::Broadcast,
            "ssb" => Self::Ssb,
            "cw" => Self::Cw,
            "jammer" => Self::Jammer,
            _ => Self::Unknown,
        }
    }
}

pub fn classify(station: &StationView) -> SignalKind {
    if station.jammed {
        return SignalKind::Jammer;
    }
    match station.mode {
        Mode::Am => SignalKind::Broadcast,
        Mode::Usb | Mode::Lsb => SignalKind::Ssb,
        Mode::Cw => SignalKind::Cw,
    }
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

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub utc: String,
    pub freq_hz: u64,
    pub mode: Mode,
    pub kind: SignalKind,
    pub name: String,
    pub program: String,
    pub snr_db: f32,
    pub country: String,
    pub language: String,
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
    pub difficulty: Difficulty,
    pub hint: bool,
    pub tutorial_step: u8,
    pub tutorial_done: bool,
    pub last_message: String,
    save_path: PathBuf,
}

impl Game {
    pub fn new() -> Self {
        Self {
            xp: 0,
            level: 1,
            streak: 0,
            log: Vec::new(),
            identified: HashSet::new(),
            tasks: default_tasks(),
            difficulty: Difficulty::Standard,
            hint: true,
            tutorial_step: 0,
            tutorial_done: false,
            last_message: "调准一个信号，按 I 识别。".into(),
            save_path: PathBuf::new(),
        }
    }

    pub fn load_or_new() -> Self {
        let path = default_save_path();
        let mut game = Self::new();
        if game.load_from(&path).is_ok() {
            game.last_message =
                format!("已读取存档 · Lv{} · {} 条日志", game.level, game.log.len());
        }
        game.save_path = path;
        game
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

    pub fn band_required_level(name: &str) -> u32 {
        match name {
            "49m" | "41m" | "40m" | "31m" => 1,
            "20m" | "30m" => 2,
            "25m" | "22m" | "19m" | "16m" => 3,
            "15m" | "12m" | "10m" | "17m" | "80m" | "160m" => 4,
            _ => 1,
        }
    }

    pub fn band_unlocked(&self, name: &str) -> bool {
        self.level >= Self::band_required_level(name)
    }

    pub fn mode_unlocked(&self, mode: Mode) -> bool {
        mode != Mode::Cw || self.level >= 2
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
        let kind = classify(station);
        let mut changed = false;
        if kind == SignalKind::Broadcast && station.snr_db > 5.0 {
            changed |= self.complete(0);
        }
        if matches!(kind, SignalKind::Ssb)
            && band_for_freq(station.freq_hz).is_some_and(|band| matches!(band.name, "40m" | "41m"))
        {
            changed |= self.complete(3);
        }
        if changed {
            self.save();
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
        let mode_factor = match station.mode {
            Mode::Am => 1.0,
            Mode::Usb | Mode::Lsb => 1.3,
            Mode::Cw => 1.6,
        };
        let streak_factor = 1.0 + 0.1 * self.streak.min(10) as f32;
        let assist = self.difficulty.factor() * if self.hint { 0.8 } else { 1.0 };
        let xp_gain = (100.0 * snr_factor * mode_factor * streak_factor * assist).round() as u32;
        self.xp = self.xp.saturating_add(xp_gain);
        self.streak = (self.streak + 1).min(10);
        self.level = self.level.max(level_for_xp(self.xp));
        self.identified.insert(station.freq_hz);
        self.log.push(LogEntry {
            utc: utc_stamp(),
            freq_hz: station.freq_hz,
            mode: station.mode,
            kind: truth,
            name: station.name.clone(),
            program: station.program.clone(),
            snr_db: station.snr_db,
            country: station.country.clone(),
            language: station.language.clone(),
        });
        if truth == SignalKind::Broadcast {
            self.complete(1);
        }
        self.tasks[2].progress = self.log.len() as u32;
        if self.tasks[2].progress >= self.tasks[2].target {
            self.complete(2);
        }
        if truth == SignalKind::Jammer {
            self.complete(4);
        }
        self.last_message = format!(
            "识别正确：{} · {} +{} XP{}",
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
        let mut out = String::from("FREEBIRD_GAME\t1\n");
        out.push_str(&format!("xp\t{}\n", self.xp));
        out.push_str(&format!("level\t{}\n", self.level));
        out.push_str(&format!("streak\t{}\n", self.streak));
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
                "log\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{}\t{}\n",
                entry.freq_hz,
                escape(&entry.utc),
                mode_key(entry.mode),
                entry.kind.key(),
                escape(&entry.name),
                escape(&entry.program),
                entry.snr_db,
                escape(&entry.country),
                escape(&entry.language),
            ));
        }
        fs::write(path, out)
    }

    pub fn load_from(&mut self, path: &Path) -> io::Result<()> {
        let text = fs::read_to_string(path)?;
        let mut lines = text.lines();
        if lines.next() != Some("FREEBIRD_GAME\t1") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown save version",
            ));
        }
        let mut log = Vec::new();
        let mut identified = HashSet::new();
        for line in lines {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                ["xp", value] => self.xp = value.parse().unwrap_or(self.xp),
                ["level", value] => self.level = value.parse().unwrap_or(self.level),
                ["streak", value] => self.streak = value.parse().unwrap_or(self.streak),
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
                    if let Ok(freq_hz) = freq.parse::<u64>() {
                        log.push(LogEntry {
                            utc: unescape(utc),
                            freq_hz,
                            mode: parse_mode(mode),
                            kind: SignalKind::parse(kind),
                            name: unescape(name),
                            program: unescape(program),
                            snr_db: snr.parse().unwrap_or(0.0),
                            country: unescape(country),
                            language: unescape(language),
                        });
                    }
                }
                _ => {}
            }
        }
        self.log = log;
        self.identified = identified;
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
        self.last_message = format!("委托完成：{title} +{reward} XP");
        true
    }
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

pub fn default_save_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("freebird-hf").join("save.tsv")
    } else {
        PathBuf::from("freebird-hf-save.tsv")
    }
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
    ("听见", "用滚轮或 ←/→ 调谐，找到 49m 的广播信号。"),
    ("看清", "点击频谱或拖动调谐；用 F 切换带宽，观察瀑布变化。"),
    ("调准", "切到 41m/40m 业余段，用 LSB/USB 听一个 SSB 信号。"),
    (
        "抄收",
        "按 I 打开识别面板，选择信号类型；正确后会写入日志。",
    ),
    (
        "成长",
        "按 T 看委托，按 L 看日志；XP 升级会解锁新波段与 CW。",
    ),
];

fn default_tasks() -> Vec<Task> {
    vec![
        Task {
            title: "听见",
            detail: "调准任意一个广播信号",
            target: 1,
            progress: 0,
            done: false,
            reward: 50,
        },
        Task {
            title: "认出广播",
            detail: "正确识别一个广播台",
            target: 1,
            progress: 0,
            done: false,
            reward: 100,
        },
        Task {
            title: "建立日志",
            detail: "累计识别 3 个不同台站",
            target: 3,
            progress: 0,
            done: false,
            reward: 150,
        },
        Task {
            title: "听见通联",
            detail: "在 40m/41m 调准一个 SSB 信号",
            target: 1,
            progress: 0,
            done: false,
            reward: 150,
        },
        Task {
            title: "识别干扰",
            detail: "正确识别一个受扰台",
            target: 1,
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
    }
}

fn parse_mode(value: &str) -> Mode {
    match value {
        "usb" => Mode::Usb,
        "lsb" => Mode::Lsb,
        "cw" => Mode::Cw,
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

    fn station() -> StationView {
        StationView {
            name: "测试台".into(),
            freq_hz: 6_000_000,
            mode: Mode::Am,
            program: "新闻".into(),
            offset_hz: 0.0,
            active: true,
            local_audio: false,
            on_air: true,
            snr_db: 24.0,
            power_kw: 100.0,
            distance_km: 100.0,
            language: "中文".into(),
            country: "中国".into(),
            city: "北京".into(),
            schedule: "全天".into(),
            program_kind: "news".into(),
            jammed: false,
        }
    }

    #[test]
    fn classification_matches_mode_and_jammer() {
        let mut station = station();
        assert_eq!(classify(&station), SignalKind::Broadcast);
        station.mode = Mode::Lsb;
        assert_eq!(classify(&station), SignalKind::Ssb);
        station.jammed = true;
        assert_eq!(classify(&station), SignalKind::Jammer);
    }

    #[test]
    fn level_curve_is_forward_only() {
        assert_eq!(level_for_xp(0), 1);
        assert_eq!(level_for_xp(200), 2);
        assert_eq!(level_for_xp(449), 2);
        assert_eq!(level_for_xp(450), 3);
        assert!(level_start_xp(3) > level_start_xp(2));
    }

    #[test]
    fn identify_adds_log_xp_and_task_progress() {
        let mut game = Game::new();
        let outcome = game.identify(&station(), SignalKind::Broadcast);
        assert!(outcome.correct);
        assert!(outcome.xp_delta > 0);
        assert_eq!(game.log.len(), 1);
        assert!(game.is_known(6_000_000));
        assert!(game.tasks[1].done);
        let again = game.identify(&station(), SignalKind::Broadcast);
        assert!(again.already);
        assert_eq!(game.log.len(), 1);
    }

    #[test]
    fn wrong_identification_resets_streak_and_costs_xp() {
        let mut game = Game::new();
        game.streak = 3;
        let outcome = game.identify(&station(), SignalKind::Cw);
        assert!(!outcome.correct);
        assert_eq!(game.streak, 0);
        assert_eq!(game.xp, 0);
    }

    #[test]
    fn save_roundtrip() {
        let path = std::env::temp_dir().join(format!(
            "freebird-game-test-{}-{}.tsv",
            std::process::id(),
            utc_stamp().replace(':', "")
        ));
        let mut game = Game::new();
        game.identify(&station(), SignalKind::Broadcast);
        game.tutorial_done = true;
        game.save_to(&path).unwrap();
        let mut loaded = Game::new();
        loaded.load_from(&path).unwrap();
        assert_eq!(loaded.xp, game.xp);
        assert_eq!(loaded.log.len(), 1);
        assert!(loaded.is_known(6_000_000));
        assert!(loaded.tutorial_done);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unlock_table_grows_with_level() {
        let mut game = Game::new();
        assert!(game.band_unlocked("49m"));
        assert!(!game.band_unlocked("20m"));
        game.level = 2;
        assert!(game.band_unlocked("20m"));
        assert!(game.mode_unlocked(Mode::Cw));
    }
}
