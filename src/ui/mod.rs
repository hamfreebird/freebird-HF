//! egui UI for M1: receiver controls, panadapter/waterfall and debug panel.

mod fonts;
mod panadapter;
mod room;
mod screens;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, pos2, vec2};
use time::OffsetDateTime;
use time::macros::format_description;

use crate::audio::OutputInfo;
use crate::dsp::Snapshot;
use crate::game::{Difficulty, Game, QslCard, QslType, SignalKind, TUTORIAL, classify};
use crate::keymap::{Action, Keymap};
use crate::radio::{
    ATT_STEPS_DB, AgcMode, BANDS, IQ_SAMPLE_RATE, Mode, NOTCH_MAX_HZ, NOTCH_MIN_HZ, PRE_STEPS_DB,
    RadioState, SQUELCH_MAX_DBM, SQUELCH_MIN_DBM, STEPS_HZ, band_for_freq,
};
use panadapter::Panadapter;
use screens::Screen;

const AMBER: Color32 = Color32::from_rgb(255, 190, 90);
const GREEN: Color32 = Color32::from_rgb(120, 230, 150);
const RED: Color32 = Color32::from_rgb(240, 100, 90);
const DIM: Color32 = Color32::from_rgb(120, 130, 140);

struct PeakHold {
    units: f32,
    at: Instant,
}

struct Memory {
    name: &'static str,
    freq_hz: u64,
    mode: Mode,
    bandwidth_hz: f32,
}

const MEMORIES: [Memory; 6] = [
    Memory {
        name: "AM 6030",
        freq_hz: 6_030_000,
        mode: Mode::Am,
        bandwidth_hz: 6_000.0,
    },
    Memory {
        name: "LSB 7060",
        freq_hz: 7_060_000,
        mode: Mode::Lsb,
        bandwidth_hz: 2_400.0,
    },
    Memory {
        name: "CW 7030",
        freq_hz: 7_030_000,
        mode: Mode::Cw,
        bandwidth_hz: 500.0,
    },
    Memory {
        name: "USB 14270",
        freq_hz: 14_270_000,
        mode: Mode::Usb,
        bandwidth_hz: 2_400.0,
    },
    Memory {
        name: "AM 9650",
        freq_hz: 9_650_000,
        mode: Mode::Am,
        bandwidth_hz: 6_000.0,
    },
    Memory {
        name: "USB 28500",
        freq_hz: 28_500_000,
        mode: Mode::Usb,
        bandwidth_hz: 2_400.0,
    },
];

#[derive(Resource)]
pub struct UiState {
    pub radio: Arc<RadioState>,
    pub snapshot: Arc<Mutex<Snapshot>>,
    pub audio: OutputInfo,
    cat_sfx: Option<crate::audio::SfxPlayer>,
    panadapter: Panadapter,
    room_texture: Option<egui::TextureHandle>,
    cjk_loaded: bool,
    styled: bool,
    style_contrast: bool,
    pub show_perf: bool,
    pub show_room: bool,
    pub show_settings: bool,
    pub show_world: bool,
    pub game: Game,
    pub show_identify: bool,
    pub show_log: bool,
    pub show_tasks: bool,
    pub show_tutorial: bool,
    pub screen: Screen,
    pub settings_return: Screen,
    pub load_return: Screen,
    pub save_return: Screen,
    pub qsl_tab: QslType,
    pub qsl_page: usize,
    pub selected_log_id: Option<u64>,
    pub selected_qsl: Option<QslCard>,
    pub quiz_index: usize,
    pub quiz_feedback: Option<(bool, String)>,
    pub transient_message: String,
    pub auto_range: bool,
    pub waterfall_ms: u32,
    pub contrast: f32,
    pub ui_scale: f32,
    pub high_contrast: bool,
    pub keymap: Keymap,
    pub keymap_listening: Option<Action>,
    applied_scale: f32,
    s_peak: PeakHold,
    started: Instant,
}

impl UiState {
    pub fn new(
        radio: Arc<RadioState>,
        snapshot: Arc<Mutex<Snapshot>>,
        audio: OutputInfo,
        cat_sfx: Option<crate::audio::SfxPlayer>,
    ) -> Self {
        let game = Game::new();
        let show_tutorial = false;
        radio.set_paused(true);
        audio.set_receiver_muted(true);
        audio.set_pause_muted(true);
        Self {
            radio,
            snapshot,
            audio,
            cat_sfx,
            panadapter: Panadapter::default(),
            room_texture: None,
            cjk_loaded: false,
            styled: false,
            style_contrast: false,
            show_perf: false,
            show_room: true,
            show_settings: false,
            show_world: false,
            game,
            show_identify: false,
            show_log: false,
            show_tasks: false,
            show_tutorial,
            screen: Screen::MainMenu,
            settings_return: Screen::MainMenu,
            load_return: Screen::MainMenu,
            save_return: Screen::Pause,
            qsl_tab: QslType::Broadcast,
            qsl_page: 0,
            selected_log_id: None,
            selected_qsl: None,
            quiz_index: 0,
            quiz_feedback: None,
            transient_message: String::new(),
            auto_range: true,
            waterfall_ms: 33,
            contrast: 1.0,
            ui_scale: 1.0,
            high_contrast: false,
            keymap: Keymap::load_default(),
            keymap_listening: None,
            applied_scale: 1.0,
            s_peak: PeakHold {
                units: 0.0,
                at: Instant::now(),
            },
            started: Instant::now(),
        }
    }

    pub fn start_new_game(&mut self) {
        self.game = Game::new();
        self.game.attach_save_path(crate::game::default_save_path());
        self.radio.set_freq_hz(7_060_000);
        self.radio.set_mode(Mode::Lsb);
        self.radio.set_bandwidth_hz(Mode::Lsb.default_bandwidth());
        self.screen = Screen::Playing;
        self.selected_log_id = None;
        self.selected_qsl = None;
        self.transient_message.clear();
        self.game.save();
    }

    pub fn load_game_from(&mut self, path: &std::path::Path) -> bool {
        let mut game = Game::new();
        if game.load_from(path).is_err() {
            self.transient_message = "读取失败：存档不存在或格式不兼容".into();
            return false;
        }
        game.attach_save_path(path.to_path_buf());
        self.game = game;
        self.radio.set_freq_hz(7_060_000);
        self.radio.set_mode(Mode::Lsb);
        self.radio.set_bandwidth_hz(Mode::Lsb.default_bandwidth());
        self.screen = Screen::Playing;
        self.selected_log_id = None;
        self.selected_qsl = None;
        true
    }

    pub fn enter_main_menu(&mut self) {
        self.screen = Screen::MainMenu;
        self.selected_qsl = None;
        self.selected_log_id = None;
    }

    pub fn resume_from_pause(&mut self) {
        self.screen = Screen::Playing;
    }

    pub fn back_screen(&mut self) {
        self.screen = match self.screen {
            Screen::Pause => Screen::Playing,
            Screen::Settings => self.settings_return,
            Screen::LoadGame => self.load_return,
            Screen::SaveGame => self.save_return,
            Screen::MainMenu => Screen::MainMenu,
            _ => Screen::Playing,
        };
    }
}

