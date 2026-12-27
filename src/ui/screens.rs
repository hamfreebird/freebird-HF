//! Embedded M6.5 pages. Every page draws inside the single game viewport;
//! no page creates a separate OS or egui window.

use std::fs;
use std::path::Path;

use bevy_egui::egui;
use egui::{Align, Color32, FontId, Layout, RichText, Stroke, pos2, vec2};

use crate::dsp::Snapshot;
use crate::game::{self, ApplicationStatus, Game, QslType};
use crate::keymap::Action;
use crate::radio::RadioState;

use super::{AMBER, DIM, GREEN, UiState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    MainMenu,
    Playing,
    Pause,
    Settings,
    World,
    QslApplication,
    QslDetail,
    LoadGame,
    SaveGame,
    Log,
    Tasks,
    Identify,
}

pub fn draw(ctx: &egui::Context, state: &mut UiState, snap: &Snapshot, radio: &RadioState) {
    match state.screen {
        Screen::MainMenu => main_menu(ctx, state),
        Screen::Pause => pause_menu(ctx, state),
        Screen::Settings => settings(ctx, state, radio),
        Screen::World => world(ctx, state, snap),
        Screen::QslApplication => qsl_application(ctx, state, radio),
        Screen::QslDetail => qsl_detail(ctx, state, radio),
        Screen::LoadGame => load_game(ctx, state),
        Screen::SaveGame => save_game(ctx, state),
        Screen::Log => logbook(ctx, state, radio),
        Screen::Tasks => tasks(ctx, state),
        Screen::Identify => identify(ctx, state, radio),
        Screen::Playing => {}
    }
}

fn root_ui(ctx: &egui::Context) -> egui::Ui {
    egui::Ui::new(
        ctx.clone(),
        egui::Id::new("freebird_page"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    )
}

fn page_frame(
    ctx: &egui::Context,
    title: &str,
    subtitle: &str,
    back_label: &str,
    back: impl FnOnce(&mut UiState),
    state: &mut UiState,
    body: impl FnOnce(&mut egui::Ui, &mut UiState),
) {
    let mut root = root_ui(ctx);
    egui::CentralPanel::default().show(&mut root, |ui| {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button(back_label).clicked() {
                back(state);
            }
            ui.add_space(8.0);
            ui.heading(title);
            ui.label(RichText::new(subtitle).size(11.0).color(DIM));
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                body(ui, state);
            });
    });
}

fn main_menu(ctx: &egui::Context, state: &mut UiState) {
    let has_save = game::default_save_path().exists();
    let mut root = root_ui(ctx);
    egui::CentralPanel::default().show(&mut root, |ui| {
        let rect = ui.available_rect_before_wrap();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(10, 12, 15));
        let mid = rect.center().x;
        let icon = pos2(mid - 150.0, rect.top() + 95.0);
        draw_antenna_icon(&painter, icon);
        painter.text(
            pos2(icon.x + 100.0, icon.y - 22.0),
            egui::Align2::LEFT_CENTER,
            "FREEBIRD HF",
            FontId::proportional(38.0),
            AMBER,
        );
        painter.text(
            pos2(icon.x + 102.0, icon.y + 18.0),
            egui::Align2::LEFT_CENTER,
            "短波 SDR 监听游戏 · 架空世界",
            FontId::proportional(13.0),
            DIM,
        );
        painter.line_segment(
            [
                pos2(mid - 290.0, icon.y + 60.0),
                pos2(mid + 290.0, icon.y + 60.0),
            ],
            Stroke::new(1.0, Color32::from_rgb(75, 63, 46)),
        );

        ui.add_space(250.0);
        ui.vertical_centered(|ui| {
            if menu_button(ui, "开始游戏", true) {
                state.start_new_game();
            }
            if menu_button(ui, "继续游戏", has_save) {
                state.load_game_from(&game::default_save_path());
            }
            if menu_button(ui, "读取存档", true) {
                state.load_return = Screen::MainMenu;
                state.screen = Screen::LoadGame;
            }
            if menu_button(ui, "设置", true) {
                state.settings_return = Screen::MainMenu;
                state.screen = Screen::Settings;
            }
            if menu_button(ui, "退出游戏", true) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if !has_save {
                ui.add_space(8.0);
                ui.label(
                    RichText::new("暂无存档；开始游戏后会自动创建自动存档。")
                        .size(10.0)
                        .color(DIM),
                );
            }
        });
        painter.text(
            pos2(rect.right() - 12.0, rect.bottom() - 8.0),
            egui::Align2::RIGHT_BOTTOM,
            "M6.5 · 单窗口 · 中文",
            FontId::monospace(9.0),
            Color32::from_rgb(90, 84, 72),
        );
    });
}

