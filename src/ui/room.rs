//! M6.5 room: left desk props, brown task frame, paginated QSL wall.
//!
//! The room background is a locally generated FLUX.3 image. QSL cards are
//! approved+arrived cards from the game state; the wall shows 15 per page.

use std::fs;

use bevy_egui::egui;
use egui::{Color32, FontId, Rect, Shape, Stroke, TextureHandle, TextureOptions, pos2, vec2};
use time::OffsetDateTime;

use super::{AMBER, DIM};
use crate::game::QslCard;

pub const QSL_SLOTS: usize = 15;

pub struct RoomInfo {
    pub date: String,
    pub day: u8,
    pub page_cards: Vec<QslCard>,
    pub qsl_total: usize,
    pub qsl_page: usize,
    pub qsl_pages: usize,
    pub pending_count: usize,
    pub level: u32,
    pub freq_hz: u64,
    pub station_name: String,
    pub identified: bool,
    pub audio_enabled: bool,
    pub tasks: Vec<String>,
}

#[derive(Default)]
pub struct RoomAction {
    pub toggle_audio: bool,
    pub open_book: bool,
    pub open_tasks: bool,
    pub cat: bool,
    pub prev_page: bool,
    pub next_page: bool,
    pub qsl_card: Option<QslCard>,
}

pub fn load_texture(ctx: &egui::Context, name: &str, path: &str) -> Option<TextureHandle> {
    let bytes = fs::read(path).ok()?;
    let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    let color =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], image.as_raw());
    Some(ctx.load_texture(name, color, TextureOptions::LINEAR))
}

pub fn show(
    ui: &mut egui::Ui,
    height: f32,
    base_texture: Option<&TextureHandle>,
    info: &RoomInfo,
) -> RoomAction {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let w = rect.width();
    let h = rect.height();
    let mut action = RoomAction::default();

    let now = OffsetDateTime::now_utc();
    let hour = now.hour() as f32 + now.minute() as f32 / 60.0;
    let night = !(6.0..18.5).contains(&hour);
    let dusk = (17.0..19.5).contains(&hour) || (5.0..7.0).contains(&hour);

    if let Some(base) = base_texture {
        let tint = if night {
            Color32::from_rgb(72, 80, 108)
        } else if dusk {
            Color32::from_rgb(220, 190, 174)
        } else {
            Color32::WHITE
        };
        painter.image(
            base.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            tint,
        );
        if night {
            let lamp = pos2(rect.left() + w * 0.055, rect.top() + h * 0.25);
            painter.circle_filled(
                lamp,
                h * 0.20,
                Color32::from_rgba_unmultiplied(255, 205, 120, 20),
            );
        }
    } else {
        draw_fallback_room(&painter, rect, w, h, info, night);
    }

    draw_clock(&painter, rect, w, h, now, &info.date, night);
    draw_task_frame(ui, &painter, rect, w, h, info, &mut action);
    draw_qsl_wall(ui, &painter, rect, w, h, info, night, &mut action);
    draw_desk_hotspots(ui, &painter, rect, w, h, info, &mut action);

    action
}

