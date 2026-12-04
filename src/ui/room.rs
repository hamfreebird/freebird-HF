//! M3.5 hand-drawn room scene.
//!
//! The window artwork is the author's `assets/images/windows.png`; the wall,
//! desk, radio, lamp and QSL wall are drawn programmatically until the matching
//! hand-drawn props arrive.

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

pub fn load_window_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let bytes = fs::read("assets/images/windows.png").ok()?;
    let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    let color =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], image.as_raw());
    Some(ctx.load_texture("room-window", color, TextureOptions::LINEAR))
}

pub fn show(ui: &mut egui::Ui, height: f32, texture: Option<&TextureHandle>, info: &RoomInfo) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let w = rect.width();
    let h = rect.height();

    let now = OffsetDateTime::now_utc();
    let hour = now.hour() as f32 + now.minute() as f32 / 60.0;
    let night = !(6.0..18.5).contains(&hour);
    let dusk = (17.0..19.5).contains(&hour) || (5.0..7.0).contains(&hour);

    let wall = if night {
        Color32::from_rgb(27, 28, 33)
    } else if dusk {
        Color32::from_rgb(76, 62, 62)
    } else {
        Color32::from_rgb(74, 67, 58)
    };
    painter.rect_filled(rect, 0.0, wall);

    // Wall wash and floorboards.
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
    painter.line_segment(
        [
            pos2(rect.left() + w * 0.04, floor_top),
            pos2(rect.right(), floor_top),
        ],
        Stroke::new(3.0, Color32::from_rgb(35, 27, 22)),
    );

    draw_qsl_wall(&painter, rect, w, h, info, night);
    draw_clock(&painter, rect, w, h, now, night);
    draw_window(&painter, rect, w, h, texture, night, dusk);
    draw_desk(&painter, rect, w, h, info, night);
    draw_cat(&painter, rect, w, h, night);

    let window = window_rect(rect, w, h);
    ui.interact(window, ui.id().with("room-window"), egui::Sense::hover())
        .on_hover_text(format!(
            "窗外 · {} · {:02}:{:02} UTC · 屋顶与八木天线",
            if night {
                "夜晚"
            } else if dusk {
                "黄昏"
            } else {
                "白天"
            },
            now.hour(),
            now.minute()
        ));
    let qsl = Rect::from_min_max(
        pos2(rect.left() + w * 0.035, rect.top() + h * 0.06),
        pos2(rect.left() + w * 0.28, rect.top() + h * 0.41),
    );
    ui.interact(qsl, ui.id().with("room-qsl"), egui::Sense::hover())
        .on_hover_text(format!(
            "QSL 墙 · 已识别 {} 台；更多卡片会钉上来",
            info.log_count
        ));
    let radio = radio_rect(rect, w, h);
    ui.interact(radio, ui.id().with("room-radio"), egui::Sense::hover())
        .on_hover_text(format!(
            "{:.1} kHz · {}",
            info.freq_hz as f32 / 1000.0,
            info.station_name
        ));
    let cat = Rect::from_min_max(
        pos2(rect.left() + w * 0.56, rect.top() + h * 0.72),
        pos2(rect.left() + w * 0.68, rect.top() + h * 0.98),
    );
    ui.interact(cat, ui.id().with("room-cat"), egui::Sense::hover())
        .on_hover_text("猫在打盹。别吵。");

    painter.text(
        pos2(rect.right() - 6.0, rect.bottom() - 4.0),
        egui::Align2::RIGHT_BOTTOM,
        "手绘窗景 · 其余道具占位",
        FontId::monospace(9.0),
        Color32::from_rgb(135, 125, 112),
    );
}