fn menu_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).size(17.0)).min_size(vec2(250.0, 38.0)),
    )
    .clicked()
}

fn draw_antenna_icon(painter: &egui::Painter, c: egui::Pos2) {
    let ink = Color32::from_rgb(190, 165, 110);
    let circuit = Color32::from_rgb(92, 78, 58);
    // Antenna mast and elements.
    painter.line_segment(
        [pos2(c.x, c.y + 55.0), pos2(c.x, c.y - 42.0)],
        Stroke::new(2.0, ink),
    );
    painter.line_segment(
        [pos2(c.x, c.y - 42.0), pos2(c.x - 54.0, c.y - 5.0)],
        Stroke::new(1.5, ink),
    );
    painter.line_segment(
        [pos2(c.x, c.y - 42.0), pos2(c.x + 54.0, c.y - 5.0)],
        Stroke::new(1.5, ink),
    );
    for i in 0..5 {
        let y = c.y - 32.0 + i as f32 * 11.0;
        let half = 42.0 + i as f32 * 7.0;
        painter.line_segment(
            [pos2(c.x - half, y), pos2(c.x + half, y)],
            Stroke::new(1.0, circuit),
        );
    }
    // Circuit traces.
    for (dx, dy) in [(-80.0, 30.0), (80.0, 30.0), (-70.0, 65.0), (70.0, 65.0)] {
        painter.line_segment(
            [pos2(c.x + dx, c.y + dy), pos2(c.x + dx * 0.65, c.y + dy)],
            Stroke::new(1.0, circuit),
        );
        painter.circle_filled(pos2(c.x + dx * 0.65, c.y + dy), 2.5, circuit);
    }
    painter.circle_filled(pos2(c.x, c.y + 55.0), 3.0, AMBER);
}

fn pause_menu(ctx: &egui::Context, state: &mut UiState) {
    let mut root = root_ui(ctx);
    egui::CentralPanel::default().show(&mut root, |ui| {
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.add_space(250.0);
            ui.heading(RichText::new("暂停").size(34.0).color(AMBER));
            ui.add_space(18.0);
            if menu_button(ui, "继续游戏", true) {
                state.resume_from_pause();
            }
            if menu_button(ui, "创建存档", true) {
                state.save_return = Screen::Pause;
                state.screen = Screen::SaveGame;
            }
            if menu_button(ui, "读取存档", true) {
                state.load_return = Screen::Pause;
                state.screen = Screen::LoadGame;
            }
            if menu_button(ui, "设置", true) {
                state.settings_return = Screen::Pause;
                state.screen = Screen::Settings;
            }
            if menu_button(ui, "退出到主菜单", true) {
                state.enter_main_menu();
            }
            ui.add_space(12.0);
            ui.label(
                RichText::new("暂停期间：接收机静音，原始 IQ 流停止，邮路计时冻结。")
                    .size(10.0)
                    .color(DIM),
            );
        });
    });
}

fn is_modifier_key(key: egui::Key) -> bool {
    matches!(
        key,
        egui::Key::ShiftLeft
            | egui::Key::ShiftRight
            | egui::Key::ControlLeft
            | egui::Key::ControlRight
            | egui::Key::AltLeft
            | egui::Key::AltRight
            | egui::Key::SuperLeft
            | egui::Key::SuperRight
    )
}

/// While the settings page is waiting for a new key for `keymap_listening`,
/// consume the next non-modifier key press and rebind it (Esc cancels).
fn capture_keymap_key(ctx: &egui::Context, state: &mut UiState) {
    let Some(action) = state.keymap_listening else {
        return;
    };
    let pressed = ctx.input(|i| {
        i.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } => Some(*key),
            _ => None,
        })
    });
    if let Some(key) = pressed {
        if key == egui::Key::Escape {
            state.keymap_listening = None;
        } else if !is_modifier_key(key) {
            state.keymap.rebind(action, key);
            state.keymap.save_default();
            state.keymap_listening = None;
        }
    }
}

