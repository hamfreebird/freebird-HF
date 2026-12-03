//! egui UI for M1: receiver controls, panadapter/waterfall and debug panel.

mod fonts;
mod panadapter;
mod room;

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
use crate::radio::{AgcMode, BANDS, IQ_SAMPLE_RATE, Mode, RadioState, STEPS_HZ, band_for_freq};
use panadapter::Panadapter;

const AMBER: Color32 = Color32::from_rgb(255, 190, 90);
const GREEN: Color32 = Color32::from_rgb(120, 230, 150);
const DIM: Color32 = Color32::from_rgb(120, 130, 140);

#[derive(Resource)]
pub struct UiState {
    pub radio: Arc<RadioState>,
    pub snapshot: Arc<Mutex<Snapshot>>,
    pub audio: OutputInfo,
    panadapter: Panadapter,
    cjk_loaded: bool,
    styled: bool,
    pub show_perf: bool,
    pub show_room: bool,
    started: Instant,
}

impl UiState {
    pub fn new(radio: Arc<RadioState>, snapshot: Arc<Mutex<Snapshot>>, audio: OutputInfo) -> Self {
        Self {
            radio,
            snapshot,
            audio,
            panadapter: Panadapter::default(),
            cjk_loaded: false,
            styled: false,
            show_perf: false,
            show_room: true,
            started: Instant::now(),
        }
    }
}

pub fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
}

