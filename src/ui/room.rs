//! Programmatic placeholder for the 2D room scene.
//!
//! The final art will be hand-drawn by the project author. Until then this draws
//! a flat, readable room strip (wall, window, desk, radio, lamp, QSL cards) so
//! layout and interaction work can proceed without any third-party assets.

use bevy_egui::egui;
use egui::{Color32, FontId, Rect, Shape, Stroke, pos2, vec2};
use time::OffsetDateTime;

pub fn show(ui: &mut egui::Ui, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let w = rect.width();
    let h = rect.height();

    // Wall + floor.
    painter.rect_filled(rect, 0.0, Color32::from_rgb(22, 26, 34));
    let floor_top = rect.top() + h * 0.74;
    painter.rect_filled(
        Rect::from_min_max(pos2(rect.left(), floor_top), rect.max),
        0.0,
        Color32::from_rgb(44, 35, 28),
    );
    for i in 1..6 {
        let y = floor_top + h * 0.26 * i as f32 / 6.0;
        painter.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, Color32::from_rgb(54, 43, 34)),
        );
    }

    draw_qsl_wall(&painter, rect, w, h);
    draw_window(&painter, rect, w, h);
    draw_desk(&painter, rect, w, h);

    painter.text(
        pos2(rect.right() - 6.0, rect.bottom() - 4.0),
        egui::Align2::RIGHT_BOTTOM,
        "2D 房间占位 · 待手绘素材",
        FontId::monospace(9.0),
        Color32::from_rgb(120, 128, 120),
    );
}

fn draw_qsl_wall(painter: &egui::Painter, rect: Rect, w: f32, h: f32) {
    let x0 = rect.left() + w * 0.05;
    let y0 = rect.top() + h * 0.10;
    for i in 0..3 {
        let card = Rect::from_min_size(
            pos2(x0 + i as f32 * w * 0.09, y0 + (i % 2) as f32 * h * 0.07),
            vec2(w * 0.07, h * 0.14),
        );
        painter.rect_filled(card, 1.0, Color32::from_rgb(216, 208, 186));
        painter.rect_stroke(
            card,
            1.0,
            Stroke::new(1.0, Color32::from_rgb(90, 80, 66)),
            egui::StrokeKind::Inside,
        );
        painter.line_segment(
            [
                pos2(card.left() + 3.0, card.top() + 8.0),
                pos2(card.right() - 3.0, card.top() + 8.0),
            ],
            Stroke::new(1.0, Color32::from_rgb(120, 110, 96)),
        );
    }
}

fn draw_window(painter: &egui::Painter, rect: Rect, w: f32, h: f32) {
    let win = Rect::from_min_max(
        pos2(rect.left() + w * 0.58, rect.top() + h * 0.08),
        pos2(rect.left() + w * 0.94, rect.top() + h * 0.66),
    );
    painter.rect_filled(win, 2.0, Color32::from_rgb(70, 58, 48));

    let hour =
        OffsetDateTime::now_utc().hour() as f32 + OffsetDateTime::now_utc().minute() as f32 / 60.0;
    let (top, bottom) = sky_colors(hour);
    let inner = win.shrink(5.0);
    for i in 0..12 {
        let t0 = i as f32 / 12.0;
        let t1 = (i + 1) as f32 / 12.0;
        let y0 = inner.top() + inner.height() * t0;
        let y1 = inner.top() + inner.height() * t1;
        painter.rect_filled(
            Rect::from_min_max(pos2(inner.left(), y0), pos2(inner.right(), y1)),
            0.0,
            lerp_color(top, bottom, (t0 + t1) * 0.5),
        );
    }

    if hour < 6.0 || hour > 19.0 {
        for i in 0..24 {
            let x = inner.left() + ((i * 37 + 11) % 97) as f32 / 97.0 * inner.width();
            let y = inner.top() + ((i * 53 + 7) % 61) as f32 / 61.0 * inner.height() * 0.55;
            painter.circle_filled(pos2(x, y), 1.0, Color32::from_rgb(220, 225, 240));
        }
        painter.circle_filled(
            pos2(
                inner.left() + inner.width() * 0.72,
                inner.top() + inner.height() * 0.24,
            ),
            inner.height() * 0.07,
            Color32::from_rgb(235, 232, 210),
        );
    } else {
        let t = ((hour - 6.0) / 13.0).clamp(0.0, 1.0);
        let sun_x = inner.left() + inner.width() * (0.12 + t * 0.76);
        let sun_y =
            inner.bottom() - inner.height() * (0.18 + (t * std::f32::consts::PI).sin() * 0.55);
        painter.circle_filled(
            pos2(sun_x, sun_y),
            inner.height() * 0.08,
            Color32::from_rgb(255, 226, 150),
        );
    }

    // Hills + antenna silhouette.
    let hill = [
        pos2(inner.left(), inner.bottom()),
        pos2(inner.right(), inner.bottom()),
        pos2(inner.right(), inner.bottom() - inner.height() * 0.22),
        pos2(inner.left(), inner.bottom() - inner.height() * 0.14),
    ];
    painter.add(Shape::convex_polygon(
        hill.to_vec(),
        Color32::from_rgb(30, 44, 44),
        Stroke::NONE,
    ));
    let tower_x = inner.right() - inner.width() * 0.18;
    let tower_top = inner.top() + inner.height() * 0.18;
    painter.line_segment(
        [
            pos2(tower_x, inner.bottom() - inner.height() * 0.18),
            pos2(tower_x, tower_top),
        ],
        Stroke::new(1.5, Color32::from_rgb(18, 22, 24)),
    );
    painter.line_segment(
        [
            pos2(tower_x - 6.0, tower_top + 10.0),
            pos2(tower_x + 6.0, tower_top + 10.0),
        ],
        Stroke::new(1.0, Color32::from_rgb(18, 22, 24)),
    );

    // Frame crossbars.
    painter.line_segment(
        [
            pos2(win.center().x, win.top()),
            pos2(win.center().x, win.bottom()),
        ],
        Stroke::new(4.0, Color32::from_rgb(78, 64, 52)),
    );
    painter.line_segment(
        [
            pos2(win.left(), win.top() + win.height() * 0.45),
            pos2(win.right(), win.top() + win.height() * 0.45),
        ],
        Stroke::new(4.0, Color32::from_rgb(78, 64, 52)),
    );
}