fn settings(ctx: &egui::Context, state: &mut UiState, radio: &RadioState) {
    let back = state.settings_return;
    page_frame(
        ctx,
        "设置",
        "全部嵌入当前窗口",
        "返回",
        move |state| state.screen = back,
        state,
        |ui, state| {
            capture_keymap_key(ui.ctx(), state);
            ui.heading("音频");
            let mut audio_on = state.game.audio_enabled();
            if ui.checkbox(&mut audio_on, "接收机音频输出").changed() {
                state.game.set_audio_enabled(audio_on);
            }
            ui.label(
                RichText::new(if state.audio.is_muted() {
                    "当前输出：静音（暂停或总开关关闭）"
                } else {
                    "当前输出：开"
                })
                .size(10.0)
                .color(DIM),
            );
            let mut volume = radio.volume();
            if ui
                .add(egui::Slider::new(&mut volume, 0.0..=1.0).text("音量"))
                .changed()
            {
                radio.set_volume(volume);
            }
            ui.label(
                RichText::new("猫叫/UI 音效不受接收机开关影响，使用独立音效通道。")
                    .size(10.0)
                    .color(DIM),
            );
            ui.separator();
            ui.heading("画面");
            let mut show_room = state.show_room;
            if ui.checkbox(&mut show_room, "显示房间画面（V）").changed() {
                state.show_room = show_room;
            }
            let mut high_contrast = state.high_contrast;
            if ui.checkbox(&mut high_contrast, "高对比").changed() {
                state.high_contrast = high_contrast;
            }
            ui.add(egui::Slider::new(&mut state.ui_scale, 0.8..=1.4).text("UI 缩放"));
            ui.separator();
            ui.heading("游戏");
            ui.horizontal(|ui| {
                ui.label("难度");
                for difficulty in crate::game::Difficulty::all() {
                    if ui
                        .selectable_label(state.game.difficulty == difficulty, difficulty.label())
                        .clicked()
                    {
                        state.game.set_difficulty(difficulty);
                    }
                }
            });
            let mut hint = state.game.hint;
            if ui.checkbox(&mut hint, "识别提示（得分 ×0.8）").changed() {
                state.game.set_hint(hint);
            }
            ui.label(
                RichText::new(format!(
                    "当前 QSL：{} 张 · 在途 {} 张 · 等级（称号）Lv{}",
                    state.game.qsl_count(),
                    state.game.pending_count(),
                    state.game.level
                ))
                .size(10.0)
                .color(DIM),
            );
            ui.separator();
            ui.heading("快捷键");
            ui.label(
                RichText::new(
                    "点击按键后按下新按键；与其它动作冲突时自动互换；Esc 取消。修改即时生效并保存到存档目录 keymap.conf。",
                )
                .size(10.0)
                .color(DIM),
            );
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .id_salt("keymap-list")
                .show(ui, |ui| {
                    egui::Grid::new("keymap-grid")
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .striped(true)
                        .show(ui, |ui| {
                            for action in Action::ALL {
                                ui.label(action.label());
                                let listening = state.keymap_listening == Some(action);
                                let label = if listening {
                                    "按下新键…（Esc 取消）".to_string()
                                } else {
                                    format!("{} · 改键", state.keymap.key_for(action).name())
                                };
                                if ui.selectable_label(listening, label).clicked() {
                                    state.keymap_listening =
                                        if listening { None } else { Some(action) };
                                }
                                ui.end_row();
                            }
                        });
                });
            ui.horizontal(|ui| {
                if ui.button("恢复默认快捷键").clicked() {
                    state.keymap.reset();
                    state.keymap_listening = None;
                    state.keymap.save_default();
                }
                ui.label(
                    RichText::new("保存在存档目录 keymap.conf")
                        .size(9.0)
                        .color(DIM),
                );
            });
        },
    );
}