pub fn ui_system(mut contexts: EguiContexts, mut state: ResMut<UiState>) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    if !state.cjk_loaded {
        fonts::install(ctx);
        state.cjk_loaded = true;
    }
    if !state.styled {
        apply_style(ctx);
        state.styled = true;
    }

    let radio = state.radio.clone();
    let snap = state.snapshot.lock().unwrap().clone();
    let audio_ok = state.audio.ok;
    let audio_device = state.audio.device.clone();
    let audio_rate = state.audio.sample_rate;
    let audio_channels = state.audio.channels;
    let underruns = state.audio.stats.underruns.load(Ordering::Relaxed);
    let peak = state.audio.stats.take_peak();

    handle_keys(ctx, &radio, &mut state.show_perf);
    if ctx.input(|i| i.key_pressed(egui::Key::V)) {
        state.show_room = !state.show_room;
    }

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
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("FREEBIRD HF")
                        .strong()
                        .size(16.0)
                        .color(AMBER),
                );
                ui.separator();
                let (utc, local) = clock_strings();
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
                });
            });
        });

    egui::Panel::left("controls")
        .resizable(false)
        .exact_size(300.0)
        .show(&mut viewport_ui, |ui| {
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

            ui.add_space(4.0);
            ui.label(RichText::new("台站").color(DIM));
            if let Some(station) = snap.stations.iter().find(|station| station.active) {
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
                if station.mode != radio.mode() {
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
                ui.label(
                    RichText::new(format!(
                        "未调准 · 最近 {:.0} kHz（{}）",
                        station.freq_hz as f32 / 1000.0,
                        station.name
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
                        if ui
                            .selectable_label(current_band == Some(band.name), band.name)
                            .clicked()
                        {
                            radio.set_freq_hz(band.default_hz);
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
                    if ui
                        .selectable_label(radio.mode() == mode, mode.label())
                        .clicked()
                    {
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
                        .clicked()
                    {
                        radio.set_agc(agc);
                    }
                }
            });

            ui.add_space(8.0);
            let mut rf = radio.rf_gain();
            if ui
                .add(egui::Slider::new(&mut rf, 0.0..=1.0).text("RF 增益"))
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

            ui.add_space(8.0);
            s_meter(ui, &snap);

            ui.add_space(4.0);
            let rms_db = 20.0 * snap.audio_rms.max(1e-6).log10();
            ui.label(
                RichText::new(format!("音频 {rms_db:>6.1} dBFS"))
                    .monospace()
                    .size(11.0)
                    .color(DIM),
            );
        });

    egui::Panel::bottom("status")
        .exact_size(24.0)
        .show(&mut viewport_ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("滚轮调谐 · 点击/拖动频谱 · B 换波段 · M 换模式 · F 调带宽 · A 调 AGC · V 房间 · F12 性能")
                        .size(11.0)
                        .color(DIM),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "块 {:.0}µs · FFT {:.0}µs · 帧 {} · 欠载 {} · 峰值 {:.2}",
                            snap.block_us, snap.fft_us, snap.frames, underruns, peak
                        ))
                        .monospace()
                        .size(10.0)
                        .color(DIM),
                    );
                });
            });
        });

    let show_room = state.show_room;
    let panadapter = &mut state.panadapter;
    egui::CentralPanel::default().show(&mut viewport_ui, |ui| {
        let available = ui.available_height();
        if show_room {
            let room_h = (available * 0.22).clamp(90.0, 170.0);
            room::show(ui, room_h);
            ui.add_space(4.0);
        }
        let remaining = ui.available_height();
        let spectrum_h = (remaining * 0.42).max(140.0);
        let waterfall_h = (remaining - spectrum_h - 8.0).max(100.0);
        panadapter.show(ui, &snap, &radio, spectrum_h, waterfall_h);
    });

    if state.show_perf {
        let mut open = true;
        egui::Window::new("性能 / 调试")
            .open(&mut open)
            .default_size([340.0, 260.0])
            .show(ctx, |ui| {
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
fn handle_keys(ctx: &egui::Context, radio: &RadioState, show_perf: &mut bool) {
    let keys = ctx.input(|i| {
        [
            i.key_pressed(egui::Key::ArrowLeft),
            i.key_pressed(egui::Key::ArrowRight),
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::B),
            i.key_pressed(egui::Key::M),
            i.key_pressed(egui::Key::F),
            i.key_pressed(egui::Key::A),
            i.key_pressed(egui::Key::Plus),
            i.key_pressed(egui::Key::Minus),
            i.key_pressed(egui::Key::F12),
        ]
    });
    if keys[0] {
        radio.nudge_freq(-1);
    }
    if keys[1] {
        radio.nudge_freq(1);
    }
    if keys[2] {
        radio.nudge_freq(10);
    }
    if keys[3] {
        radio.nudge_freq(-10);
    }
    if keys[4] {
        let current = band_for_freq(radio.freq_hz()).map(|b| b.name);
        let index = BANDS
            .iter()
            .position(|b| Some(b.name) == current)
            .unwrap_or(0);
        radio.set_freq_hz(BANDS[(index + 1) % BANDS.len()].default_hz);
    }
    if keys[5] {
        radio.cycle_mode();
    }
    if keys[6] {
        radio.cycle_bandwidth();
    }
    if keys[7] {
        radio.cycle_agc();
    }
    if keys[8] {
        radio.set_volume((radio.volume() + 0.05).min(1.0));
    }
    if keys[9] {
        radio.set_volume((radio.volume() - 0.05).max(0.0));
    }
    if keys[10] {
        *show_perf = !*show_perf;
    }
}

fn s_meter(ui: &mut egui::Ui, snap: &Snapshot) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, Color32::from_rgb(8, 12, 16));

    let units = snap.s_units.clamp(0.0, 19.0);
    let frac = units / 19.0;
    let bar = egui::Rect::from_min_size(
        rect.min + vec2(2.0, 2.0),
        vec2((rect.width() - 4.0) * frac, rect.height() - 4.0),
    );
    let color = if frac > 0.82 {
        Color32::from_rgb(240, 100, 80)
    } else if frac > 0.6 {
        Color32::from_rgb(240, 200, 80)
    } else {
        Color32::from_rgb(80, 210, 150)
    };
    painter.rect_filled(bar, 2.0, color);

    for i in 0..=9 {
        let x = rect.left() + 2.0 + (rect.width() - 4.0) * (i as f32 / 19.0);
        painter.line_segment(
            [pos2(x, rect.top() + 2.0), pos2(x, rect.top() + 9.0)],
            Stroke::new(1.0, Color32::from_rgb(20, 30, 30)),
        );
    }

    let label = if units <= 9.0 {
        format!("S{units:.0}")
    } else {
        format!("S9+{:.0}dB", (units - 9.0) * 6.0)
    };
    painter.text(
        pos2(rect.left() + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!("{label}  {:.0} dBm", snap.s_dbm),
        FontId::monospace(11.0),
        Color32::from_rgb(10, 16, 14),
    );
}

fn apply_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::from_rgb(9, 13, 19);
    visuals.window_fill = Color32::from_rgb(14, 19, 26);
    visuals.extreme_bg_color = Color32::from_rgb(6, 10, 16);
    visuals.selection.bg_fill = Color32::from_rgb(120, 80, 20);
    visuals.override_text_color = Some(Color32::from_rgb(214, 220, 210));
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(6.0, 4.0);
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, FontId::monospace(12.0));
    });
}