pub fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
}

pub fn ui_system(mut contexts: EguiContexts, mut state: ResMut<UiState>, time: Res<Time>) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    if !state.cjk_loaded {
        fonts::install(ctx);
        state.cjk_loaded = true;
    }
    if state.room_texture.is_none() {
        state.room_texture = room::load_texture(ctx, "room-base", "local_assets/art/room_base.png")
            .or_else(|| room::load_texture(ctx, "room-base", "assets/images/room_base.png"));
    }
    if !state.styled || state.style_contrast != state.high_contrast {
        apply_style(ctx, state.high_contrast);
        state.styled = true;
        state.style_contrast = state.high_contrast;
    }
    if (state.applied_scale - state.ui_scale).abs() > 0.001 {
        ctx.set_zoom_factor(state.ui_scale);
        state.applied_scale = state.ui_scale;
    }

    let io_active = state.screen == Screen::Playing;
    state.radio.set_paused(!io_active);
    state.radio.set_world_day(state.game.world_day());
    state.audio.set_receiver_muted(!state.game.audio_enabled());
    state.audio.set_pause_muted(!io_active);

    let radio = state.radio.clone();
    let snap = state.snapshot.lock().unwrap().clone();
    let audio_ok = state.audio.ok;
    let audio_device = state.audio.device.clone();
    let audio_rate = state.audio.sample_rate;
    let audio_channels = state.audio.channels;
    let underruns = state.audio.stats.underruns.load(Ordering::Relaxed);
    let peak = state.audio.stats.take_peak();
    let fps = 1.0 / time.delta_secs().max(1e-6);

    if state.screen != Screen::Playing {
        if state.keymap_listening.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.back_screen();
        }
        screens::draw(ctx, &mut state, &snap, &radio);
        return;
    }

    if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
        state.game.advance_day();
    }
    state.game.tick(time.delta_secs());
    state.radio.set_world_day(state.game.world_day());
    if let Some(sfx) = state.cat_sfx.as_mut() {
        sfx.tick();
    }
    state.game.update_from_snapshot(&snap);

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.screen = Screen::Pause;
        state.radio.set_paused(true);
        state.audio.set_pause_muted(true);
        screens::draw(ctx, &mut state, &snap, &radio);
        return;
    }
    let shift = ctx.input(|i| i.modifiers.shift);
    let pressed: Vec<Action> = ctx.input(|i| {
        state
            .keymap
            .bindings()
            .iter()
            .filter(|(_, key)| i.key_pressed(*key))
            .map(|(action, _)| *action)
            .collect()
    });
    apply_keys(&pressed, shift, &mut state, &radio);
    if state.screen != Screen::Playing {
        screens::draw(ctx, &mut state, &snap, &radio);
        return;
    }
    if !state.transient_message.is_empty() {
        egui::Area::new(egui::Id::new("playing-toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -26.0])
            .show(ctx, |ui| {
                let style = ui.style().clone();
                egui::Frame::popup(&style)
                    .fill(Color32::from_rgba_unmultiplied(18, 20, 24, 235))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&state.transient_message).color(AMBER));
                    });
            });
    }

    state.panadapter.auto_range = state.auto_range;
    state.panadapter.contrast = state.contrast;
    state.panadapter.row_interval =
        std::time::Duration::from_millis(state.waterfall_ms.max(10) as u64);

    let mut viewport_ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("freebird_viewport"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );

    egui::Panel::top("top")
        .exact_size(34.0)
        .show(&mut viewport_ui, |ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("FREEBIRD HF")
                        .strong()
                        .size(16.0)
                        .color(AMBER),
                );
                ui.separator();
                let (utc, local) = clock_strings();
                ui.monospace(format!("世界 {}", state.game.date_label()));
                if state.game.month_finished() {
                    ui.label(RichText::new("本月完成").color(GREEN));
                }
                ui.monospace(format!("UTC {utc}"));
                ui.monospace(format!("本地 {local}"));
                ui.separator();
                let band = band_for_freq(radio.freq_hz())
                    .map(|b| b.name)
                    .unwrap_or("OUT");
                ui.label(format!("波段 {band}"));
                ui.separator();
                ui.label(format!("跨度 {:.0} kHz", IQ_SAMPLE_RATE as f32 / 1000.0));
                ui.separator();
                ui.label(format!("时标 x{}", radio.time_scale()));
                ui.separator();
                ui.label(
                    RichText::new(format!("Lv{} · {} XP", state.game.level, state.game.xp))
                        .color(AMBER),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (dot, text) = if audio_ok {
                        (
                            GREEN,
                            format!(
                                "音频 {} · {} Hz · {}ch",
                                audio_device, audio_rate, audio_channels
                            ),
                        )
                    } else {
                        (Color32::RED, "音频设备未就绪".to_string())
                    };
                    ui.label(RichText::new("●").color(dot));
                    ui.label(RichText::new(text).color(DIM));
                    ui.separator();
                    if ui
                        .button(format!(
                            "世界 {}",
                            state.keymap.key_for(Action::ToggleWorld).name()
                        ))
                        .clicked()
                    {
                        state.screen = Screen::World;
                    }
                    if ui
                        .button(format!(
                            "设置 {}",
                            state.keymap.key_for(Action::ToggleSettings).name()
                        ))
                        .clicked()
                    {
                        state.settings_return = Screen::Playing;
                        state.screen = Screen::Settings;
                    }
                });
            });
        });

    egui::Panel::left("controls")
        .resizable(false)
        .exact_size(300.0)
        .show(&mut viewport_ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new("VFO A").color(DIM));
                    let khz = radio.freq_hz() as f64 / 1000.0;
                    ui.label(
                        RichText::new(format!("{khz:>10.1}"))
                            .monospace()
                            .size(28.0)
                            .color(GREEN),
                    );
                    ui.label(RichText::new("kHz").size(10.0).color(DIM));
                    ui.horizontal(|ui| {
                        if ui
                            .button(format!(
                                "识别 {}",
                                state.keymap.key_for(Action::ToggleIdentify).name()
                            ))
                            .clicked()
                        {
                            state.screen = Screen::Identify;
                        }
                        if ui
                            .button(format!(
                                "日志 {}",
                                state.keymap.key_for(Action::ToggleLog).name()
                            ))
                            .clicked()
                        {
                            state.screen = Screen::Log;
                        }
                        if ui
                            .button(format!(
                                "委托 {}",
                                state.keymap.key_for(Action::ToggleTasks).name()
                            ))
                            .clicked()
                        {
                            state.screen = Screen::Tasks;
                        }
                    });

                    ui.add_space(4.0);
                    ui.label(RichText::new("台站").color(DIM));
                    if let Some(station) = Game::active_station(&snap) {
                        let known = state.game.is_known(station.freq_hz);
                        if known {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {:.0} kHz",
                                    station.name,
                                    station.freq_hz as f32 / 1000.0
                                ))
                                .color(GREEN),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{}（{}）",
                                    station.program,
                                    if station.local_audio {
                                        "本地测试音频"
                                    } else {
                                        "合成测试音"
                                    }
                                ))
                                .size(10.0)
                                .color(DIM),
                            );
                            if !station.language.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · {:.0} kW · {:.0} km",
                                        station.language,
                                        station.country,
                                        station.power_kw,
                                        station.distance_km
                                    ))
                                    .size(10.0)
                                    .color(DIM),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "SNR {:.0} dB · {} · {}",
                                        station.snr_db,
                                        station.schedule,
                                        program_kind_label(&station.program_kind)
                                    ))
                                    .size(10.0)
                                    .color(if station.snr_db > 15.0 { GREEN } else { AMBER }),
                                );
                            }
                            if station.jammed {
                                ui.label(
                                    RichText::new("受干扰 · 无法正常接收".to_string())
                                        .size(10.0)
                                        .color(RED),
                                );
                            }
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "未知信号 · {:.0} kHz",
                                    station.freq_hz as f32 / 1000.0
                                ))
                                .color(AMBER),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} 模式 · SNR {:.0} dB · 按 I 识别",
                                    station.mode.label(),
                                    station.snr_db
                                ))
                                .size(10.0)
                                .color(DIM),
                            );
                            if station.jammed {
                                ui.label(
                                    RichText::new("持续差拍/蜂鸣 · 疑似干扰".to_string())
                                        .size(10.0)
                                        .color(RED),
                                );
                            }
                        }
                        if station.mode != radio.mode() && known {
                            ui.label(
                                RichText::new(format!("提示：模式应设为 {}", station.mode.label()))
                                    .size(10.0)
                                    .color(AMBER),
                            );
                        }
                    } else if let Some(station) = snap
                        .stations
                        .iter()
                        .min_by(|a, b| a.offset_hz.abs().partial_cmp(&b.offset_hz.abs()).unwrap())
                    {
                        let name = if state.game.is_known(station.freq_hz) {
                            station.name.clone()
                        } else {
                            "未知信号".to_string()
                        };
                        ui.label(
                            RichText::new(format!(
                                "未调准 · 最近 {:.0} kHz（{name}）",
                                station.freq_hz as f32 / 1000.0
                            ))
                            .size(11.0)
                            .color(DIM),
                        );
                    } else {
                        ui.label(RichText::new("未发现台站").size(11.0).color(DIM));
                    }

                    ui.add_space(4.0);
                    ui.label(RichText::new("步进").color(DIM));
                    ui.horizontal_wrapped(|ui| {
                        for &step in STEPS_HZ {
                            let label = if step >= 1000 {
                                format!("{}k", step / 1000)
                            } else {
                                format!("{step}")
                            };
                            if ui
                                .selectable_label(radio.step_hz() == step, label)
                                .clicked()
                            {
                                radio.set_step_hz(step);
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(RichText::new("波段").color(DIM));
                    let current_band = band_for_freq(radio.freq_hz()).map(|b| b.name);
                    egui::Grid::new("bands")
                        .num_columns(3)
                        .spacing([4.0, 4.0])
                        .show(ui, |ui| {
                            for (index, band) in BANDS.iter().enumerate() {
                                let unlocked = state.game.band_unlocked(band.name);
                                let label = if unlocked {
                                    band.name.to_string()
                                } else {
                                    format!("锁 {}", band.name)
                                };
                                let response = ui
                                    .selectable_label(
                                        unlocked && current_band == Some(band.name),
                                        label,
                                    )
                                    .on_hover_text(if unlocked {
                                        format!(
                                            "{:.0}–{:.0} kHz",
                                            band.start_hz as f32 / 1000.0,
                                            band.end_hz as f32 / 1000.0
                                        )
                                    } else {
                                        format!(
                                            "需要 {} 张已到货 QSL · 当前 {} 张",
                                            Game::band_required_qsl(band.name),
                                            state.game.qsl_count()
                                        )
                                    });
                                if response.clicked() && unlocked {
                                    radio.set_freq_hz(band.default_hz);
                                }
                                if (index + 1) % 3 == 0 {
                                    ui.end_row();
                                }
                            }
                        });

                    ui.add_space(6.0);
                    ui.label(RichText::new("记忆频道").color(DIM));
                    egui::Grid::new("memories")
                        .num_columns(3)
                        .spacing([4.0, 4.0])
                        .show(ui, |ui| {
                            for (index, memory) in MEMORIES.iter().enumerate() {
                                let band = band_for_freq(memory.freq_hz).map(|band| band.name);
                                let unlocked = band
                                    .is_some_and(|name| state.game.band_unlocked(name))
                                    && state.game.mode_unlocked(memory.mode);
                                let selected = unlocked
                                    && radio.freq_hz() == memory.freq_hz
                                    && radio.mode() == memory.mode;
                                let label = if unlocked {
                                    memory.name.to_string()
                                } else {
                                    format!("锁 {}", memory.name)
                                };
                                if ui
                                    .selectable_label(selected, label)
                                    .on_hover_text(format!(
                                        "{:.1} kHz · {} · {:.1} kHz",
                                        memory.freq_hz as f32 / 1000.0,
                                        memory.mode.label(),
                                        memory.bandwidth_hz / 1000.0
                                    ))
                                    .clicked()
                                    && unlocked
                                {
                                    radio.set_freq_hz(memory.freq_hz);
                                    radio.set_mode(memory.mode);
                                    radio.set_bandwidth_hz(memory.bandwidth_hz);
                                }
                                if (index + 1) % 3 == 0 {
                                    ui.end_row();
                                }
                            }
                        });

                    ui.add_space(6.0);
                    ui.label(RichText::new("模式").color(DIM));
                    ui.horizontal_wrapped(|ui| {
                        for mode in Mode::ALL {
                            let unlocked = state.game.mode_unlocked(mode);
                            let label = if unlocked {
                                mode.label().to_string()
                            } else {
                                format!("锁 {}", mode.label())
                            };
                            let response = ui
                                .selectable_label(unlocked && radio.mode() == mode, label)
                                .on_hover_text(if unlocked {
                                    format!("{} 模式", mode.label())
                                } else {
                                    format!(
                                        "需要 {} 张已到货 QSL · 当前 {} 张",
                                        Game::mode_required_qsl(mode),
                                        state.game.qsl_count()
                                    )
                                });
                            if response.clicked() && unlocked {
                                radio.set_mode(mode);
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(RichText::new("带宽").color(DIM));
                    ui.horizontal_wrapped(|ui| {
                        for &bw in radio.mode().bandwidths() {
                            let label = format!("{:.1}k", bw / 1000.0);
                            if ui
                                .selectable_label((radio.bandwidth_hz() - bw).abs() < 1.0, label)
                                .clicked()
                            {
                                radio.set_bandwidth_hz(bw);
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(RichText::new("AGC").color(DIM));
                    ui.horizontal(|ui| {
                        for agc in AgcMode::ALL {
                            if ui
                                .selectable_label(radio.agc() == agc, agc.label())
                                .on_hover_text(match agc {
                                    AgcMode::Off => "关闭 AGC（强台会削顶）",
                                    AgcMode::Fast => "快 AGC：攻击 3 ms / 释放 300 ms",
                                    AgcMode::Slow => "慢 AGC：攻击 10 ms / 释放 1.5 s",
                                })
                                .clicked()
                            {
                                radio.set_agc(agc);
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(RichText::new("前端").color(DIM));
                    ui.horizontal_wrapped(|ui| {
                        for &db in &ATT_STEPS_DB {
                            let label = if db == 0 {
                                "ATT 0".to_string()
                            } else {
                                format!("ATT −{db}")
                            };
                            if ui
                                .selectable_label(radio.att_db() == db, label)
                                .on_hover_text(format!(
                                    "前端衰减 {db} dB，降低过载并抬高底噪相对电平 · 快捷键 {}",
                                    state.keymap.key_for(Action::CycleAtt).name()
                                ))
                                .clicked()
                            {
                                radio.set_att_db(db);
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for &db in &PRE_STEPS_DB {
                            let label = if db == 0 {
                                "PRE 0".to_string()
                            } else {
                                format!("PRE +{db}")
                            };
                            if ui
                                .selectable_label(radio.pre_db() == db, label)
                                .on_hover_text(format!(
                                    "前置放大 +{db} dB，提高灵敏度并放大底噪 · 快捷键 {}",
                                    state.keymap.key_for(Action::CyclePre).name()
                                ))
                                .clicked()
                            {
                                radio.set_pre_db(db);
                            }
                        }
                    });

                    ui.add_space(8.0);
                    let mut rf = radio.rf_gain();
                    if ui
                        .add(egui::Slider::new(&mut rf, 0.0..=1.0).text("RF 增益"))
                        .on_hover_text("连续调节 RF 增益，影响 S 表读数与噪声底")
                        .changed()
                    {
                        radio.set_rf_gain(rf);
                    }
                    let mut volume = radio.volume();
                    if ui
                        .add(egui::Slider::new(&mut volume, 0.0..=1.0).text("音量"))
                        .changed()
                    {
                        radio.set_volume(volume);
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let mut squelch_on = radio.squelch_on();
                        if ui
                            .checkbox(&mut squelch_on, "静噪")
                            .on_hover_text(format!(
                                "信号低于门限时切断音频输出，迟滞 3 dB · 快捷键 {}",
                                state.keymap.key_for(Action::ToggleSquelch).name()
                            ))
                            .changed()
                        {
                            radio.set_squelch_on(squelch_on);
                        }
                        if squelch_on && !snap.squelch_open {
                            ui.label(RichText::new("已静噪").color(AMBER));
                        }
                    });
                    let mut squelch_dbm = radio.squelch_dbm();
                    if ui
                        .add_enabled(
                            radio.squelch_on(),
                            egui::Slider::new(&mut squelch_dbm, SQUELCH_MIN_DBM..=SQUELCH_MAX_DBM)
                                .text("静噪门限 dBm")
                                .fixed_decimals(0),
                        )
                        .on_hover_text("门限越接近 0，越容易静噪；打开静噪后可拖动")
                        .changed()
                    {
                        radio.set_squelch_dbm(squelch_dbm);
                    }
                    ui.horizontal(|ui| {
                        let mut notch_on = radio.notch_on();
                        if ui
                            .checkbox(&mut notch_on, "陷波")
                            .on_hover_text(format!(
                                "音频陷波器 Q=30，消除载波啸叫 / 差拍 · 快捷键 {}",
                                state.keymap.key_for(Action::ToggleNotch).name()
                            ))
                            .changed()
                        {
                            radio.set_notch_on(notch_on);
                        }
                        let mut notch_hz = radio.notch_hz();
                        if ui
                            .add_enabled(
                                notch_on,
                                egui::Slider::new(&mut notch_hz, NOTCH_MIN_HZ..=NOTCH_MAX_HZ)
                                    .text("Hz")
                                    .fixed_decimals(0),
                            )
                            .on_hover_text("陷波中心频率（音频域 300–3500 Hz）")
                            .changed()
                        {
                            radio.set_notch_hz(notch_hz);
                        }
                    });

                    ui.add_space(8.0);
                    s_meter(ui, &snap, &mut state.s_peak);

                    ui.add_space(4.0);
                    let rms_db = 20.0 * snap.audio_rms.max(1e-6).log10();
                    ui.label(
                        RichText::new(format!("音频 {rms_db:>6.1} dBFS"))
                            .monospace()
                            .size(11.0)
                            .color(DIM),
                    );
                });
        });

    egui::Panel::bottom("status")
        .exact_size(24.0)
        .show(&mut viewport_ui, |ui| {
            ui.horizontal(|ui| {
                let key = |action: Action| state.keymap.key_for(action).name().to_string();
                let hint = format!(
                    "滚轮调谐 · {} 波段 {} 模式 {} 带宽 {} 识别 {} 世界 {} 设置 · {} ATT {} PRE {} 静噪 {} 陷波",
                    key(Action::CycleBand),
                    key(Action::CycleMode),
                    key(Action::CycleBandwidth),
                    key(Action::ToggleIdentify),
                    key(Action::ToggleWorld),
                    key(Action::ToggleSettings),
                    key(Action::CycleAtt),
                    key(Action::CyclePre),
                    key(Action::ToggleSquelch),
                    key(Action::ToggleNotch),
                );
                ui.label(RichText::new(hint).size(11.0).color(DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "FPS {fps:>2.0} · 块 {:.0}µs · 欠载 {} · 峰值 {:.2}",
                            snap.block_us, underruns, peak
                        ))
                        .monospace()
                        .size(10.0)
                        .color(DIM),
                    );
                });
            });
        });

    let show_room = state.show_room;
    let known = state.game.identified.clone();
    let interactive =
        !(state.show_identify || state.show_log || state.show_tasks || state.show_tutorial);
    let active = Game::active_station(&snap);
    let identified = active.is_some_and(|station| state.game.is_known(station.freq_hz));
    let qsl_pages = state.game.qsl_count().div_ceil(room::QSL_SLOTS).max(1);
    let qsl_page = state.qsl_page.min(qsl_pages - 1);
    let page_cards: Vec<QslCard> = state
        .game
        .qsl_cards
        .iter()
        .skip(qsl_page * room::QSL_SLOTS)
        .take(room::QSL_SLOTS)
        .cloned()
        .collect();
    let mut tasks = Vec::new();
    if let Some(task) = state.game.tasks.iter().find(|task| !task.done) {
        tasks.push(format!(
            "教程：{} {}/{}",
            task.title, task.progress, task.target
        ));
    }
    if let Some(goal) = state
        .game
        .unlock_goals()
        .into_iter()
        .find(|goal| !goal.done)
    {
        tasks.push(format!("{} {}/{}", goal.label, goal.progress, goal.target));
    }
    if state.game.pending_count() > 0 {
        tasks.push(format!("在途 QSL：{} 张", state.game.pending_count()));
    }
    tasks.push(format!(
        "已到货 QSL：{} · 点击书申请",
        state.game.qsl_count()
    ));
    let room_info = room::RoomInfo {
        date: state.game.date_label(),
        day: state.game.world_day(),
        page_cards,
        qsl_total: state.game.qsl_count(),
        qsl_page,
        qsl_pages,
        pending_count: state.game.pending_count(),
        level: state.game.level,
        freq_hz: radio.freq_hz(),
        station_name: if identified {
            active
                .map(|station| station.name.clone())
                .unwrap_or_default()
        } else {
            "未知信号".into()
        },
        identified,
        audio_enabled: state.game.audio_enabled(),
        tasks,
    };
    let room_texture = state.room_texture.clone();
    let mut room_action = room::RoomAction::default();
    let panadapter = &mut state.panadapter;
    egui::CentralPanel::default().show(&mut viewport_ui, |ui| {
        if show_room {
            let room_h = (ui.available_width() / 4.0).clamp(200.0, 340.0);
            room_action = room::show(ui, room_h, room_texture.as_ref(), &room_info);
            ui.add_space(4.0);
        }
        let remaining = ui.available_height();
        let spectrum_h = (remaining * 0.42).max(140.0);
        let waterfall_h = (remaining - spectrum_h - 8.0).max(100.0);
        panadapter.show(
            ui,
            &snap,
            &radio,
            spectrum_h,
            waterfall_h,
            &known,
            interactive,
        );
    });

    state.qsl_page = qsl_page;
    if room_action.toggle_audio {
        let enabled = !state.game.audio_enabled();
        state.game.set_audio_enabled(enabled);
        state.transient_message = if enabled {
            "接收机音频开".into()
        } else {
            "接收机音频关；猫叫与 UI 音效仍独立".into()
        };
    }
    if room_action.open_book {
        state.qsl_tab = QslType::Broadcast;
        state.selected_log_id = None;
        state.screen = Screen::QslApplication;
    }
    if room_action.open_tasks {
        state.screen = Screen::Tasks;
    }
    if room_action.cat {
        if let Some(sfx) = state.cat_sfx.as_mut() {
            sfx.play();
            state.transient_message = "喵～".into();
        } else {
            state.transient_message = "猫叫素材未加载".into();
        }
    }
    if room_action.prev_page {
        state.qsl_page = state.qsl_page.saturating_sub(1);
    }
    if room_action.next_page {
        state.qsl_page = (state.qsl_page + 1).min(qsl_pages.saturating_sub(1));
    }
    if let Some(card) = room_action.qsl_card {
        state.selected_qsl = Some(card);
        state.screen = Screen::QslDetail;
    }
    if state.screen != Screen::Playing {
        screens::draw(ctx, &mut state, &snap, &radio);
        return;
    }
    if !state.transient_message.is_empty() {
        egui::Area::new(egui::Id::new("playing-toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -26.0])
            .show(ctx, |ui| {
                let style = ui.style().clone();
                egui::Frame::popup(&style)
                    .fill(Color32::from_rgba_unmultiplied(18, 20, 24, 235))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&state.transient_message).color(AMBER));
                    });
            });
    }

    if state.show_identify {
        let mut open = state.show_identify;
        egui::Window::new("识别信号")
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(430.0)
            .resizable(false)
            .show(ctx, |ui| {
                if let Some(station) = Game::active_station(&snap).cloned() {
                    let known = state.game.is_known(station.freq_hz);
                    ui.monospace(format!(
                        "{:.1} kHz · {} · SNR {:.0} dB",
                        station.freq_hz as f32 / 1000.0,
                        station.mode.label(),
                        station.snr_db
                    ));
                    if known {
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "已识别：{} · {}",
                                station.name,
                                classify(&station).label()
                            ))
                            .color(GREEN),
                        );
                        ui.label(RichText::new(&station.program).size(10.0).color(DIM));
                        if state.game.hint && !station.facts.is_empty() {
                            let facts = station
                                .facts
                                .iter()
                                .map(|(key, value)| format!("{key}：{value}"))
                                .collect::<Vec<_>>()
                                .join(" · ");
                            ui.label(
                                RichText::new(format!("可抄收事实：{facts}"))
                                    .size(10.0)
                                    .color(DIM),
                            );
                            if let Some(quiz) =
                                crate::identify::quiz_from_facts(classify(&station), &station.facts)
                            {
                                ui.label(
                                    RichText::new(format!("抄收题：{}", quiz.prompt))
                                        .size(10.0)
                                        .color(AMBER),
                                );
                            }
                        }
                    } else {
                        ui.separator();
                        let clue = crate::identify::clue(&station.signal_type, station.jammed);
                        ui.label(format!("信号特征：{clue}"));
                        if station.jammed {
                            ui.label(RichText::new("检测到持续差拍/蜂鸣").color(RED));
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            for kind in SignalKind::ALL.into_iter().chain([SignalKind::Unknown]) {
                                if ui.button(kind.label()).clicked() {
                                    state.game.identify(&station, kind);
                                }
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "计分：难度 ×{:.2} · 提示 ×{:.2}",
                                state.game.difficulty.factor(),
                                if state.game.hint { 0.8 } else { 1.0 }
                            ))
                            .size(9.0)
                            .color(DIM),
                        );
                    }
                    ui.separator();
                    ui.label(
                        RichText::new(&state.game.last_message)
                            .size(10.0)
                            .color(AMBER),
                    );
                } else {
                    ui.label("当前没有可识别信号。先调准一个台站。");
                }
            });
        state.show_identify = open;
    }

    if state.show_log {
        let mut open = state.show_log;
        egui::Window::new("日志本")
            .open(&mut open)
            .default_pos([330.0, 70.0])
            .default_width(640.0)
            .default_height(520.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.monospace(format!("Lv{} · {} XP", state.game.level, state.game.xp));
                    ui.separator();
                    ui.monospace(format!("已识别 {} 台", state.game.identified.len()));
                    ui.separator();
                    ui.monospace(format!("日志 {} 条", state.game.log.len()));
                });
                ui.separator();
                if state.game.log.is_empty() {
                    ui.label(RichText::new("日志为空。按 I 识别一个信号。").color(DIM));
                } else {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for entry in state.game.log.iter().rev() {
                            let label = format!(
                                "{:>6.0} kHz  {:<3}  {:<8}  {}",
                                entry.freq_hz as f32 / 1000.0,
                                entry.mode.label(),
                                entry.kind.label(),
                                entry.name
                            );
                            if ui
                                .selectable_label(
                                    (radio.freq_hz() as i64 - entry.freq_hz as i64).abs() < 1,
                                    label,
                                )
                                .clicked()
                            {
                                radio.set_mode(entry.mode);
                                radio.set_freq_hz(entry.freq_hz);
                                let bandwidth = match entry.mode {
                                    Mode::Am => 6_000.0,
                                    Mode::Usb | Mode::Lsb => 2_400.0,
                                    Mode::Cw => 500.0,
                                    Mode::Fm => 8_000.0,
                                };
                                radio.set_bandwidth_hz(bandwidth);
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} · SNR {:.0} dB{}",
                                    entry.utc,
                                    entry.program,
                                    entry.snr_db,
                                    if entry.country.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {} {}", entry.country, entry.language)
                                    }
                                ))
                                .size(9.0)
                                .color(DIM),
                            );
                            ui.add_space(2.0);
                        }
                    });
                }
            });
        state.show_log = open;
    }

    if state.show_tasks {
        let mut open = state.show_tasks;
        egui::Window::new("委托与成长")
            .open(&mut open)
            .default_pos([330.0, 70.0])
            .default_width(520.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.monospace(format!("Lv{} · {} XP", state.game.level, state.game.xp));
                    ui.separator();
                    ui.monospace(format!("距下一级 {} XP", state.game.xp_to_next()));
                });
                ui.label(
                    RichText::new(format!(
                        "已解锁波段：{}",
                        BANDS
                            .iter()
                            .filter(|band| state.game.band_unlocked(band.name))
                            .map(|band| band.name)
                            .collect::<Vec<_>>()
                            .join(" / ")
                    ))
                    .size(10.0)
                    .color(DIM),
                );
                ui.separator();
                for task in &state.game.tasks {
                    let status = if task.done { "✓" } else { "…" };
                    ui.label(
                        RichText::new(format!(
                            "{status} {} · {}/{} · +{} XP",
                            task.title, task.progress, task.target, task.reward
                        ))
                        .color(if task.done { GREEN } else { AMBER }),
                    );
                    ui.label(RichText::new(task.detail).size(10.0).color(DIM));
                    ui.add(
                        egui::ProgressBar::new(task.progress as f32 / task.target.max(1) as f32)
                            .desired_width(460.0),
                    );
                    ui.add_space(3.0);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("难度");
                    for difficulty in Difficulty::all() {
                        if ui
                            .selectable_label(
                                state.game.difficulty == difficulty,
                                difficulty.label(),
                            )
                            .clicked()
                        {
                            state.game.set_difficulty(difficulty);
                        }
                    }
                });
                let mut hint = state.game.hint;
                if ui
                    .checkbox(&mut hint, "识别界面显示提示（得分 ×0.8）")
                    .changed()
                {
                    state.game.set_hint(hint);
                }
                if ui.button("重玩新手教程").clicked() {
                    state.game.tutorial_step = 0;
                    state.game.tutorial_done = false;
                    state.show_tutorial = true;
                    state.game.save();
                }
            });
        state.show_tasks = open;
    }

    if state.show_tutorial {
        let step = state.game.tutorial_step.min(4) as usize;
        let (title, text) = TUTORIAL[step];
        let mut open = state.show_tutorial;
        egui::Window::new("新手教程")
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(460.0)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading(format!("{}/5 · {title}", step + 1));
                ui.add_space(6.0);
                ui.label(text);
                ui.add_space(6.0);
                ui.label(
                    RichText::new("提示：I 识别 · L 日志 · T 委托 · W 世界 · G 设置")
                        .size(10.0)
                        .color(DIM),
                );
                ui.separator();
                ui.horizontal(|ui| {
                    if step < 4 {
                        if ui.button("下一步").clicked() {
                            state.game.advance_tutorial();
                            if state.game.tutorial_done {
                                state.show_tutorial = false;
                            }
                        }
                    } else if ui.button("开始收听").clicked() {
                        state.game.finish_tutorial();
                        state.show_tutorial = false;
                    }
                    if ui.button("跳过教程").clicked() {
                        state.game.finish_tutorial();
                        state.show_tutorial = false;
                    }
                });
            });
        if !open {
            state.show_tutorial = false;
        }
    }

    if state.show_world {
        let mut open = state.show_world;
        egui::Window::new("短波世界")
            .open(&mut open)
            .anchor(egui::Align2::RIGHT_TOP, [-16.0, 44.0])
            .default_width(620.0)
            .resizable(true)
            .show(ctx, |ui| {
                let world = &snap.world;
                ui.horizontal(|ui| {
                    ui.monospace(format!(
                        "UTC {:02}:{:02}",
                        world.utc_hhmm / 60,
                        world.utc_hhmm % 60
                    ));
                    ui.separator();
                    ui.monospace(format!("SFI {:.0}", world.sfi));
                    ui.monospace(format!("Kp {:.1}", world.kp));
                    ui.separator();
                    ui.label(format!("活动 {} 台", world.active_count));
                });
                ui.label(
                    RichText::new(format!(
                        "接收地 {} · 底噪 {:.1} dBFS/Hz · 点击台站直接调谐",
                        world.receiver, world.noise_dbfs
                    ))
                    .size(10.0)
                    .color(DIM),
                );
                ui.separator();
                let mut stations = snap.stations.clone();
                stations.retain(|station| station.on_air);
                stations.sort_by(|a, b| {
                    b.snr_db
                        .partial_cmp(&a.snr_db)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                egui::ScrollArea::vertical()
                    .max_height(430.0)
                    .show(ui, |ui| {
                        if stations.is_empty() {
                            ui.label(RichText::new("当前没有在播台站").color(DIM));
                        }
                        for station in stations {
                            let selected =
                                (radio.freq_hz() as i64 - station.freq_hz as i64).abs() < 1;
                            let known = state.game.is_known(station.freq_hz);
                            let band = band_for_freq(station.freq_hz);
                            let unlocked = band.is_some_and(|band| {
                                state.game.band_unlocked(band.name)
                                    && state.game.mode_unlocked(station.mode)
                            });
                            let name = if known {
                                station.name.clone()
                            } else {
                                "未知信号".to_string()
                            };
                            let label = format!(
                                "{:>6.0} kHz   {:>3.0} dB   {}{}",
                                station.freq_hz as f32 / 1000.0,
                                station.snr_db,
                                name,
                                if station.jammed { " · 受扰" } else { "" }
                            );
                            let label = RichText::new(label).color(if !unlocked {
                                Color32::from_rgb(120, 130, 140)
                            } else if station.jammed {
                                Color32::from_rgb(255, 150, 90)
                            } else {
                                Color32::from_rgb(220, 228, 215)
                            });
                            if unlocked {
                                if ui.selectable_label(selected, label).clicked() {
                                    let bandwidth = match station.mode {
                                        Mode::Am => 6_000.0,
                                        Mode::Usb | Mode::Lsb => 2_400.0,
                                        Mode::Cw => 500.0,
                                        Mode::Fm => 8_000.0,
                                    };
                                    radio.set_mode(station.mode);
                                    radio.set_bandwidth_hz(bandwidth);
                                    radio.set_freq_hz(station.freq_hz);
                                }
                            } else {
                                let requirement = band
                                    .map(|band| Game::band_required_qsl(band.name))
                                    .unwrap_or(0)
                                    .max(Game::mode_required_qsl(station.mode));
                                ui.label(
                                    RichText::new(format!(
                                        "{:>6.0} kHz   {:>3.0} dB   {name} · 需 {requirement} 张 QSL 解锁",
                                        station.freq_hz as f32 / 1000.0,
                                        station.snr_db
                                    ))
                                    .size(9.0),
                                );
                            }
                            let meta = if !unlocked {
                                format!("{} 模式 · 尚未解锁", station.mode.label())
                            } else if !known {
                                format!(
                                    "{} 模式 · SNR {:.0} dB · 按 I 识别",
                                    station.mode.label(),
                                    station.snr_db
                                )
                            } else if station.jammed {
                                format!("受干扰 · {}", station.name)
                            } else if station.language.is_empty() {
                                format!("本地测试台 · {}", station.program)
                            } else {
                                format!(
                                    "{} · {} · {} · {:.0} kW · {:.0} km · {} · {}",
                                    station.language,
                                    station.country,
                                    station.city,
                                    station.power_kw,
                                    station.distance_km,
                                    station.schedule,
                                    station.program
                                )
                            };
                            ui.label(RichText::new(meta).size(9.0).color(DIM));
                            ui.add_space(2.0);
                        }
                    });
                ui.separator();
                ui.label(
                    RichText::new(
                        "频率/时间参考 HFCC B26 与 freebird-sdr 实测；台名与节目为虚构测试内容。",
                    )
                    .size(9.0)
                    .color(DIM),
                );
            });
        state.show_world = open;
    }

    if state.show_settings {
        let mut open = state.show_settings;
        egui::Window::new("设置")
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(360.0)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("显示");
                ui.checkbox(&mut state.show_room, "2D 房间");
                ui.checkbox(&mut state.auto_range, "频谱自动量程");
                ui.checkbox(&mut state.high_contrast, "高对比主题");
                ui.horizontal(|ui| {
                    ui.label("瀑布速度");
                    for rows in [10u32, 20, 30, 60] {
                        let ms = 1000 / rows;
                        if ui
                            .selectable_label(state.waterfall_ms == ms, format!("{rows}/s"))
                            .clicked()
                        {
                            state.waterfall_ms = ms;
                        }
                    }
                });
                ui.add(
                    egui::Slider::new(&mut state.contrast, 0.5..=2.0)
                        .text("瀑布对比度")
                        .fixed_decimals(1),
                );
                ui.horizontal(|ui| {
                    ui.label("界面缩放");
                    for scale in [0.8f32, 1.0, 1.25, 1.5] {
                        if ui
                            .selectable_label(
                                (state.ui_scale - scale).abs() < 0.01,
                                format!("{:.0}%", scale * 100.0),
                            )
                            .clicked()
                        {
                            state.ui_scale = scale;
                        }
                    }
                });
                let mut paused = state.panadapter.paused;
                if ui.checkbox(&mut paused, "暂停瀑布").changed() {
                    state.panadapter.paused = paused;
                }
                ui.separator();
                ui.heading("音频");
                ui.monospace(format!(
                    "{audio_device} · {audio_rate} Hz · {audio_channels}ch"
                ));
                ui.monospace(format!("欠载 {underruns} · 峰值 {peak:.2}"));
                ui.separator();
                ui.heading("快捷键");
                let key = |action: Action| state.keymap.key_for(action).name().to_string();
                ui.monospace(format!(
                    "{} 波段  {} 模式  {} 带宽  {} AGC  {} ATT  {} PRE",
                    key(Action::CycleBand),
                    key(Action::CycleMode),
                    key(Action::CycleBandwidth),
                    key(Action::CycleAgc),
                    key(Action::CycleAtt),
                    key(Action::CyclePre),
                ));
                ui.monospace(format!(
                    "{} 静噪  {} 陷波  {} 识别  {} 日志  {} 委托",
                    key(Action::ToggleSquelch),
                    key(Action::ToggleNotch),
                    key(Action::ToggleIdentify),
                    key(Action::ToggleLog),
                    key(Action::ToggleTasks),
                ));
                ui.monospace(format!(
                    "{} 世界  {} 设置  {} 暂停  {} 自动量程  {} 房间  {} 性能",
                    key(Action::ToggleWorld),
                    key(Action::ToggleSettings),
                    key(Action::TogglePauseWaterfall),
                    key(Action::ToggleAutoRange),
                    key(Action::ToggleRoom),
                    key(Action::TogglePerf),
                ));
                ui.monospace(format!(
                    "{} / {} 步进  {} / {} 快速步进  {} / {} 改步进",
                    key(Action::StepDown),
                    key(Action::StepUp),
                    key(Action::FastStepDown),
                    key(Action::FastStepUp),
                    key(Action::StepSizeDown),
                    key(Action::StepSizeUp),
                ));
                ui.label(
                    RichText::new(format!(
                        "在 设置（{}）页可重绑全部快捷键，Esc 取消改键。",
                        key(Action::ToggleSettings)
                    ))
                    .size(10.0)
                    .color(DIM),
                );
            });
        state.show_settings = open;
    }

    if state.show_perf {
        let mut open = true;
        egui::Window::new("性能 / 调试")
            .open(&mut open)
            .default_size([340.0, 260.0])
            .show(ctx, |ui| {
                ui.monospace(format!("FPS       {fps:.0}"));
                ui.monospace(format!("IQ        {} Hz", snap.iq_rate));
                ui.monospace(format!("输出      {} Hz", snap.out_rate));
                ui.monospace(format!("块耗时    {:.0} µs", snap.block_us));
                ui.monospace(format!("FFT       {:.0} µs", snap.fft_us));
                ui.monospace(format!("帧        {}", snap.frames));
                ui.monospace(format!("欠载      {underruns}"));
                ui.monospace(format!(
                    "S 表      S{:.1} ({:.1} dBm)",
                    snap.s_units, snap.s_dbm
                ));
                ui.monospace(format!("通道功率  {:.4}", snap.channel_power));
                ui.monospace(format!("底噪      {:.1} dB", snap.noise_floor_db));
                ui.monospace(format!("AGC       增益 {:.2}", snap.agc_gain));
                ui.monospace(format!(
                    "运行      {:.0} s",
                    state.started.elapsed().as_secs_f32()
                ));
                ui.separator();
                let mut tone = radio.debug_tone();
                if ui.checkbox(&mut tone, "测试信号（6.0315 MHz）").changed() {
                    radio.set_debug_tone(tone);
                }
                if ui
                    .button(format!("时标 x{}（点击切换）", radio.time_scale()))
                    .clicked()
                {
                    radio.cycle_time_scale();
                }
                ui.label(
                    RichText::new("调试信号用于验证调谐/解调链路；正式版移除或隐藏。")
                        .size(10.0)
                        .color(DIM),
                );
            });
        state.show_perf = open;
    }
}

