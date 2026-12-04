//! M3.5 2D room scene.
//!
//! The room background is a locally generated FLUX.3 watercolor/ink image.
//! The right wall is a QSL card wall; cards fill in as stations are identified.
//! The left desk/radio/cat come from the generated background. If the asset is
//! missing, a programmatic fallback room is drawn.

use std::fs;

use bevy_egui::egui;
use egui::{Color32, FontId, Rect, Shape, Stroke, TextureHandle, TextureOptions, pos2, vec2};
use time::OffsetDateTime;

pub struct RoomInfo {
    pub log_count: usize,
    pub level: u32,
    pub freq_hz: u64,
    pub station_name: String,
    pub identified: bool,
}

pub fn load_texture(ctx: &egui::Context, name: &str, path: &str) -> Option<TextureHandle> {
    let bytes = fs::read(path).ok()?;
    let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    let color =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], image.as_raw());
    Some(ctx.load_texture(name, color, TextureOptions::LINEAR))
}

pub fn show(ui: &mut egui::Ui, height: f32, base_texture: Option<&TextureHandle>, info: &RoomInfo) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let w = rect.width();
    let h = rect.height();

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
        let wall = if night {
            Color32::from_rgb(27, 28, 33)
        } else if dusk {
            Color32::from_rgb(76, 62, 62)
        } else {
            Color32::from_rgb(74, 67, 58)
        };
        painter.rect_filled(rect, 0.0, wall);

        let floor_top = rect.top() + h * 0.73;
        let floor = if night {
            Color32::from_rgb(24, 19, 18)
        } else {
            Color32::from_rgb(48, 36, 28)
        };
        painter.rect_filled(
            Rect::from_min_max(pos2(rect.left(), floor_top), rect.max),
            0.0,
            floor,
        );
        for i in 1..7 {
            let y = floor_top + h * 0.27 * i as f32 / 7.0;
            painter.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0, Color32::from_rgb(64, 47, 35)),
            );
        }
        draw_clock(&painter, rect, w, h, now, night);
        draw_desk(&painter, rect, w, h, info, night);
        draw_cat(&painter, rect, w, h, night);
    }

    draw_qsl_wall(&painter, rect, w, h, info, night);
    if base_texture.is_some() {
        draw_clock(&painter, rect, w, h, now, night);
    }

    let qsl = qsl_rect(rect, w, h);
    ui.interact(qsl, ui.id().with("room-qsl"), egui::Sense::hover())
        .on_hover_text(format!(
            "QSL 墙 · 已识别 {} 台{}",
            info.log_count,
            if info.log_count > QSL_SLOTS {
                "（显示最近 15 张）"
            } else {
                ""
            }
        ));
    let radio = if base_texture.is_some() {
        Rect::from_min_max(
            pos2(rect.left() + w * 0.03, rect.top() + h * 0.42),
            pos2(rect.left() + w * 0.16, rect.top() + h * 0.66),
        )
    } else {
        radio_rect(rect, w, h)
    };
    ui.interact(radio, ui.id().with("room-radio"), egui::Sense::hover())
        .on_hover_text(format!(
            "{:.1} kHz · {}",
            info.freq_hz as f32 / 1000.0,
            info.station_name
        ));
    let cat = if base_texture.is_some() {
        Rect::from_min_max(
            pos2(rect.left() + w * 0.23, rect.top() + h * 0.55),
            pos2(rect.left() + w * 0.34, rect.top() + h * 0.95),
        )
    } else {
        Rect::from_min_max(
            pos2(rect.left() + w * 0.56, rect.top() + h * 0.72),
            pos2(rect.left() + w * 0.68, rect.top() + h * 0.98),
        )
    };
    ui.interact(cat, ui.id().with("room-cat"), egui::Sense::hover())
        .on_hover_text("猫在打盹。别吵。");

    if base_texture.is_none() {
        painter.text(
            pos2(rect.right() - 6.0, rect.bottom() - 4.0),
            egui::Align2::RIGHT_BOTTOM,
            "程序化房间 · 缺 room_base.png",
            FontId::monospace(9.0),
            Color32::from_rgb(135, 125, 112),
        );
    }
}

const QSL_SLOTS: usize = 15;

fn qsl_rect(rect: Rect, w: f32, h: f32) -> Rect {
    Rect::from_min_max(
        pos2(rect.left() + w * 0.56, rect.top() + h * 0.05),
        pos2(rect.left() + w * 0.99, rect.top() + h * 0.87),
    )
}

