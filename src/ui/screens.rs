//! Embedded M6.5 pages. Every page draws inside the single game viewport;
//! no page creates a separate OS or egui window.

use std::fs;
use std::path::Path;

use bevy_egui::egui;
use egui::{Align, Color32, FontId, Layout, RichText, Stroke, pos2, vec2};

use crate::dsp::Snapshot;
use crate::game::{self, ApplicationStatus, Game, QslType};
use crate::radio::{Mode, RadioState};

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
        },
    );
}

fn world(ctx: &egui::Context, state: &mut UiState, snap: &Snapshot) {
    page_frame(
        ctx,
        "短波世界",
        "24h 日程与信号",
        "返回",
        |state| state.screen = Screen::Playing,
        state,
        |ui, _state| {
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
                    "接收地 {} · 底噪 {:.1} dBFS/Hz",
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
            for station in stations {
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
                        "{} · {} · {}",
                        station.schedule, station.country, station.program
                    ))
                    .size(9.0)
                    .color(DIM),
                );
            }
            ui.separator();
            ui.label(
                RichText::new(
                    "世界重制进行中：当前仍为 25 台基线；目标为每波段 24h ≥ 240 个台/通联。",
                )
                .size(10.0)
                .color(AMBER),
            );
        },
    );
}

fn qsl_application(ctx: &egui::Context, state: &mut UiState, _radio: &RadioState) {
    page_frame(
        ctx,
        "QSL 申请",
        "审核有概率；通过后进入邮路，到货才进墙",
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
                ui.label(format!(
                    "已到货 {} · 在途 {}",
                    state.game.qsl_count(),
                    state.game.pending_count()
                ));
            });
            ui.separator();
            let logs = state.game.eligible_logs(state.qsl_tab);
            if state.selected_log_id.is_none() {
                state.selected_log_id = logs.first().map(|entry| entry.id);
            }
            if logs.is_empty() {
                ui.label(RichText::new("没有可申请的日志。先识别一个对应类型的信号。").color(DIM));
            } else {
                for entry in logs {
                    let selected = state.selected_log_id == Some(entry.id);
                    let label = format!(
                        "{:>6.1} kHz  {}  {}  {}",
                        entry.freq_hz as f32 / 1000.0,
                        entry.mode.label(),
                        entry.kind.label(),
                        entry.name
                    );
                    if ui.selectable_label(selected, label).clicked() {
                        state.selected_log_id = Some(entry.id);
                    }
                    ui.label(
                        RichText::new(format!(
                            "{} · {} · SNR {:.0} dB · 日志 #{}",
                            entry.utc, entry.program, entry.snr_db, entry.id
                        ))
                        .size(9.0)
                        .color(DIM),
                    );
                }
            }
            ui.separator();
            if let Some(log_id) = state.selected_log_id
                && let Some(entry) = state.game.log.iter().find(|entry| entry.id == log_id)
            {
                ui.heading(format!(
                    "{} · {:.1} kHz",
                    entry.name,
                    entry.freq_hz as f32 / 1000.0
                ));
                ui.label(format!(
                    "{} · {} · {} · {}",
                    entry.utc,
                    entry.mode.label(),
                    entry.kind.label(),
                    entry.program
                ));
                let probability = state.game.preview_probability(log_id, state.qsl_tab);
                if let Some(probability) = probability {
                    ui.label(
                        RichText::new(format!("预计审核通过率：{:.0}%", probability))
                            .size(10.0)
                            .color(AMBER),
                    );
                }
                if ui.button("提交 QSL 申请").clicked() {
                    let outcome = state.game.submit_qsl(log_id, state.qsl_tab);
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
            }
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
                    ui.label(format!(
                        "{} · {:.1} kHz · {:.0}% · {} 秒后到货",
                        pending.log.name,
                        pending.log.freq_hz as f32 / 1000.0,
                        pending.probability,
                        remaining.round()
                    ));
                }
            }
            ui.label(
                RichText::new("申请失败不扣 XP/QSL；30 秒防抖后可重试。暂停时邮路冻结。")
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
        "收听确认卡",
        "返回",
        |state| state.screen = Screen::Playing,
        state,
        |ui, state| {
            ui.heading(RichText::new(&card.station).size(24.0).color(AMBER));
            ui.monospace(format!(
                "{:.1} kHz · {} · {}",
                card.freq_hz as f32 / 1000.0,
                card.mode.label(),
                card.kind.label()
            ));
            ui.label(format!("节目：{}", card.program));
            ui.separator();
            ui.monospace(format!("UTC       {}", card.utc));
            ui.monospace(format!("国家/语言 {} / {}", card.country, card.language));
            ui.monospace(format!("SNR       {:.0} dB", card.snr_db));
            ui.monospace(format!(
                "到货      {:.0} 分钟（游戏时间）",
                card.arrived_at_secs / 60.0
            ));
            ui.separator();
            if ui.button("调谐到这个台").clicked() {
                radio.set_mode(card.mode);
                radio.set_bandwidth_hz(card.mode.default_bandwidth());
                radio.set_freq_hz(card.freq_hz);
                state.screen = Screen::Playing;
            }
            ui.label(
                RichText::new("QSL 卡只来自审核通过并到货的申请。")
                    .size(9.0)
                    .color(DIM),
            );
        },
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
                } else {
                    let clue = match station.mode {
                        Mode::Am if station.jammed => "持续强载波，伴随差拍/蜂鸣",
                        Mode::Am => "载波 + 对称边带，节目连续",
                        Mode::Usb | Mode::Lsb => "单边带，语音/窄带节目",
                        Mode::Cw => "窄带键控，周期性滴答",
                    };
                    ui.label(format!("信号特征：{clue}"));
                    ui.horizontal_wrapped(|ui| {
                        for kind in [
                            crate::game::SignalKind::Broadcast,
                            crate::game::SignalKind::Ssb,
                            crate::game::SignalKind::Cw,
                            crate::game::SignalKind::Jammer,
                            crate::game::SignalKind::Unknown,
                        ] {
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
            "QSL {} · 在途 {} · 日志 {} · {:.0} 分钟",
            game.qsl_count(),
            game.pending_count(),
            game.log.len(),
            game.game_time_secs / 60.0
        ),
        Err(_) => format!(
            "损坏/旧格式（{} B）",
            fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
        ),
    }
}