fn program_kind_label(kind: &str) -> &'static str {
    match kind {
        "music" => "音乐",
        "news" => "新闻",
        "talk" => "谈话",
        "tones" => "间隔信号",
        _ => "节目",
    }
}

fn clock_strings() -> (String, String) {
    let format = format_description!("[hour]:[minute]:[second]");
    let utc = OffsetDateTime::now_utc();
    let local = OffsetDateTime::now_local().unwrap_or(utc);
    (
        utc.format(format)
            .unwrap_or_else(|_| "--:--:--".to_string()),
        local
            .format(format)
            .unwrap_or_else(|_| "--:--:--".to_string()),
    )
}
/// Run the actions whose keys were pressed this frame according to the
/// (rebindable) keymap.
fn apply_keys(pressed: &[Action], shift: bool, state: &mut UiState, radio: &RadioState) {
    for &action in pressed {
        match action {
            Action::StepDown => radio.nudge_freq(-1),
            Action::StepUp => radio.nudge_freq(1),
            Action::FastStepUp => radio.nudge_freq(10),
            Action::FastStepDown => radio.nudge_freq(-10),
            Action::CycleBand => {
                let current = band_for_freq(radio.freq_hz()).map(|b| b.name);
                let bands: Vec<_> = BANDS
                    .iter()
                    .filter(|band| state.game.band_unlocked(band.name))
                    .collect();
                let index = bands
                    .iter()
                    .position(|band| Some(band.name) == current)
                    .unwrap_or(0);
                let next = if shift {
                    (index + bands.len() - 1) % bands.len()
                } else {
                    (index + 1) % bands.len()
                };
                radio.set_freq_hz(bands[next].default_hz);
            }
            Action::CycleMode => {
                let modes: Vec<Mode> = Mode::ALL
                    .iter()
                    .copied()
                    .filter(|mode| state.game.mode_unlocked(*mode))
                    .collect();
                let index = modes
                    .iter()
                    .position(|mode| *mode == radio.mode())
                    .unwrap_or(0);
                radio.set_mode(modes[(index + 1) % modes.len()]);
            }
            Action::CycleBandwidth => radio.cycle_bandwidth(),
            Action::CycleAgc => radio.cycle_agc(),
            Action::VolumeUp => radio.set_volume((radio.volume() + 0.05).min(1.0)),
            Action::VolumeDown => radio.set_volume((radio.volume() - 0.05).max(0.0)),
            Action::StepSizeDown | Action::StepSizeUp => {
                let delta = if action == Action::StepSizeDown {
                    -1
                } else {
                    1
                };
                let current = STEPS_HZ
                    .iter()
                    .position(|&step| step == radio.step_hz())
                    .unwrap_or(0);
                let next = (current as isize + delta).rem_euclid(STEPS_HZ.len() as isize) as usize;
                radio.set_step_hz(STEPS_HZ[next]);
            }
            Action::TogglePerf => state.show_perf = !state.show_perf,
            Action::ToggleRoom => state.show_room = !state.show_room,
            Action::ToggleWorld => state.screen = Screen::World,
            Action::ToggleSettings => {
                state.settings_return = Screen::Playing;
                state.screen = Screen::Settings;
            }
            Action::ToggleIdentify => state.screen = Screen::Identify,
            Action::ToggleLog => state.screen = Screen::Log,
            Action::ToggleTasks => state.screen = Screen::Tasks,
            Action::TogglePauseWaterfall => state.panadapter.paused = !state.panadapter.paused,
            Action::ToggleAutoRange => state.auto_range = !state.auto_range,
            Action::CycleAtt => radio.cycle_att(),
            Action::CyclePre => radio.cycle_pre(),
            Action::ToggleSquelch => radio.toggle_squelch(),
            Action::ToggleNotch => radio.toggle_notch(),
        }
    }
}