fn world(ctx: &egui::Context, state: &mut UiState, snap: &Snapshot) {
    page_frame(
        ctx,
        "短波世界",
        "31 天日程 · 今日 authored 节目 · 每波段 24h 事件",
        "返回",
        |state| state.screen = Screen::Playing,
        state,
        |ui, _state| {
            let world = &snap.world;
            ui.horizontal(|ui| {
                ui.heading(RichText::new(&world.date).size(22.0).color(AMBER));
                ui.monospace(format!("第 {}/31 天", world.day));
                ui.separator();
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
                    "接收地 {} · 底噪 {:.1} dBFS/Hz · 日期随 UTC 午夜推进，暂停冻结",
                    world.receiver, world.noise_dbfs
                ))
                .size(10.0)
                .color(DIM),
            );
            ui.separator();
            ui.heading("今日 authored 节目（P3 · written）");
            if world.todays_authored.is_empty() {
                ui.label(
                    RichText::new("今天没有已写的 authored 节目；填充台照常播出。").color(DIM),
                );
            } else {
                for line in &world.todays_authored {
                    ui.monospace(RichText::new(line).color(AMBER));
                }
            }
            ui.separator();
            ui.heading("每波段 24h 事件");
            ui.horizontal_wrapped(|ui| {
                for (band, count) in &world.band_counts {
                    let color = if *count >= 240 { GREEN } else { AMBER };
                    ui.monospace(format!("{band} {count}"));
                    ui.label(RichText::new("·").color(color));
                }
            });
            ui.label(
                RichText::new(
                    "目标：每波段 24h ≥ 240 个全架空台/通联；P3 authored 只加载 written。",
                )
                .size(9.0)
                .color(DIM),
            );
            ui.separator();
            ui.heading("当前活跃信号（按 SNR）");
            let mut stations = snap.stations.clone();
            stations.retain(|station| station.on_air);
            stations.sort_by(|a, b| {
                b.snr_db
                    .partial_cmp(&a.snr_db)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for station in stations.iter().take(16) {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{:>6.1} kHz", station.freq_hz as f32 / 1000.0));
                    ui.label(RichText::new(&station.name).color(if station.jammed {
                        Color32::from_rgb(255, 150, 90)
                    } else {
                        Color32::from_rgb(210, 220, 205)
                    }));
                    ui.monospace(format!(
                        "{:.0} dB · {}",
                        station.snr_db,
                        station.mode.label()
                    ));
                });
                ui.label(
                    RichText::new(format!(
                        "{} · {} · {} · {}",
                        station.date, station.schedule, station.country, station.program
                    ))
                    .size(9.0)
                    .color(DIM),
                );
            }
            if stations.len() > 16 {
                ui.label(
                    RichText::new(format!(
                        "仅显示 SNR 前 16 个；当前活跃 {} 个，完整日程按波段生成。",
                        stations.len()
                    ))
                    .size(9.0)
                    .color(DIM),
                );
            }
        },
    );
}