fn draw_qsl_wall(
    painter: &egui::Painter,
    rect: Rect,
    w: f32,
    h: f32,
    info: &RoomInfo,
    night: bool,
) {
    let cols = 5;
    let rows = 3;
    let card_w = w * 0.070;
    let card_h = h * 0.215;
    let gap_x = w * 0.012;
    let gap_y = h * 0.035;
    let x0 = rect.left() + w * 0.585;
    let y0 = rect.top() + h * 0.075;
    let filled = info.log_count.min(QSL_SLOTS);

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
        let is_filled = index < filled;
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

        // Pin and a little tape at the top.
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

        let ink = if is_filled {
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
        // Postage stamp: filled cards get color, empty cards get an outline.
        let stamp = Rect::from_min_size(
            pos2(card.right() - card.width() * 0.28, card.top() + 3.0),
            vec2(card.width() * 0.22, card.height() * 0.22),
        );
        if is_filled {
            let stamp_color = match index % 4 {
                0 => Color32::from_rgb(140, 70, 55),
                1 => Color32::from_rgb(62, 92, 100),
                2 => Color32::from_rgb(120, 100, 52),
                _ => Color32::from_rgb(88, 72, 92),
            };
            painter.rect_filled(stamp, 0.5, stamp_color);
            painter.rect_stroke(
                stamp.shrink(1.0),
                0.0,
                Stroke::new(0.6, Color32::from_rgb(220, 205, 175)),
                egui::StrokeKind::Inside,
            );
        } else {
            painter.rect_stroke(
                stamp,
                0.0,
                Stroke::new(0.6, Color32::from_rgba_unmultiplied(90, 76, 60, 90)),
                egui::StrokeKind::Inside,
            );
        }
        for line in 0..2 {
            let ly = card.bottom() - card.height() * (0.18 + line as f32 * 0.13);
            painter.line_segment(
                [pos2(card.left() + 4.0, ly), pos2(card.right() - 6.0, ly)],
                Stroke::new(
                    0.6,
                    if is_filled {
                        Color32::from_rgba_unmultiplied(80, 65, 50, 120)
                    } else {
                        Color32::from_rgba_unmultiplied(80, 65, 50, 55)
                    },
                ),
            );
        }
        if !is_filled {
            painter.text(
                pos2(card.right() - 4.0, card.bottom() - 3.0),
                egui::Align2::RIGHT_BOTTOM,
                "73",
                FontId::monospace(6.0),
                Color32::from_rgba_unmultiplied(80, 66, 52, 70),
            );
        }
    }

    painter.text(
        pos2(x0, y0 + rows as f32 * (card_h + gap_y) + h * 0.012),
        egui::Align2::LEFT_TOP,
        if filled == 0 {
            "QSL 墙 · 识别后填卡".to_string()
        } else {
            format!(
                "QSL 墙 · {}/{} · {}{}",
                filled,
                QSL_SLOTS,
                if info.identified {
                    "已抄收"
                } else {
                    "收听记录"
                },
                if info.log_count > QSL_SLOTS {
                    format!(" +{}", info.log_count - QSL_SLOTS)
                } else {
                    String::new()
                }
            )
        },
        FontId::monospace(8.0),
        Color32::from_rgb(150, 137, 118),
    );
}

