//! Rebindable keyboard shortcuts (ROADMAP §M3 task 5 / DESIGN §7.3).
//!
//! The map is a pure data structure over `egui::Key` so it can be unit-tested
//! without a window. Bindings stay a bijection: rebinding an action to a key
//! that is already taken swaps the two keys instead of leaving duplicates.

use std::path::{Path, PathBuf};

use bevy_egui::egui::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    StepDown,
    StepUp,
    FastStepUp,
    FastStepDown,
    CycleBand,
    CycleMode,
    CycleBandwidth,
    CycleAgc,
    VolumeUp,
    VolumeDown,
    StepSizeDown,
    StepSizeUp,
    TogglePerf,
    ToggleRoom,
    ToggleWorld,
    ToggleSettings,
    ToggleIdentify,
    ToggleLog,
    ToggleTasks,
    TogglePauseWaterfall,
    ToggleAutoRange,
    CycleAtt,
    CyclePre,
    ToggleSquelch,
    ToggleNotch,
}

impl Action {
    pub const ALL: [Action; 25] = [
        Action::StepDown,
        Action::StepUp,
        Action::FastStepUp,
        Action::FastStepDown,
        Action::CycleBand,
        Action::CycleMode,
        Action::CycleBandwidth,
        Action::CycleAgc,
        Action::VolumeUp,
        Action::VolumeDown,
        Action::StepSizeDown,
        Action::StepSizeUp,
        Action::TogglePerf,
        Action::ToggleRoom,
        Action::ToggleWorld,
        Action::ToggleSettings,
        Action::ToggleIdentify,
        Action::ToggleLog,
        Action::ToggleTasks,
        Action::TogglePauseWaterfall,
        Action::ToggleAutoRange,
        Action::CycleAtt,
        Action::CyclePre,
        Action::ToggleSquelch,
        Action::ToggleNotch,
    ];

    /// Stable identifier used in the keymap file.
    pub fn id(self) -> &'static str {
        match self {
            Action::StepDown => "step_down",
            Action::StepUp => "step_up",
            Action::FastStepUp => "fast_step_up",
            Action::FastStepDown => "fast_step_down",
            Action::CycleBand => "cycle_band",
            Action::CycleMode => "cycle_mode",
            Action::CycleBandwidth => "cycle_bandwidth",
            Action::CycleAgc => "cycle_agc",
            Action::VolumeUp => "volume_up",
            Action::VolumeDown => "volume_down",
            Action::StepSizeDown => "step_size_down",
            Action::StepSizeUp => "step_size_up",
            Action::TogglePerf => "toggle_perf",
            Action::ToggleRoom => "toggle_room",
            Action::ToggleWorld => "toggle_world",
            Action::ToggleSettings => "toggle_settings",
            Action::ToggleIdentify => "toggle_identify",
            Action::ToggleLog => "toggle_log",
            Action::ToggleTasks => "toggle_tasks",
            Action::TogglePauseWaterfall => "toggle_pause_waterfall",
            Action::ToggleAutoRange => "toggle_auto_range",
            Action::CycleAtt => "cycle_att",
            Action::CyclePre => "cycle_pre",
            Action::ToggleSquelch => "toggle_squelch",
            Action::ToggleNotch => "toggle_notch",
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|action| action.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::StepDown => "频率 −1 步",
            Action::StepUp => "频率 +1 步",
            Action::FastStepUp => "频率 +10 步",
            Action::FastStepDown => "频率 −10 步",
            Action::CycleBand => "循环波段",
            Action::CycleMode => "循环模式",
            Action::CycleBandwidth => "循环带宽",
            Action::CycleAgc => "循环 AGC",
            Action::VolumeUp => "音量 +",
            Action::VolumeDown => "音量 −",
            Action::StepSizeDown => "步进变小",
            Action::StepSizeUp => "步进变大",
            Action::TogglePerf => "性能面板",
            Action::ToggleRoom => "2D 房间",
            Action::ToggleWorld => "世界窗口",
            Action::ToggleSettings => "设置",
            Action::ToggleIdentify => "识别",
            Action::ToggleLog => "日志",
            Action::ToggleTasks => "委托",
            Action::TogglePauseWaterfall => "暂停瀑布",
            Action::ToggleAutoRange => "频谱自动量程",
            Action::CycleAtt => "ATT 衰减",
            Action::CyclePre => "PRE 前置放大",
            Action::ToggleSquelch => "静噪开关",
            Action::ToggleNotch => "陷波开关",
        }
    }
}