fn qsl_application(ctx: &egui::Context, state: &mut UiState, _radio: &RadioState) {
    page_frame(
        ctx,
        "QSL 申请",
        "选择日志，填写收听报告；审核有概率，到货才进墙",
        "返回",
        |state| state.screen = Screen::Playing,
        state,
        |ui, state| {
            ui.horizontal(|ui| {
                for kind in [QslType::Broadcast, QslType::Qso] {
                    if ui
                        .selectable_label(state.qsl_tab == kind, kind.label())
                        .clicked()
                    {
                        state.qsl_tab = kind;
                        state.selected_log_id = None;
                    }
                }
                ui.separator();
                ui.label(RichText::new(format!("已到货 {}", state.game.qsl_count())).color(GREEN));
                ui.label(
                    RichText::new(format!("在途 {}", state.game.pending_count())).color(AMBER),
                );
            });
            ui.separator();
            let logs: Vec<crate::game::LogEntry> = state
                .game
                .eligible_logs(state.qsl_tab)
                .into_iter()
                .cloned()
                .collect();
            if state.selected_log_id.is_none() {
                state.selected_log_id = logs.first().map(|entry| entry.id);
            }
            let selected = state
                .selected_log_id
                .and_then(|id| state.game.log.iter().find(|entry| entry.id == id).cloned());
            ui.columns(2, |columns| {
                columns[0].heading("可申请日志");
                columns[0].label(
                    RichText::new("识别后的广播 / 通联 / CW；已发卡或在途的不会重复出现。")
                        .size(9.0)
                        .color(DIM),
                );
                if logs.is_empty() {
                    columns[0].label(
                        RichText::new("没有可申请的日志。先识别一个对应类型的信号。").color(DIM),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("qsl-log-list")
                        .max_height(330.0)
                        .show(&mut columns[0], |ui| {
                            for entry in &logs {
                                let selected = state.selected_log_id == Some(entry.id);
                                let label = format!(
                                    "{:>6.1} kHz  {}  {}",
                                    entry.freq_hz as f32 / 1000.0,
                                    entry.mode.label(),
                                    entry.name
                                );
                                if ui.selectable_label(selected, label).clicked() {
                                    state.selected_log_id = Some(entry.id);
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · {} · SNR {:.0} dB · #{}",
                                        entry.date,
                                        entry.utc,
                                        entry.program,
                                        entry.snr_db,
                                        entry.id
                                    ))
                                    .size(9.0)
                                    .color(DIM),
                                );
                            }
                        });
                }
                columns[1].heading("申请表 · 正面预览");
                if let Some(entry) = selected {
                    let style = columns[1].style().clone();
                    egui::Frame::group(&style)
                        .fill(Color32::from_rgb(222, 211, 187))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(105, 82, 58)))
                        .inner_margin(egui::Margin::same(14))
                        .show(&mut columns[1], |ui| {
                            ui.label(
                                RichText::new("FREEBIRD HF · QSL SERVICE")
                                    .monospace()
                                    .size(8.0)
                                    .color(Color32::from_rgb(115, 90, 62)),
                            );
                            ui.heading(
                                RichText::new(&entry.name)
                                    .size(20.0)
                                    .color(Color32::from_rgb(52, 42, 32)),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{:.1} kHz · {} · {}",
                                    entry.freq_hz as f32 / 1000.0,
                                    entry.mode.label(),
                                    entry.kind.label()
                                ))
                                .monospace()
                                .color(QSL_INK),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} · {}",
                                    entry.date, entry.utc, entry.program
                                ))
                                .color(QSL_INK),
                            );
                            ui.add_space(3.0);
                            egui::Grid::new("qsl-report-fields")
                                .num_columns(2)
                                .spacing([14.0, 5.0])
                                .show(ui, |ui| {
                                    field_label(ui, "收听报告");
                                    qsl_value(
                                        ui,
                                        if entry.kind == crate::game::SignalKind::Broadcast {
                                            "SINPO 44444"
                                        } else {
                                            "RST 59"
                                        },
                                    );
                                    ui.end_row();
                                    field_label(ui, "QSL 路由");
                                    qsl_value(ui, "雾湾邮政 101 信箱");
                                    ui.end_row();
                                    field_label(ui, "备注");
                                    qsl_value(ui, "Please QSL via bureau · 73");
                                    ui.end_row();
                                });
                            ui.separator();
                            if let Some(probability) =
                                state.game.preview_probability(entry.id, state.qsl_tab)
                            {
                                ui.label(
                                    RichText::new(format!("预计审核通过率 {:.0}%", probability))
                                        .size(10.0)
                                        .color(QSL_INK),
                                );
                                ui.add(
                                    egui::ProgressBar::new(probability / 100.0)
                                        .desired_width(260.0)
                                        .fill(Color32::from_rgb(126, 136, 82))
                                        .show_percentage(),
                                );
                            }
                            ui.add_space(4.0);
                            if ui.button("提交 QSL 申请").clicked() {
                                let outcome = state.game.submit_qsl(entry.id, state.qsl_tab);
                                let delay = outcome
                                    .delay_secs
                                    .map(|secs| format!("，约 {:.0} 分钟后到货", secs / 60.0))
                                    .unwrap_or_default();
                                state.transient_message = format!(
                                    "{}（审核概率 {:.0}%）{}",
                                    outcome.message, outcome.probability, delay
                                );
                                if outcome.status == ApplicationStatus::Approved {
                                    state.selected_log_id = None;
                                }
                                state.game.save();
                            }
                        });
                } else {
                    columns[1].label(RichText::new("先从左侧选择一条日志。").color(DIM));
                }
            });
            if !state.transient_message.is_empty() {
                ui.separator();
                ui.label(RichText::new(&state.transient_message).color(AMBER));
            }
            ui.separator();
            ui.heading("在途 QSL");
            if state.game.pending_qsl.is_empty() {
                ui.label(RichText::new("暂无在途 QSL。").size(10.0).color(DIM));
            } else {
                for pending in &state.game.pending_qsl {
                    let remaining = (pending.deliver_at_secs - state.game.game_time_secs).max(0.0);
                    ui.horizontal(|ui| {
                        ui.monospace(format!("{:>6.1} kHz", pending.log.freq_hz as f32 / 1000.0));
                        ui.label(&pending.log.name);
                        ui.label(
                            RichText::new(format!(
                                "{} · 通过率 {:.0}% · {:.0} 秒后到货",
                                pending.log.date, pending.probability, remaining
                            ))
                            .color(AMBER),
                        );
                    });
                }
            }
            ui.label(
                RichText::new("失败不扣 XP/QSL；暂停时邮路冻结。")
                    .size(9.0)
                    .color(DIM),
            );
        },
    );
}