fn draw_clock(
    painter: &egui::Painter,
    rect: Rect,
    w: f32,
    h: f32,
    now: OffsetDateTime,
    night: bool,
) {
    let center = pos2(rect.left() + w * 0.46, rect.top() + h * 0.20);
    let radius = h * 0.075;
    painter.circle_filled(
        center,
        radius + 2.0,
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
    painter.circle_filled(center, 2.0, Color32::from_rgb(70, 60, 50));
    painter.line_segment(
        [center, center + vec2(0.0, -radius * 0.55)],
        Stroke::new(1.2, Color32::from_rgb(60, 52, 44)),
    );
    painter.line_segment(
        [center, center + vec2(radius * 0.35, radius * 0.15)],
        Stroke::new(1.2, Color32::from_rgb(60, 52, 44)),
    );
    painter.text(
        pos2(center.x, center.y + radius + 3.0),
        egui::Align2::CENTER_TOP,
        format!("{:02}:{:02} UTC", now.hour(), now.minute()),
        FontId::monospace(8.0),
        Color32::from_rgb(155, 145, 130),
    );
}

fn radio_rect(rect: Rect, w: f32, h: f32) -> Rect {
    let desk_top = rect.top() + h * 0.61;
    Rect::from_min_size(
        pos2(rect.left() + w * 0.075, desk_top + h * 0.075),
        vec2(w * 0.18, h * 0.13),
    )
}

fn draw_desk(painter: &egui::Painter, rect: Rect, w: f32, h: f32, info: &RoomInfo, night: bool) {
    let desk_top = rect.top() + h * 0.61;
    let desk = Rect::from_min_max(
        pos2(rect.left() + w * 0.04, desk_top),
        pos2(rect.left() + w * 0.54, rect.top() + h * 0.80),
    );
    painter.rect_filled(desk, 0.0, Color32::from_rgb(57, 39, 29));
    painter.line_segment(
        [
            pos2(desk.left(), desk.top()),
            pos2(desk.right(), desk.top()),
        ],
        Stroke::new(2.0, Color32::from_rgb(94, 70, 51)),
    );
    painter.rect_filled(
        Rect::from_min_max(
            pos2(desk.left(), desk.top() + h * 0.03),
            pos2(desk.right(), desk.top() + h * 0.06),
        ),
        0.0,
        Color32::from_rgb(76, 53, 38),
    );

    let radio = radio_rect(rect, w, h);
    painter.rect_filled(radio, 2.0, Color32::from_rgb(26, 28, 30));
    painter.rect_stroke(
        radio,
        2.0,
        Stroke::new(1.0, Color32::from_rgb(102, 92, 72)),
        egui::StrokeKind::Inside,
    );
    let screen = Rect::from_min_size(
        pos2(radio.left() + 5.0, radio.top() + 5.0),
        vec2(radio.width() * 0.58, radio.height() * 0.52),
    );
    painter.rect_filled(screen, 1.0, Color32::from_rgb(17, 32, 23));
    painter.text(
        screen.center(),
        egui::Align2::CENTER_CENTER,
        format!("{:.1}", info.freq_hz as f32 / 1000.0),
        FontId::monospace(9.0),
        Color32::from_rgb(120, 230, 150),
    );
    for i in 0..2 {
        painter.circle_filled(
            pos2(radio.right() - 12.0 - i as f32 * 12.0, radio.bottom() - 9.0),
            3.5,
            Color32::from_rgb(130, 115, 88),
        );
    }
    painter.text(
        pos2(desk.left() + w * 0.035, desk.top() + h * 0.025),
        egui::Align2::LEFT_BOTTOM,
        if info.identified {
            &info.station_name
        } else {
            "未知信号"
        },
        FontId::monospace(9.0),
        Color32::from_rgb(180, 165, 135),
    );

    let lamp = pos2(desk.left() + w * 0.26, desk.top() - h * 0.03);
    painter.circle_filled(lamp, h * 0.025, Color32::from_rgb(240, 200, 120));
    painter.circle_filled(
        lamp,
        h * 0.11,
        Color32::from_rgba_unmultiplied(240, 190, 100, 18),
    );
    painter.line_segment(
        [lamp, pos2(lamp.x, lamp.y + h * 0.12)],
        Stroke::new(1.5, Color32::from_rgb(120, 100, 80)),
    );
    if night {
        painter.circle_filled(
            lamp,
            h * 0.03,
            Color32::from_rgba_unmultiplied(255, 210, 120, 20),
        );
    }

    painter.text(
        pos2(rect.left() + w * 0.04, rect.bottom() - 6.0),
        egui::Align2::LEFT_BOTTOM,
        format!("Lv{} · 已识别 {} 台", info.level, info.log_count),
        FontId::monospace(9.0),
        Color32::from_rgb(145, 135, 120),
    );
}

fn draw_cat(painter: &egui::Painter, rect: Rect, w: f32, h: f32, night: bool) {
    let base = pos2(rect.left() + w * 0.60, rect.top() + h * 0.93);
    let body = if night {
        Color32::from_rgb(50, 42, 38)
    } else {
        Color32::from_rgb(92, 72, 56)
    };
    painter.add(Shape::convex_polygon(
        vec![
            base,
            pos2(base.x + w * 0.035, base.y - h * 0.09),
            pos2(base.x + w * 0.07, base.y),
        ],
        body,
        Stroke::NONE,
    ));
    painter.circle_filled(pos2(base.x + w * 0.048, base.y - h * 0.10), h * 0.026, body);
    painter.add(Shape::convex_polygon(
        vec![
            pos2(base.x + w * 0.032, base.y - h * 0.115),
            pos2(base.x + w * 0.038, base.y - h * 0.145),
            pos2(base.x + w * 0.046, base.y - h * 0.118),
        ],
        body,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![
            pos2(base.x + w * 0.050, base.y - h * 0.118),
            pos2(base.x + w * 0.060, base.y - h * 0.145),
            pos2(base.x + w * 0.064, base.y - h * 0.112),
        ],
        body,
        Stroke::NONE,
    ));
    painter.circle_filled(
        pos2(base.x + w * 0.041, base.y - h * 0.102),
        1.1,
        Color32::from_rgb(220, 200, 140),
    );
    painter.circle_filled(
        pos2(base.x + w * 0.055, base.y - h * 0.102),
        1.1,
        Color32::from_rgb(220, 200, 140),
    );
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