fn draw_task_frame(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    w: f32,
    h: f32,
    info: &RoomInfo,
    action: &mut RoomAction,
) {
    let frame = Rect::from_min_max(
        pos2(rect.left() + w * 0.105, rect.top() + h * 0.055),
        pos2(rect.left() + w * 0.365, rect.top() + h * 0.49),
    );
    painter.rect_filled(frame, 2.0, Color32::from_rgba_unmultiplied(48, 34, 23, 235));
    painter.rect_stroke(
        frame,
        2.0,
        Stroke::new(2.0, Color32::from_rgb(120, 88, 55)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        pos2(frame.left() + 8.0, frame.top() + 6.0),
        egui::Align2::LEFT_TOP,
        "任务 / 教程",
        FontId::proportional(12.0),
        Color32::from_rgb(235, 198, 125),
    );
    for (index, line) in info.tasks.iter().take(4).enumerate() {
        painter.text(
            pos2(
                frame.left() + 8.0,
                frame.top() + h * (0.075 + index as f32 * 0.085),
            ),
            egui::Align2::LEFT_TOP,
            line,
            FontId::monospace(8.0),
            Color32::from_rgb(220, 205, 175),
        );
    }
    painter.text(
        pos2(frame.right() - 6.0, frame.bottom() - 4.0),
        egui::Align2::RIGHT_BOTTOM,
        "点击查看全部",
        FontId::monospace(7.0),
        Color32::from_rgb(170, 150, 120),
    );
    if ui
        .interact(frame, ui.id().with("room-task-frame"), egui::Sense::click())
        .on_hover_text("成长任务与教程任务")
        .clicked()
    {
        action.open_tasks = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_qsl_wall(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    w: f32,
    h: f32,
    info: &RoomInfo,
    night: bool,
    action: &mut RoomAction,
) {
    let cols = 5;
    let rows = 3;
    let card_w = w * 0.070;
    let card_h = h * 0.215;
    let gap_x = w * 0.012;
    let gap_y = h * 0.035;
    let x0 = rect.left() + w * 0.57;
    let y0 = rect.top() + h * 0.075;

    let papers = [
        (205, 194, 168),
        (188, 177, 152),
        (216, 205, 180),
        (176, 166, 147),
    ];

    for index in 0..QSL_SLOTS {
        let col = index % cols;
        let row = index / cols;
        let x = x0 + col as f32 * (card_w + gap_x);
        let y = y0 + row as f32 * (card_h + gap_y) + (col % 2) as f32 * h * 0.007;
        let card = Rect::from_min_size(pos2(x, y), vec2(card_w, card_h));
        let shadow = card.translate(vec2(1.5, 2.0));
        painter.rect_filled(shadow, 0.5, Color32::from_rgba_unmultiplied(10, 8, 6, 55));
        let data = info.page_cards.get(index);
        let (r, g, b) = papers[index % papers.len()];
        let paper = if night {
            Color32::from_rgb(
                (r as f32 * 0.58) as u8,
                (g as f32 * 0.58) as u8,
                (b as f32 * 0.58) as u8,
            )
        } else {
            Color32::from_rgb(r, g, b)
        };
        painter.rect_filled(card, 0.5, paper);
        painter.rect_stroke(
            card,
            0.5,
            Stroke::new(0.8, Color32::from_rgb(72, 60, 48)),
            egui::StrokeKind::Inside,
        );
        if let Some(card_data) = data {
            let accent = match card_data.kind {
                crate::game::QslType::Broadcast => Color32::from_rgb(142, 70, 55),
                crate::game::QslType::Qso => Color32::from_rgb(54, 88, 96),
            };
            painter.rect_filled(
                Rect::from_min_size(card.min, vec2(card.width(), 3.0)),
                0.0,
                accent,
            );
        }
        painter.circle_filled(
            pos2(card.center().x, card.top() + 2.5),
            1.6,
            Color32::from_rgb(146, 112, 70),
        );
        if index % 3 == 0 {
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(card.left() + card.width() * 0.08, card.top() - 1.0),
                    vec2(card.width() * 0.22, 2.5),
                ),
                0.0,
                Color32::from_rgba_unmultiplied(220, 205, 170, 90),
            );
        }

        let ink = if data.is_some() {
            Color32::from_rgb(66, 55, 45)
        } else {
            Color32::from_rgba_unmultiplied(80, 68, 54, 100)
        };
        painter.text(
            pos2(card.left() + 3.0, card.top() + 3.0),
            egui::Align2::LEFT_TOP,
            "QSL",
            FontId::monospace((card_h * 0.15).max(6.0)),
            ink,
        );
        let stamp_center = pos2(
            card.right() - card.width() * 0.18,
            card.top() + card.height() * 0.26,
        );
        let stamp_radius = card.height() * 0.13;
        if let Some(card_data) = data {
            let stamp_color = match card_data.kind {
                crate::game::QslType::Broadcast => Color32::from_rgb(142, 70, 55),
                crate::game::QslType::Qso => Color32::from_rgb(54, 88, 96),
            };
            painter.circle_stroke(stamp_center, stamp_radius, Stroke::new(1.2, stamp_color));
            painter.circle_stroke(
                stamp_center,
                stamp_radius - 2.0,
                Stroke::new(0.5, stamp_color),
            );
            painter.text(
                stamp_center,
                egui::Align2::CENTER_CENTER,
                "QSL",
                FontId::monospace((card_h * 0.10).max(5.0)),
                stamp_color,
            );
        } else {
            painter.circle_stroke(
                stamp_center,
                stamp_radius,
                Stroke::new(0.5, Color32::from_rgba_unmultiplied(90, 76, 60, 80)),
            );
        }
        for line in 0..2 {
            let ly = card.bottom() - card.height() * (0.18 + line as f32 * 0.13);
            painter.line_segment(
                [pos2(card.left() + 4.0, ly), pos2(card.right() - 6.0, ly)],
                Stroke::new(
                    0.6,
                    if data.is_some() {
                        Color32::from_rgba_unmultiplied(80, 65, 50, 120)
                    } else {
                        Color32::from_rgba_unmultiplied(80, 65, 50, 55)
                    },
                ),
            );
        }

        if let Some(card_data) = data {
            let name: String = card_data.station.chars().take(5).collect();
            painter.text(
                pos2(card.left() + 3.0, card.top() + card.height() * 0.20),
                egui::Align2::LEFT_TOP,
                name,
                FontId::monospace((card_h * 0.125).max(5.0)),
                Color32::from_rgb(55, 46, 38),
            );
            painter.text(
                pos2(card.left() + 3.0, card.top() + card.height() * 0.52),
                egui::Align2::LEFT_TOP,
                format!(
                    "{:.1} {}",
                    card_data.freq_hz as f32 / 1000.0,
                    card_data.mode.label()
                ),
                FontId::monospace((card_h * 0.09).max(4.5)),
                Color32::from_rgb(70, 58, 46),
            );
            painter.text(
                pos2(card.left() + 3.0, card.bottom() - card.height() * 0.16),
                egui::Align2::LEFT_BOTTOM,
                format!("{}  #{}", card_data.date, card_data.id),
                FontId::monospace((card_h * 0.075).max(4.0)),
                Color32::from_rgb(88, 72, 55),
            );
            let kind = match card_data.kind {
                crate::game::QslType::Broadcast => "BC",
                crate::game::QslType::Qso => "QSO",
            };
            painter.text(
                pos2(card.right() - 3.0, card.bottom() - card.height() * 0.16),
                egui::Align2::RIGHT_BOTTOM,
                kind,
                FontId::monospace((card_h * 0.085).max(4.5)),
                Color32::from_rgb(70, 58, 46),
            );
        } else {
            painter.text(
                pos2(card.right() - 4.0, card.bottom() - 3.0),
                egui::Align2::RIGHT_BOTTOM,
                "73",
                FontId::monospace(6.0),
                Color32::from_rgba_unmultiplied(80, 66, 52, 70),
            );
        }

        let response = ui.interact(
            card,
            ui.id().with(("qsl-card", index)),
            if data.is_some() {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            },
        );
        if let Some(card_data) = data {
            if response.clicked() {
                action.qsl_card = Some(card_data.clone());
            }
            response.on_hover_text(format!(
                "{} · {:.1} kHz · {} · {} · {}",
                card_data.station,
                card_data.freq_hz as f32 / 1000.0,
                card_data.mode.label(),
                card_data.kind.label(),
                card_data.date
            ));
        } else {
            response.on_hover_text("空 QSL 卡 · 识别并申请后填入");
        }
    }

    let label_y = y0 + rows as f32 * (card_h + gap_y) + h * 0.012;
    painter.text(
        pos2(x0, label_y),
        egui::Align2::LEFT_TOP,
        format!(
            "世界第 {}/31 天 · QSL 墙 · 第 {}/{} 页 · 已到货 {}{}",
            info.day,
            info.qsl_page + 1,
            info.qsl_pages.max(1),
            info.qsl_total,
            if info.pending_count > 0 {
                format!(" · 在途 {}", info.pending_count)
            } else {
                String::new()
            }
        ),
        FontId::monospace(8.0),
        Color32::from_rgb(150, 137, 118),
    );

    let prev = Rect::from_min_size(
        pos2(rect.right() - w * 0.10, label_y - 3.0),
        vec2(28.0, 16.0),
    );
    let next = Rect::from_min_size(
        pos2(rect.right() - w * 0.055, label_y - 3.0),
        vec2(28.0, 16.0),
    );
    let can_prev = info.qsl_page > 0;
    let can_next = info.qsl_page + 1 < info.qsl_pages.max(1);
    painter.rect_filled(prev, 1.0, Color32::from_rgba_unmultiplied(25, 22, 18, 190));
    painter.rect_filled(next, 1.0, Color32::from_rgba_unmultiplied(25, 22, 18, 190));
    painter.text(
        prev.center(),
        egui::Align2::CENTER_CENTER,
        "‹",
        FontId::monospace(12.0),
        if can_prev { AMBER } else { DIM },
    );
    painter.text(
        next.center(),
        egui::Align2::CENTER_CENTER,
        "›",
        FontId::monospace(12.0),
        if can_next { AMBER } else { DIM },
    );
    if can_prev
        && ui
            .interact(prev, ui.id().with("qsl-prev"), egui::Sense::click())
            .clicked()
    {
        action.prev_page = true;
    }
    if can_next
        && ui
            .interact(next, ui.id().with("qsl-next"), egui::Sense::click())
            .clicked()
    {
        action.next_page = true;
    }
}

fn draw_desk_hotspots(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    w: f32,
    h: f32,
    info: &RoomInfo,
    action: &mut RoomAction,
) {
    // Radio + headphones both toggle receiver audio.
    let audio = Rect::from_min_max(
        pos2(rect.left() + w * 0.025, rect.top() + h * 0.40),
        pos2(rect.left() + w * 0.20, rect.top() + h * 0.68),
    );
    if ui
        .interact(audio, ui.id().with("room-audio"), egui::Sense::click())
        .on_hover_text(if info.audio_enabled {
            "点击关闭接收机音频"
        } else {
            "点击开启接收机音频"
        })
        .clicked()
    {
        action.toggle_audio = true;
    }
    if !info.audio_enabled {
        painter.circle_filled(
            pos2(rect.left() + w * 0.055, rect.top() + h * 0.38),
            6.0,
            Color32::from_rgb(210, 90, 80),
        );
        painter.line_segment(
            [
                pos2(rect.left() + w * 0.05, rect.top() + h * 0.365),
                pos2(rect.left() + w * 0.06, rect.top() + h * 0.395),
            ],
            Stroke::new(1.5, Color32::from_rgb(230, 210, 200)),
        );
    }

    // Book / notebook opens QSL application.
    let book = Rect::from_min_max(
        pos2(rect.left() + w * 0.29, rect.top() + h * 0.48),
        pos2(rect.left() + w * 0.44, rect.top() + h * 0.68),
    );
    if ui
        .interact(book, ui.id().with("room-book"), egui::Sense::click())
        .on_hover_text("打开 QSL 申请")
        .clicked()
    {
        action.open_book = true;
    }
    painter.text(
        pos2(book.left() + 4.0, book.top() - 2.0),
        egui::Align2::LEFT_BOTTOM,
        "QSL 申请",
        FontId::monospace(7.0),
        Color32::from_rgb(235, 198, 125),
    );

    let cat = Rect::from_min_max(
        pos2(rect.left() + w * 0.23, rect.top() + h * 0.55),
        pos2(rect.left() + w * 0.34, rect.top() + h * 0.95),
    );
    if ui
        .interact(cat, ui.id().with("room-cat"), egui::Sense::click())
        .on_hover_text("摸猫")
        .clicked()
    {
        action.cat = true;
    }

    let radio_name = if info.identified {
        info.station_name.clone()
    } else {
        "未知信号".to_string()
    };
    painter.text(
        pos2(rect.left() + w * 0.03, rect.bottom() - 5.0),
        egui::Align2::LEFT_BOTTOM,
        format!(
            "{:.1} kHz · {} · Lv{} · 已到货 QSL {}",
            info.freq_hz as f32 / 1000.0,
            radio_name,
            info.level,
            info.qsl_total
        ),
        FontId::monospace(8.0),
        Color32::from_rgba_unmultiplied(210, 195, 165, 170),
    );
}

fn draw_clock(
    painter: &egui::Painter,
    rect: Rect,
    w: f32,
    h: f32,
    now: OffsetDateTime,
    date: &str,
    night: bool,
) {
    let center = pos2(rect.left() + w * 0.46, rect.top() + h * 0.24);
    let radius = h * 0.115;
    painter.circle_filled(
        center,
        radius + 3.0,
        if night {
            Color32::from_rgb(55, 52, 48)
        } else {
            Color32::from_rgb(64, 55, 45)
        },
    );
    painter.circle_filled(
        center,
        radius,
        if night {
            Color32::from_rgb(22, 24, 28)
        } else {
            Color32::from_rgb(210, 199, 176)
        },
    );
    painter.circle_filled(center, 2.5, Color32::from_rgb(70, 60, 50));
    painter.line_segment(
        [center, center + vec2(0.0, -radius * 0.55)],
        Stroke::new(1.5, Color32::from_rgb(60, 52, 44)),
    );
    painter.line_segment(
        [center, center + vec2(radius * 0.35, radius * 0.15)],
        Stroke::new(1.5, Color32::from_rgb(60, 52, 44)),
    );
    painter.text(
        pos2(center.x, center.y + radius + 3.0),
        egui::Align2::CENTER_TOP,
        format!("{:02}:{:02} UTC", now.hour(), now.minute()),
        FontId::monospace(9.0),
        Color32::from_rgb(155, 145, 130),
    );
    painter.text(
        pos2(center.x, center.y + radius + 14.0),
        egui::Align2::CENTER_TOP,
        date,
        FontId::monospace(8.0),
        Color32::from_rgb(145, 135, 120),
    );
}

fn draw_fallback_room(
    painter: &egui::Painter,
    rect: Rect,
    w: f32,
    h: f32,
    info: &RoomInfo,
    night: bool,
) {
    painter.rect_filled(
        rect,
        0.0,
        if night {
            Color32::from_rgb(27, 28, 33)
        } else {
            Color32::from_rgb(74, 67, 58)
        },
    );
    let floor_top = rect.top() + h * 0.73;
    painter.rect_filled(
        Rect::from_min_max(pos2(rect.left(), floor_top), rect.max),
        0.0,
        Color32::from_rgb(48, 36, 28),
    );
    let desk_top = rect.top() + h * 0.61;
    painter.rect_filled(
        Rect::from_min_max(
            pos2(rect.left() + w * 0.04, desk_top),
            pos2(rect.left() + w * 0.54, rect.top() + h * 0.80),
        ),
        0.0,
        Color32::from_rgb(57, 39, 29),
    );
    let radio = Rect::from_min_size(
        pos2(rect.left() + w * 0.075, desk_top + h * 0.075),
        vec2(w * 0.18, h * 0.13),
    );
    painter.rect_filled(radio, 2.0, Color32::from_rgb(26, 28, 30));
    painter.text(
        radio.center(),
        egui::Align2::CENTER_CENTER,
        format!("{:.1}", info.freq_hz as f32 / 1000.0),
        FontId::monospace(9.0),
        Color32::from_rgb(120, 230, 150),
    );
    painter.circle_filled(
        pos2(rect.left() + w * 0.28, rect.top() + h * 0.58),
        h * 0.026,
        Color32::from_rgb(92, 72, 56),
    );
    painter.add(Shape::convex_polygon(
        vec![
            pos2(rect.left() + w * 0.27, rect.top() + h * 0.66),
            pos2(rect.left() + w * 0.28, rect.top() + h * 0.58),
            pos2(rect.left() + w * 0.30, rect.top() + h * 0.66),
        ],
        Color32::from_rgb(92, 72, 56),
        Stroke::NONE,
    ));
}

#[cfg(test)]
mod tests {
    #[test]
    fn generated_room_background_is_available() {
        let image = image::open("assets/images/room_base.png").expect("room base asset");
        assert_eq!(image.width(), 1536);
        assert_eq!(image.height(), 384);
    }
}