fn qsl_detail(ctx: &egui::Context, state: &mut UiState, radio: &RadioState) {
    let Some(card) = state.selected_qsl.clone() else {
        state.screen = Screen::Playing;
        return;
    };
    page_frame(
        ctx,
        "QSL 卡片",
        "收听确认卡 · 正面",
        "返回",
        |state| state.screen = Screen::Playing,
        state,
        |ui, state| {
            let width = ui.available_width().min(900.0);
            ui.allocate_ui_with_layout(
                vec2(width, 0.0),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    let style = ui.style().clone();
                    egui::Frame::group(&style)
                        .fill(Color32::from_rgb(226, 216, 193))
                        .stroke(Stroke::new(1.5, Color32::from_rgb(98, 76, 52)))
                        .inner_margin(egui::Margin::same(22))
                        .show(ui, |ui| {
                            ui.set_width((width - 44.0).max(300.0));
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("FREEBIRD HF · SHORTWAVE")
                                            .monospace()
                                            .size(10.0)
                                            .color(Color32::from_rgb(105, 82, 58)),
                                    );
                                    ui.add_space(3.0);
                                    ui.heading(
                                        RichText::new(&card.station)
                                            .size(30.0)
                                            .color(Color32::from_rgb(48, 38, 30)),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.1} kHz  ·  {}  ·  {}",
                                            card.freq_hz as f32 / 1000.0,
                                            card.mode.label(),
                                            card.kind.label()
                                        ))
                                        .monospace()
                                        .color(QSL_INK),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::TOP),
                                    |ui| {
                                        let stamp = match card.kind {
                                            QslType::Broadcast => Color32::from_rgb(150, 70, 56),
                                            QslType::Qso => Color32::from_rgb(55, 92, 102),
                                        };
                                        ui.allocate_ui_with_layout(
                                            vec2(112.0, 92.0),
                                            egui::Layout::top_down(egui::Align::Center),
                                            |ui| {
                                                egui::Frame::group(&style)
                                                    .fill(stamp)
                                                    .stroke(Stroke::new(
                                                        2.0,
                                                        Color32::from_rgb(245, 228, 190),
                                                    ))
                                                    .inner_margin(egui::Margin::same(9))
                                                    .show(ui, |ui| {
                                                        ui.set_width(86.0);
                                                        ui.vertical_centered(|ui| {
                                                            ui.label(
                                                                RichText::new("QSL")
                                                                    .monospace()
                                                                    .size(20.0)
                                                                    .color(Color32::WHITE),
                                                            );
                                                            ui.label(
                                                                RichText::new(match card.kind {
                                                                    QslType::Broadcast => "BC",
                                                                    QslType::Qso => "QSO",
                                                                })
                                                                .monospace()
                                                                .size(10.0)
                                                                .color(Color32::WHITE),
                                                            );
                                                            ui.label(
                                                                RichText::new(&card.date)
                                                                    .monospace()
                                                                    .size(7.0)
                                                                    .color(Color32::WHITE),
                                                            );
                                                        });
                                                    });
                                            },
                                        );
                                    },
                                );
                            });
                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(6.0);
                            egui::Grid::new("qsl-detail-grid")
                                .num_columns(4)
                                .spacing([18.0, 8.0])
                                .show(ui, |ui| {
                                    field_label(ui, "日期");
                                    qsl_value(ui, &card.date);
                                    field_label(ui, "UTC");
                                    qsl_value(ui, &card.utc);
                                    ui.end_row();
                                    field_label(ui, "节目");
                                    qsl_value(ui, &card.program);
                                    field_label(ui, "语言");
                                    qsl_value(ui, &card.language);
                                    ui.end_row();
                                    field_label(ui, "台站/地区");
                                    qsl_value(ui, format!("{} / {}", card.country, card.station));
                                    field_label(ui, "SNR");
                                    qsl_value(ui, format!("{:.0} dB", card.snr_db));
                                    ui.end_row();
                                    field_label(ui, "卡号");
                                    qsl_value(ui, format!("#{:04}", card.id));
                                    field_label(ui, "到货");
                                    qsl_value(
                                        ui,
                                        format!(
                                            "{:.0} 分钟（游戏时间）",
                                            card.arrived_at_secs / 60.0
                                        ),
                                    );
                                    ui.end_row();
                                });
                            ui.add_space(10.0);
                            ui.separator();
                            ui.horizontal(|ui| {
                                if ui.button("调谐到这个台").clicked() {
                                    radio.set_mode(card.mode);
                                    radio.set_bandwidth_hz(card.mode.default_bandwidth());
                                    radio.set_freq_hz(card.freq_hz);
                                    state.screen = Screen::Playing;
                                }
                                if ui.button("返回 QSL 墙").clicked() {
                                    state.screen = Screen::Playing;
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new("73 de Freebird HF")
                                                .monospace()
                                                .size(9.0)
                                                .color(Color32::from_rgb(105, 82, 58)),
                                        );
                                    },
                                );
                            });
                            ui.label(
                                RichText::new("此卡只来自审核通过并已到货的申请。")
                                    .size(9.0)
                                    .color(QSL_INK),
                            );
                        });
                },
            );
        },
    );
}