fn draw_qsl_wall(
    painter: &egui::Painter,
    rect: Rect,
    w: f32,
    h: f32,
    info: &RoomInfo,
    night: bool,
) {
    let x0 = rect.left() + w * 0.045;
    let y0 = rect.top() + h * 0.10;
    let cards = info.log_count.min(4);
    for i in 0..4 {
        let card = Rect::from_min_size(
            pos2(x0 + i as f32 * w * 0.055, y0 + (i % 2) as f32 * h * 0.07),
            vec2(w * 0.043, h * 0.14),
        );
        let fill = if i < cards {
            if night {
                Color32::from_rgb(105, 98, 84)
            } else {
                Color32::from_rgb(205, 194, 168)
            }
        } else if night {
            Color32::from_rgb(45, 43, 40)
        } else {
            Color32::from_rgb(95, 84, 68)
        };
        painter.rect_filled(card, 1.0, fill);
        painter.rect_stroke(
            card,
            1.0,
            Stroke::new(1.0, Color32::from_rgb(65, 57, 48)),
            egui::StrokeKind::Inside,
        );
        painter.circle_filled(
            card.center_top() + vec2(0.0, 2.0),
            1.5,
            Color32::from_rgb(150, 120, 80),
        );
    }
    painter.text(
        pos2(x0, y0 + h * 0.29),
        egui::Align2::LEFT_TOP,
        if cards == 0 {
            "QSL 墙 · 识别后钉上卡片"
        } else {
            "QSL 墙 · 收听记录"
        },
        FontId::monospace(8.0),
        Color32::from_rgb(145, 135, 120),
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

fn window_rect(rect: Rect, w: f32, h: f32) -> Rect {
    let side = (h * 0.95).min(w * 0.32);
    Rect::from_min_size(
        pos2(rect.right() - side - w * 0.025, rect.top() + h * 0.05),
        vec2(side, side),
    )
}

fn radio_rect(rect: Rect, w: f32, h: f32) -> Rect {
    let desk_top = rect.top() + h * 0.61;
    Rect::from_min_size(
        pos2(rect.left() + w * 0.075, desk_top + h * 0.075),
        vec2(w * 0.18, h * 0.13),
    )
}
fn draw_window(
    painter: &egui::Painter,
    rect: Rect,
    w: f32,
    h: f32,
    texture: Option<&TextureHandle>,
    night: bool,
    dusk: bool,
) {
    let window = window_rect(rect, w, h);
    let side = window.width();
    painter.rect_filled(window.expand(5.0), 2.0, Color32::from_rgb(20, 18, 17));
    if let Some(texture) = texture {
        let uv = Rect::from_min_max(pos2(0.055, 0.02), pos2(0.945, 0.89));
        let tint = if night {
            Color32::from_rgb(92, 105, 135)
        } else if dusk {
            Color32::from_rgb(205, 170, 160)
        } else {
            Color32::WHITE
        };
        painter.image(texture.id(), window, uv, tint);
        if night {
            let glass = window.shrink(side * 0.09);
            painter.rect_filled(glass, 0.0, Color32::from_rgba_unmultiplied(16, 22, 44, 95));
            for i in 0..12 {
                let x = glass.left() + ((i * 29 + 13) % 83) as f32 / 83.0 * glass.width();
                let y = glass.top() + ((i * 41 + 7) % 47) as f32 / 47.0 * glass.height() * 0.45;
                painter.circle_filled(pos2(x, y), 0.9, Color32::from_rgb(220, 220, 195));
            }
            painter.circle_filled(
                pos2(
                    glass.left() + glass.width() * 0.72,
                    glass.top() + glass.height() * 0.18,
                ),
                side * 0.035,
                Color32::from_rgb(230, 226, 200),
            );
        }
    } else {
        painter.rect_filled(
            window,
            1.0,
            if night {
                Color32::from_rgb(10, 16, 30)
            } else {
                Color32::from_rgb(120, 160, 190)
            },
        );
        painter.line_segment(
            [
                pos2(window.center().x, window.top()),
                pos2(window.center().x, window.bottom()),
            ],
            Stroke::new(3.0, Color32::from_rgb(80, 70, 58)),
        );
        painter.line_segment(
            [
                pos2(window.left(), window.center().y),
                pos2(window.right(), window.center().y),
            ],
            Stroke::new(3.0, Color32::from_rgb(80, 70, 58)),
        );
    }
    // Curtain edges and sill.
    painter.rect_filled(
        Rect::from_min_size(
            pos2(window.left() - side * 0.035, window.top()),
            vec2(side * 0.035, side * 0.9),
        ),
        0.0,
        Color32::from_rgb(88, 55, 58),
    );
    painter.rect_filled(
        Rect::from_min_size(
            pos2(window.right(), window.top()),
            vec2(side * 0.035, side * 0.9),
        ),
        0.0,
        Color32::from_rgb(88, 55, 58),
    );
    painter.rect_filled(
        Rect::from_min_size(
            pos2(window.left() - 8.0, window.bottom() + 2.0),
            vec2(window.width() + 16.0, 5.0),
        ),
        0.0,
        Color32::from_rgb(94, 77, 61),
    );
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

    // Radio chassis.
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

    // Lamp + pool of light.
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

    // Notebook, mug, key.
    painter.rect_filled(
        Rect::from_min_size(
            pos2(desk.left() + w * 0.14, desk.top() + h * 0.11),
            vec2(w * 0.06, h * 0.045),
        ),
        1.0,
        Color32::from_rgb(175, 168, 148),
    );
    painter.circle_filled(
        pos2(desk.left() + w * 0.34, desk.top() + h * 0.10),
        h * 0.016,
        Color32::from_rgb(175, 150, 130),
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
    fn hand_drawn_window_is_available() {
        let image = image::open("assets/images/windows.png").expect("room window asset");
        assert_eq!(image.width(), 1024);
        assert_eq!(image.height(), 1024);
    }
}