fn s_label(units: f32) -> String {
    if units <= 9.0 {
        format!("S{units:.0}")
    } else {
        format!("S9+{:.0}dB", (units - 9.0) * 6.0)
    }
}

fn s_meter(ui: &mut egui::Ui, snap: &Snapshot, peak: &mut PeakHold) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, Color32::from_rgb(8, 12, 16));

    let units = snap.s_units.clamp(0.0, 19.0);
    if units >= peak.units {
        peak.units = units;
        peak.at = Instant::now();
    } else if peak.at.elapsed().as_secs_f32() > 1.5 {
        peak.units = (peak.units - 0.02).max(units);
    }

    let bar_top = rect.top() + 16.0;
    let bar_bottom = bar_top + 13.0;
    let bar_width = rect.width() - 8.0;
    let fill = (units / 19.0).clamp(0.0, 1.0);
    let color = if units > 15.0 {
        Color32::from_rgb(240, 90, 70)
    } else if units > 9.0 {
        Color32::from_rgb(240, 200, 80)
    } else {
        Color32::from_rgb(80, 210, 150)
    };
    painter.rect_filled(
        egui::Rect::from_min_max(
            pos2(rect.left() + 4.0, bar_top),
            pos2(rect.left() + 4.0 + bar_width, bar_bottom),
        ),
        1.0,
        Color32::from_rgb(18, 26, 30),
    );
    painter.rect_filled(
        egui::Rect::from_min_max(
            pos2(rect.left() + 4.0, bar_top),
            pos2(rect.left() + 4.0 + bar_width * fill, bar_bottom),
        ),
        1.0,
        color,
    );

    for (unit, label) in [
        (1.0, "S1"),
        (3.0, "S3"),
        (5.0, "S5"),
        (7.0, "S7"),
        (9.0, "S9"),
        (12.333, "+20"),
        (15.667, "+40"),
        (19.0, "+60"),
    ] {
        let x = rect.left() + 4.0 + bar_width * unit / 19.0;
        painter.line_segment(
            [pos2(x, bar_top), pos2(x, bar_bottom)],
            Stroke::new(1.0, Color32::from_rgb(8, 14, 16)),
        );
        let (label_x, align) = if unit >= 19.0 {
            (rect.right() - 2.0, Align2::RIGHT_TOP)
        } else {
            (x, Align2::CENTER_TOP)
        };
        painter.text(
            pos2(label_x, bar_bottom + 2.0),
            align,
            label,
            FontId::monospace(8.0),
            Color32::from_rgb(110, 125, 120),
        );
    }

    let peak_x = rect.left() + 4.0 + bar_width * (peak.units / 19.0).clamp(0.0, 1.0);
    painter.line_segment(
        [pos2(peak_x, bar_top - 2.0), pos2(peak_x, bar_bottom + 1.0)],
        Stroke::new(1.0, Color32::from_rgb(255, 235, 170)),
    );

    let label = s_label(units);
    painter.text(
        pos2(rect.left() + 4.0, rect.top() + 1.0),
        Align2::LEFT_TOP,
        format!("{label}   {:.0} dBm", snap.s_dbm),
        FontId::monospace(10.0),
        Color32::from_rgb(220, 230, 215),
    );
    painter.text(
        pos2(rect.right() - 4.0, rect.top() + 1.0),
        Align2::RIGHT_TOP,
        format!("峰值 {}", s_label(peak.units)),
        FontId::monospace(8.0),
        Color32::from_rgb(140, 150, 135),
    );
}

fn apply_style(ctx: &egui::Context, high_contrast: bool) {
    let mut visuals = egui::Visuals::dark();
    if high_contrast {
        visuals.panel_fill = Color32::from_rgb(0, 0, 0);
        visuals.window_fill = Color32::from_rgb(4, 6, 8);
        visuals.extreme_bg_color = Color32::from_rgb(0, 0, 0);
        visuals.override_text_color = Some(Color32::from_rgb(255, 255, 245));
    } else {
        visuals.panel_fill = Color32::from_rgb(9, 13, 19);
        visuals.window_fill = Color32::from_rgb(14, 19, 26);
        visuals.extreme_bg_color = Color32::from_rgb(6, 10, 16);
        visuals.override_text_color = Some(Color32::from_rgb(214, 220, 210));
    }
    visuals.selection.bg_fill = Color32::from_rgb(150, 100, 20);
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(6.0, 4.0);
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, FontId::monospace(12.0));
    });
}