const QSL_INK: Color32 = Color32::from_rgb(54, 43, 33);

fn qsl_value(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        RichText::new(text.into())
            .monospace()
            .size(11.0)
            .color(QSL_INK),
    );
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(9.0)
            .color(Color32::from_rgb(120, 96, 68)),
    );
}

fn logbook(ctx: &egui::Context, state: &mut UiState, radio: &RadioState) {
    page_frame(
        ctx,
        "日志本",
        "听到/识别过的信号；不等于 QSL 卡",
        "返回",
        |state| state.screen = Screen::Playing,
        state,
        |ui, state| {
            if state.game.log.is_empty() {
                ui.label(RichText::new("日志为空。").color(DIM));
                return;
            }
            for entry in state.game.log.iter().rev() {
                let pending = state.game.has_pending_for_log(entry.id);
                let status = if entry.qsl_card {
                    "已发 QSL"
                } else if pending {
                    "QSL 在途"
                } else {
                    "未申请"
                };
                let label = format!(
                    "{:>6.1} kHz  {:<3}  {:<8}  {}  [{}]",
                    entry.freq_hz as f32 / 1000.0,
                    entry.mode.label(),
                    entry.kind.label(),
                    entry.name,
                    status
                );
                if ui.selectable_label(false, label).clicked() {
                    radio.set_mode(entry.mode);
                    radio.set_bandwidth_hz(entry.mode.default_bandwidth());
                    radio.set_freq_hz(entry.freq_hz);
                }
                ui.label(
                    RichText::new(format!(
                        "{} · {} · SNR {:.0} dB · #{}",
                        entry.utc, entry.program, entry.snr_db, entry.id
                    ))
                    .size(9.0)
                    .color(DIM),
                );
            }
        },
    );
}

fn tasks(ctx: &egui::Context, state: &mut UiState) {
    page_frame(
        ctx,
        "任务与成长",
        "教程任务 + QSL 解锁目标",
        "返回",
        |state| state.screen = Screen::Playing,
        state,
        |ui, state| {
            ui.heading("教程任务");
            for task in &state.game.tasks {
                let mark = if task.done { "✓" } else { "…" };
                ui.label(
                    RichText::new(format!(
                        "{mark} {} · {}/{} · +{} XP",
                        task.title, task.progress, task.target, task.reward
                    ))
                    .color(if task.done { GREEN } else { AMBER }),
                );
                ui.label(RichText::new(task.detail).size(10.0).color(DIM));
                ui.add(
                    egui::ProgressBar::new(task.progress as f32 / task.target.max(1) as f32)
                        .desired_width(420.0),
                );
            }
            ui.separator();
            ui.heading("解锁目标（已到货 QSL）");
            for goal in state.game.unlock_goals() {
                let mark = if goal.done { "✓" } else { "…" };
                ui.label(
                    RichText::new(format!(
                        "{mark} {} · {}/{}",
                        goal.label, goal.progress, goal.target
                    ))
                    .color(if goal.done { GREEN } else { DIM }),
                );
                ui.label(RichText::new(goal.detail).size(9.0).color(DIM));
            }
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "已到货 QSL：{} · 在途：{}",
                    state.game.qsl_count(),
                    state.game.pending_count()
                ))
                .color(AMBER),
            );
        },
    );
}