/// Default keyboard layout (DESIGN §7.3 plus the M3 ATT/PRE/squelch/notch keys).
pub const DEFAULT_BINDINGS: [(Action, Key); 25] = [
    (Action::StepDown, Key::ArrowLeft),
    (Action::StepUp, Key::ArrowRight),
    (Action::FastStepUp, Key::ArrowUp),
    (Action::FastStepDown, Key::ArrowDown),
    (Action::CycleBand, Key::B),
    (Action::CycleMode, Key::M),
    (Action::CycleBandwidth, Key::F),
    (Action::CycleAgc, Key::A),
    (Action::VolumeUp, Key::Plus),
    (Action::VolumeDown, Key::Minus),
    (Action::StepSizeDown, Key::OpenBracket),
    (Action::StepSizeUp, Key::CloseBracket),
    (Action::TogglePerf, Key::F12),
    (Action::ToggleRoom, Key::V),
    (Action::ToggleWorld, Key::W),
    (Action::ToggleSettings, Key::G),
    (Action::ToggleIdentify, Key::I),
    (Action::ToggleLog, Key::L),
    (Action::ToggleTasks, Key::T),
    (Action::TogglePauseWaterfall, Key::P),
    (Action::ToggleAutoRange, Key::R),
    (Action::CycleAtt, Key::Q),
    (Action::CyclePre, Key::E),
    (Action::ToggleSquelch, Key::S),
    (Action::ToggleNotch, Key::N),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    bindings: Vec<(Action, Key)>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::defaults()
    }
}

impl Keymap {
    pub fn defaults() -> Self {
        Self {
            bindings: DEFAULT_BINDINGS.to_vec(),
        }
    }

    pub fn bindings(&self) -> &[(Action, Key)] {
        &self.bindings
    }

    pub fn key_for(&self, action: Action) -> Key {
        self.bindings
            .iter()
            .find(|(bound, _)| *bound == action)
            .map(|(_, key)| *key)
            .unwrap_or(Key::F24)
    }

    #[allow(dead_code)]
    pub fn action_for(&self, key: Key) -> Option<Action> {
        self.bindings
            .iter()
            .find(|(_, bound)| *bound == key)
            .map(|(action, _)| *action)
    }

    /// Bind `action` to `key`. If another action already uses `key`, the two
    /// actions swap keys, so every action always stays reachable.
    pub fn rebind(&mut self, action: Action, key: Key) {
        let Some(index) = self.bindings.iter().position(|(a, _)| *a == action) else {
            self.bindings.push((action, key));
            return;
        };
        let old_key = self.bindings[index].1;
        if old_key == key {
            return;
        }
        if let Some(other) = self.bindings.iter().position(|(_, bound)| *bound == key)
            && other != index
        {
            self.bindings[other].1 = old_key;
        }
        self.bindings[index].1 = key;
    }

    pub fn reset(&mut self) {
        *self = Self::defaults();
    }

    /// Serialise as `action_id=KeyName` lines.
    pub fn to_text(&self) -> String {
        let mut text = String::from(
            "# Freebird HF keymap (action=key); delete this file to restore defaults\n",
        );
        for (action, key) in &self.bindings {
            text.push_str(action.id());
            text.push('=');
            text.push_str(key.name());
            text.push('\n');
        }
        text
    }