fn draw_desk(painter: &egui::Painter, rect: Rect, w: f32, h: f32) {
    let desk_top = rect.top() + h * 0.66;
    let desk = Rect::from_min_max(
        pos2(rect.left() + w * 0.10, desk_top),
        pos2(rect.left() + w * 0.56, rect.top() + h * 0.80),
    );
    painter.rect_filled(desk, 0.0, Color32::from_rgb(66, 48, 36));
    painter.line_segment(
        [
            pos2(desk.left(), desk.top()),
            pos2(desk.right(), desk.top()),
        ],
        Stroke::new(2.0, Color32::from_rgb(96, 72, 52)),
    );

    // Radio chassis.
    let radio = Rect::from_min_size(
        pos2(desk.left() + w * 0.03, desk.top() + h * 0.02),
        vec2(w * 0.22, h * 0.11),
    );
    painter.rect_filled(radio, 2.0, Color32::from_rgb(28, 30, 32));
    painter.rect_stroke(
        radio,
        2.0,
        Stroke::new(1.0, Color32::from_rgb(90, 84, 70)),
        egui::StrokeKind::Inside,
    );
    let screen = Rect::from_min_size(
        pos2(radio.left() + 5.0, radio.top() + 5.0),
        vec2(radio.width() * 0.55, radio.height() * 0.55),
    );
    painter.rect_filled(screen, 1.0, Color32::from_rgb(20, 34, 24));
    painter.text(
        screen.center(),
        egui::Align2::CENTER_CENTER,
        "6030.0",
        FontId::monospace(9.0),
        Color32::from_rgb(120, 230, 150),
    );
    for i in 0..2 {
        painter.circle_filled(
            pos2(radio.right() - 12.0 - i as f32 * 12.0, radio.bottom() - 8.0),
            3.5,
            Color32::from_rgb(120, 110, 90),
        );
    }

    // Lamp + pool of light.
    let lamp = pos2(desk.left() + w * 0.30, desk.top() - h * 0.02);
    painter.circle_filled(lamp, h * 0.025, Color32::from_rgb(240, 200, 120));
    painter.circle_filled(
        lamp,
        h * 0.09,
        Color32::from_rgba_unmultiplied(240, 190, 100, 16),
    );
    painter.line_segment(
        [lamp, pos2(lamp.x, lamp.y + h * 0.10)],
        Stroke::new(1.5, Color32::from_rgb(120, 100, 80)),
    );

    // Mug + notebook.
    painter.circle_filled(
        pos2(desk.left() + w * 0.37, desk.top() + h * 0.05),
        h * 0.018,
        Color32::from_rgb(190, 170, 150),
    );
    painter.rect_filled(
        Rect::from_min_size(
            pos2(desk.left() + w * 0.16, desk.top() + h * 0.055),
            vec2(w * 0.08, h * 0.05),
        ),
        1.0,
        Color32::from_rgb(180, 176, 160),
    );
}

fn sky_colors(hour: f32) -> (Color32, Color32) {
    if (5.0..7.0).contains(&hour) {
        (
            Color32::from_rgb(40, 52, 90),
            Color32::from_rgb(240, 170, 120),
        )
    } else if (7.0..17.0).contains(&hour) {
        (
            Color32::from_rgb(70, 130, 190),
            Color32::from_rgb(190, 220, 235),
        )
    } else if (17.0..19.5).contains(&hour) {
        (
            Color32::from_rgb(60, 50, 90),
            Color32::from_rgb(235, 120, 80),
        )
    } else {
        (Color32::from_rgb(6, 9, 26), Color32::from_rgb(36, 46, 78))
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}