fn identify(ctx: &egui::Context, state: &mut UiState, _radio: &RadioState) {
    page_frame(
        ctx,
        "识别信号",
        "判断类型后写入日志",
        "返回",
        |state| state.screen = Screen::Playing,
        state,
        |ui, state| {
            let snap = state.snapshot.lock().unwrap().clone();
            if let Some(station) = Game::active_station(&snap).cloned() {
                ui.monospace(format!(
                    "{:.1} kHz · {} · SNR {:.0} dB",
                    station.freq_hz as f32 / 1000.0,
                    station.mode.label(),
                    station.snr_db
                ));
                if state.game.is_known(station.freq_hz) {
                    ui.label(RichText::new("已识别，可在日志本查看。").color(GREEN));
                    let kind = game::classify(&station);
                    ui.label(format!(
                        "类型 {} · 计分系数 ×{:.1} · {}",
                        kind.label(),
                        kind.mode_factor(),
                        station.program
                    ));
                    if !station.facts.is_empty() {
                        ui.label(RichText::new("可抄收事实").size(11.0).color(DIM));
                        for (key, value) in &station.facts {
                            ui.monospace(format!("{key}：{value}"));
                        }
                        if let Some(quiz) = crate::identify::quiz_from_facts(kind, &station.facts) {
                            ui.label(
                                RichText::new(format!("抄收题：{}", quiz.prompt)).color(AMBER),
                            );
                        }
                    }
                } else {
                    let clue = crate::identify::clue(&station.signal_type, station.jammed);
                    ui.label(format!("信号特征：{clue}"));
                    ui.horizontal_wrapped(|ui| {
                        for kind in game::SignalKind::ALL
                            .into_iter()
                            .chain([game::SignalKind::Unknown])
                        {
                            if ui.button(kind.label()).clicked() {
                                let outcome = state.game.identify(&station, kind);
                                state.transient_message = outcome.message;
                            }
                        }
                    });
                }
                ui.separator();
                ui.label(
                    RichText::new(&state.transient_message)
                        .size(10.0)
                        .color(AMBER),
                );
                let bank = crate::identify::question_bank();
                if !bank.is_empty() {
                    ui.separator();
                    ui.heading("识别题库练习");
                    state.quiz_index %= bank.len();
                    let item = &bank[state.quiz_index];
                    ui.label(
                        RichText::new(format!(
                            "第 {}/{} 题：{}",
                            state.quiz_index + 1,
                            bank.len(),
                            item.prompt
                        ))
                        .color(AMBER),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for choice in &item.choices {
                            if ui.button(choice).clicked() {
                                state.quiz_feedback =
                                    Some((*choice == item.answer, item.answer.clone()));
                            }
                        }
                    });
                    if let Some((correct, answer)) = &state.quiz_feedback {
                        if *correct {
                            ui.label(RichText::new("回答正确").color(GREEN));
                        } else {
                            ui.label(
                                RichText::new(format!("回答错误 · 正确答案：{answer}"))
                                    .color(Color32::from_rgb(255, 120, 110)),
                            );
                        }
                    }
                    if ui.button("下一题").clicked() {
                        state.quiz_index = (state.quiz_index + 1) % bank.len();
                        state.quiz_feedback = None;
                    }
                }
            } else {
                ui.label("当前没有可识别信号；先调准一个台。");
            }
        },
    );
}

fn load_game(ctx: &egui::Context, state: &mut UiState) {
    let back = state.load_return;
    page_frame(
        ctx,
        "读取存档",
        "选择一个槽位",
        "返回",
        move |state| state.screen = back,
        state,
        |ui, state| {
            for slot in 0..=3 {
                let path = if slot == 0 {
                    game::default_save_path()
                } else {
                    game::slot_path(slot)
                };
                let summary = slot_summary(&path);
                ui.horizontal(|ui| {
                    let label = if slot == 0 {
                        "自动存档".to_string()
                    } else {
                        format!("槽位 {slot}")
                    };
                    ui.label(RichText::new(label).size(14.0));
                    ui.monospace(summary);
                    if ui.button("读取").clicked() {
                        if state.load_game_from(&path) {
                            state.transient_message.clear();
                        } else {
                            state.transient_message = "读取失败".into();
                        }
                    }
                });
            }
            ui.separator();
            ui.label(RichText::new(&state.transient_message).color(AMBER));
        },
    );
}

fn save_game(ctx: &egui::Context, state: &mut UiState) {
    let back = state.save_return;
    page_frame(
        ctx,
        "创建存档",
        "槽位 1–3；自动存档仍会更新",
        "返回",
        move |state| state.screen = back,
        state,
        |ui, state| {
            for slot in 1..=3 {
                let path = game::slot_path(slot);
                let summary = slot_summary(&path);
                ui.horizontal(|ui| {
                    ui.label(format!("槽位 {slot}"));
                    ui.monospace(summary);
                    if ui.button("保存").clicked() {
                        match state.game.save_to(&path) {
                            Ok(()) => {
                                state.transient_message = format!("已保存到槽位 {slot}");
                            }
                            Err(error) => {
                                state.transient_message = format!("保存失败：{error}");
                            }
                        }
                    }
                });
            }
            ui.separator();
            ui.label(RichText::new(&state.transient_message).color(AMBER));
        },
    );
}

fn slot_summary(path: &Path) -> String {
    if !path.exists() {
        return "空".into();
    }
    let mut game = Game::new();
    match game.load_from(path) {
        Ok(()) => format!(
            "{} · 第 {}/31 天 · QSL {} · 在途 {} · 日志 {}",
            game.date_label(),
            game.world_day(),
            game.qsl_count(),
            game.pending_count(),
            game.log.len()
        ),
        Err(_) => format!(
            "损坏/旧格式（{} B）",
            fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
        ),
    }
}