    /// Parse `action=key` lines on top of the defaults. Unknown actions, keys
    /// and malformed lines are ignored so old or hand-edited files still load.
    pub fn from_text(text: &str) -> Self {
        let mut map = Self::defaults();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((id, key_name)) = line.split_once('=') else {
                continue;
            };
            let Some(action) = Action::from_id(id.trim()) else {
                continue;
            };
            let Some(key) = Key::from_name(key_name.trim()) else {
                continue;
            };
            map.rebind(action, key);
        }
        map
    }

    pub fn path() -> PathBuf {
        crate::game::save_dir().join("keymap.conf")
    }

    pub fn load_from(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_text(&text),
            Err(_) => Self::defaults(),
        }
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, self.to_text())
    }

    pub fn load_default() -> Self {
        Self::load_from(&Self::path())
    }

    pub fn save_default(&self) {
        let _ = self.save_to(&Self::path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bindings_are_complete_and_unique() {
        let map = Keymap::defaults();
        assert_eq!(map.bindings().len(), Action::ALL.len());
        for action in Action::ALL {
            assert_eq!(
                map.action_for(map.key_for(action)),
                Some(action),
                "{} not reachable",
                action.id()
            );
            assert!(Action::from_id(action.id()) == Some(action));
        }
        let mut keys: Vec<&str> = map.bindings().iter().map(|(_, k)| k.name()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), Action::ALL.len(), "duplicate default keys");
    }

    #[test]
    fn default_keys_match_design_table() {
        let map = Keymap::defaults();
        assert_eq!(map.key_for(Action::CycleBand), Key::B);
        assert_eq!(map.key_for(Action::CycleMode), Key::M);
        assert_eq!(map.key_for(Action::CycleBandwidth), Key::F);
        assert_eq!(map.key_for(Action::CycleAgc), Key::A);
        assert_eq!(map.key_for(Action::CycleAtt), Key::Q);
        assert_eq!(map.key_for(Action::CyclePre), Key::E);
        assert_eq!(map.key_for(Action::ToggleSquelch), Key::S);
        assert_eq!(map.key_for(Action::ToggleNotch), Key::N);
        assert_eq!(map.key_for(Action::TogglePauseWaterfall), Key::P);
        assert_eq!(map.key_for(Action::ToggleAutoRange), Key::R);
        assert_eq!(map.key_for(Action::ToggleRoom), Key::V);
    }

    #[test]
    fn rebind_moves_action_to_new_key() {
        let mut map = Keymap::defaults();
        map.rebind(Action::CycleBand, Key::Z);
        assert_eq!(map.key_for(Action::CycleBand), Key::Z);
        assert_eq!(map.action_for(Key::Z), Some(Action::CycleBand));
        assert_eq!(map.action_for(Key::B), None);
    }

    #[test]
    fn rebind_conflicting_key_swaps_bindings() {
        let mut map = Keymap::defaults();
        map.rebind(Action::CycleAtt, Key::B);
        assert_eq!(map.key_for(Action::CycleAtt), Key::B);
        assert_eq!(map.key_for(Action::CycleBand), Key::Q);
        assert_eq!(map.action_for(Key::B), Some(Action::CycleAtt));
        assert_eq!(map.action_for(Key::Q), Some(Action::CycleBand));
        let mut keys: Vec<Key> = map.bindings().iter().map(|(_, k)| *k).collect();
        keys.sort_by_key(|k| k.name());
        keys.dedup();
        assert_eq!(keys.len(), Action::ALL.len());
    }

    #[test]
    fn text_roundtrip_preserves_custom_bindings() {
        let mut map = Keymap::defaults();
        map.rebind(Action::ToggleNotch, Key::K);
        map.rebind(Action::CyclePre, Key::Y);
        let text = map.to_text();
        let parsed = Keymap::from_text(&text);
        assert_eq!(parsed, map);
        assert!(text.contains("toggle_notch=K"));
        assert!(text.contains("cycle_pre=Y"));
    }

    #[test]
    fn from_text_ignores_unknown_and_malformed_lines() {
        let text = "\
# comment
bogus_action=Z
toggle_squelch=NotAKey
no_equals_sign
toggle_squelch = X
";
        let map = Keymap::from_text(text);
        assert_eq!(map.key_for(Action::ToggleSquelch), Key::X);
        assert_eq!(map.key_for(Action::CycleBand), Key::B);
        assert_eq!(map.bindings().len(), Action::ALL.len());
    }

    #[test]
    fn reset_restores_defaults() {
        let mut map = Keymap::defaults();
        map.rebind(Action::CycleBand, Key::Z);
        map.rebind(Action::CycleMode, Key::Y);
        map.reset();
        assert_eq!(map, Keymap::defaults());
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("freebird-keymap-test-{}", std::process::id()));
        let path = dir.join("keymap.conf");
        let mut map = Keymap::defaults();
        map.rebind(Action::ToggleLog, Key::O);
        map.save_to(&path).expect("save keymap");
        let loaded = Keymap::load_from(&path);
        assert_eq!(loaded, map);
        let _ = std::fs::remove_dir_all(&dir);

        let missing = Keymap::load_from(Path::new("definitely/not/here/keymap.conf"));
        assert_eq!(missing, Keymap::defaults());
    }
}
