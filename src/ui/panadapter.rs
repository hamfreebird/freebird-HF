//! Panadapter + waterfall drawing.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use bevy_egui::egui;
use egui::{
    Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, pos2, vec2,
};

use crate::dsp::Snapshot;
use crate::radio::{IQ_SAMPLE_RATE, RadioState, SPECTRUM_BINS};

const DB_MIN: f32 = -120.0;
const DB_MAX: f32 = -60.0;
const WATERFALL_H: usize = 512;

pub struct Panadapter {
    texture: Option<TextureHandle>,
    cursor: usize,
    last_row: Instant,
    drag_anchor: Option<(f32, u64)>,
    pub auto_range: bool,
    pub contrast: f32,
    pub row_interval: Duration,
    pub paused: bool,
}

impl Default for Panadapter {
    fn default() -> Self {
        Self {
            texture: None,
            cursor: 0,
            last_row: Instant::now(),
            drag_anchor: None,
            auto_range: true,
            contrast: 1.0,
            row_interval: Duration::from_millis(33),
            paused: false,
        }
    }
}

impl Panadapter {
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        snap: &Snapshot,
        radio: &RadioState,
        spectrum_h: f32,
        waterfall_h: f32,
        known: &HashSet<u64>,
        interactive: bool,
    ) {
        self.spectrum(ui, snap, radio, spectrum_h, known, interactive);
        ui.add_space(4.0);
        self.waterfall(ui, snap, radio, waterfall_h);
    }

    fn spectrum(
        &mut self,
        ui: &mut egui::Ui,
        snap: &Snapshot,
        radio: &RadioState,
        height: f32,
        known: &HashSet<u64>,
        interactive: bool,
    ) {
        let width = ui.available_width();
        let sense = if interactive {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 2.0, Color32::from_rgb(6, 10, 16));

        let floor = snap.noise_floor_db;
        let (db_min, db_max) = if self.auto_range {
            (floor - 30.0, floor + 45.0)
        } else {
            (DB_MIN, DB_MAX)
        };
        let db_to_y = |db: f32| {
            let t = ((db - db_min) / (db_max - db_min)).clamp(0.0, 1.0);
            rect.bottom() - t * rect.height()
        };

        // Horizontal dB grid, spacing follows the visible range.
        let grid_step = if db_max - db_min > 90.0 { 20.0 } else { 10.0 };
        let mut grid_db = (db_min / grid_step).ceil() * grid_step;
        while grid_db <= db_max {
            let y = db_to_y(grid_db);
            painter.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0, Color32::from_rgb(22, 30, 40)),
            );
            painter.text(
                pos2(rect.left() + 4.0, y),
                Align2::LEFT_BOTTOM,
                format!("{grid_db:.0}"),
                FontId::monospace(9.0),
                Color32::from_rgb(90, 100, 110),
            );
            grid_db += grid_step;
        }

        // Noise floor fill (vertical lines are cheap and robust).
        let bins = &snap.spectrum_db;
        if bins.len() >= 2 {
            for (i, &db) in bins.iter().enumerate() {
                let x = rect.left() + (i as f32 + 0.5) / bins.len() as f32 * rect.width();
                let y = db_to_y(db);
                let t = ((db - db_min) / (db_max - db_min)).clamp(0.0, 1.0);
                let color = Color32::from_rgba_unmultiplied(
                    30,
                    (80.0 + 130.0 * t) as u8,
                    (130.0 + 80.0 * t) as u8,
                    110,
                );
                painter.line_segment(
                    [pos2(x, rect.bottom()), pos2(x, y)],
                    Stroke::new(1.5, color),
                );
            }
            let points: Vec<Pos2> = bins
                .iter()
                .enumerate()
                .map(|(i, &db)| {
                    pos2(
                        rect.left() + (i as f32 + 0.5) / bins.len() as f32 * rect.width(),
                        db_to_y(db),
                    )
                })
                .collect();
            painter.add(egui::Shape::line(
                points,
                Stroke::new(1.0, Color32::from_rgb(255, 210, 120)),
            ));
        }

        // Passband tint + centre marker on top of the trace.
        let span = IQ_SAMPLE_RATE as f32;
        if let Some((index, &peak)) = bins.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))
            && peak > floor + 10.0
        {
            let x = rect.left() + (index as f32 + 0.5) / bins.len() as f32 * rect.width();
            let y = db_to_y(peak);
            let freq = radio.freq_hz() as f32 - span * 0.5
                + (index as f32 + 0.5) / bins.len() as f32 * span;
            painter.circle_filled(pos2(x, y), 3.0, Color32::from_rgb(255, 245, 190));
            painter.text(
                pos2(x + 6.0, (y + 8.0).max(rect.top() + 16.0)),
                Align2::LEFT_TOP,
                format!("{:.1} kHz / {peak:.0} dB", freq / 1000.0),
                FontId::monospace(9.0),
                Color32::from_rgb(255, 235, 170),
            );
        }
        let half =
            (radio.bandwidth_hz() * 0.5 / span * rect.width()).clamp(2.0, rect.width() * 0.5);
        let center = rect.center().x;
        painter.rect_filled(
            Rect::from_min_max(
                pos2(center - half, rect.top()),
                pos2(center + half, rect.bottom()),
            ),
            0.0,
            Color32::from_rgba_unmultiplied(255, 190, 80, 10),
        );
        painter.line_segment(
            [pos2(center, rect.top()), pos2(center, rect.bottom())],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 190, 80, 80)),
        );

        // Station markers.
        for station in &snap.stations {
            if station.offset_hz.abs() > span * 0.5 {
                continue;
            }
            let x = center + station.offset_hz / span * rect.width();
            let color = if station.jammed {
                Color32::from_rgb(255, 150, 90)
            } else if station.active {
                Color32::from_rgb(120, 230, 150)
            } else {
                Color32::from_rgb(90, 120, 100)
            };
            painter.line_segment(
                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                Stroke::new(1.5, color),
            );
            if known.contains(&station.freq_hz) {
                painter.text(
                    pos2(x + 4.0, rect.top() + 4.0),
                    Align2::LEFT_TOP,
                    format!("{} · {}", station.name, station.mode.label()),
                    FontId::monospace(9.0),
                    color,
                );
            }
        }

        let span_hz = IQ_SAMPLE_RATE as f64;
        // Absolute frequency labels across the 96 kHz span.
        for (frac, align) in [
            (-1.0, Align2::LEFT_BOTTOM),
            (-0.5, Align2::CENTER_BOTTOM),
            (0.0, Align2::CENTER_BOTTOM),
            (0.5, Align2::CENTER_BOTTOM),
            (1.0, Align2::RIGHT_BOTTOM),
        ] {
            let x = center + frac * rect.width() * 0.5;
            let freq = radio.freq_hz() as f64 + frac as f64 * span_hz * 0.5;
            painter.text(
                pos2(x, rect.bottom() - 2.0),
                align,
                format!("{:.1}", freq / 1000.0),
                FontId::monospace(9.0),
                Color32::from_rgb(120, 130, 140),
            );
        }

        // Tuning interaction.
        let apply = |x: f32, base: u64, width: f32| {
            let frac = ((x - (rect.center().x - width * 0.5)) / width).clamp(0.0, 1.0) as f64;
            let freq = base as f64 - span_hz * 0.5 + frac * span_hz;
            radio.set_freq_hz(freq.round().max(0.0) as u64);
        };

        if interactive && response.drag_started() {
            self.drag_anchor = Some((rect.center().x, radio.freq_hz()));
        }
        if interactive && response.dragged() {
            if let (Some((anchor_x, base)), Some(pos)) =
                (self.drag_anchor, response.interact_pointer_pos())
            {
                let offset = ((pos.x - anchor_x) / rect.width()) as f64 * span_hz;
                radio.set_freq_hz((base as f64 + offset).round().max(0.0) as u64);
            }
        } else if interactive
            && response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            apply(pos.x, radio.freq_hz(), rect.width());
        }
        if interactive && response.drag_stopped() {
            self.drag_anchor = None;
        }

        if interactive && response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                radio.nudge_freq(if scroll > 0.0 { 1 } else { -1 });
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }

        // Hover frequency readout.
        if let Some(pos) = response.hover_pos() {
            let frac = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64;
            let freq = radio.freq_hz() as f64 - span_hz * 0.5 + frac * span_hz;
            painter.text(
                pos2(pos.x + 6.0, rect.top() + 4.0),
                Align2::LEFT_TOP,
                format!("{:.1} kHz", freq / 1000.0),
                FontId::monospace(10.0),
                Color32::from_rgb(255, 220, 150),
            );
        }
    }

    fn waterfall(&mut self, ui: &mut egui::Ui, snap: &Snapshot, radio: &RadioState, height: f32) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 2.0, Color32::BLACK);

        let contrast = self.contrast;
        let texture = self.texture.get_or_insert_with(|| {
            // Pre-fill with a plausible noise history so the first seconds are not black.
            let floor = snap.noise_floor_db;
            let mut pixels = Vec::with_capacity(SPECTRUM_BINS * WATERFALL_H);
            let mut seed = 0x9E37_79B9u32;
            for _ in 0..WATERFALL_H {
                for &db in &snap.spectrum_db {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let jitter = (seed & 0xff) as f32 / 255.0 * 4.0 - 2.0;
                    pixels.push(color_for(db + jitter, floor, contrast));
                }
            }
            let image = egui::ColorImage::new([SPECTRUM_BINS, WATERFALL_H], pixels);
            ui.ctx()
                .load_texture("waterfall", image, TextureOptions::NEAREST)
        });

        let interval = self.row_interval;
        if self.paused {
            self.last_row = Instant::now();
        } else {
            let mut rows = 0;
            while self.last_row.elapsed() >= interval && rows < 4 {
                let row = self.cursor % WATERFALL_H;
                let pixels: Vec<Color32> = snap
                    .spectrum_db
                    .iter()
                    .map(|&db| color_for(db, snap.noise_floor_db, contrast))
                    .collect();
                let image = egui::ColorImage::new([SPECTRUM_BINS, 1], pixels);
                texture.set_partial([0, row], image, TextureOptions::NEAREST);
                self.cursor = (row + 1) % WATERFALL_H;
                self.last_row += interval;
                rows += 1;
            }
        }

        // Newest row on top, history scrolling downward (classic SDR waterfall).
        let texture_id = texture.id();
        let cursor = self.cursor;
        paint_waterfall(&painter, texture_id, rect, cursor);

        // Centre and passband overlay.
        let center = rect.center().x;
        painter.line_segment(
            [pos2(center, rect.top()), pos2(center, rect.bottom())],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 200, 90, 90)),
        );
        painter.text(
            pos2(rect.left() + 6.0, rect.top() + 4.0),
            Align2::LEFT_TOP,
            format!(
                "{} · {:.1} kHz · {:.0} 行/秒",
                radio.mode().label(),
                radio.bandwidth_hz() / 1000.0,
                1000.0 / interval.as_millis().max(1) as f32
            ),
            FontId::monospace(10.0),
            Color32::from_rgb(200, 210, 200),
        );

        // Waterfall time scale: newest at top.
        let time_strip = Rect::from_min_max(pos2(rect.right() - 56.0, rect.top()), rect.max);
        painter.rect_filled(
            time_strip,
            0.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 120),
        );
        let total_seconds = WATERFALL_H as f32 * interval.as_secs_f32();
        for (i, frac) in [0.0, 0.25, 0.5, 0.75, 1.0].iter().enumerate() {
            let y = rect.top() + frac * rect.height();
            painter.text(
                pos2(rect.right() - 6.0, y + 2.0),
                Align2::RIGHT_TOP,
                if i == 0 {
                    "现在".to_string()
                } else {
                    format!("-{:.0}s", total_seconds * frac)
                },
                FontId::monospace(9.0),
                Color32::from_rgb(235, 240, 230),
            );
        }

        if self.paused {
            painter.rect_filled(
                Rect::from_center_size(rect.center(), vec2(150.0, 30.0)),
                4.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 190),
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "已暂停 · P 继续",
                FontId::monospace(12.0),
                Color32::from_rgb(255, 220, 140),
            );
        }
    }
}

fn color_for(db: f32, floor: f32, contrast: f32) -> Color32 {
    let t = ((db - (floor - 22.0)) * contrast / 50.0).clamp(0.0, 1.0);
    const STOPS: [(f32, (u8, u8, u8)); 5] = [
        (0.0, (8, 10, 30)),
        (0.25, (20, 50, 120)),
        (0.5, (0, 150, 170)),
        (0.75, (230, 190, 60)),
        (1.0, (255, 245, 210)),
    ];
    for pair in STOPS.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if t <= t1 {
            let k = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return Color32::from_rgb(
                (c0.0 as f32 + (c1.0 as f32 - c0.0 as f32) * k) as u8,
                (c0.1 as f32 + (c1.1 as f32 - c0.1 as f32) * k) as u8,
                (c0.2 as f32 + (c1.2 as f32 - c0.2 as f32) * k) as u8,
            );
        }
    }
    Color32::from_rgb(255, 245, 210)
}
fn paint_waterfall(
    painter: &egui::Painter,
    texture_id: egui::TextureId,
    rect: Rect,
    cursor: usize,
) {
    let height = WATERFALL_H as f32;
    let top_rows = cursor as f32;
    if top_rows > 0.0 {
        let split = top_rows / height;
        let dest = Rect::from_min_max(
            rect.min,
            pos2(rect.max.x, rect.min.y + rect.height() * split),
        );
        paint_flipped(painter, texture_id, dest, split, 0.0);
    }
    let bottom_rows = height - top_rows;
    if bottom_rows > 0.0 {
        let split = top_rows / height;
        let dest = Rect::from_min_max(
            pos2(rect.min.x, rect.min.y + rect.height() * split),
            rect.max,
        );
        paint_flipped(painter, texture_id, dest, 1.0, split);
    }
}

/// Draw a quad with the V axis reversed, so texture row `uv_top` appears at the
/// top and `uv_bottom` at the bottom.
fn paint_flipped(
    painter: &egui::Painter,
    texture_id: egui::TextureId,
    dest: Rect,
    uv_top: f32,
    uv_bottom: f32,
) {
    let mut mesh = egui::Mesh {
        texture_id,
        ..Default::default()
    };
    let color = Color32::WHITE;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: pos2(dest.left(), dest.top()),
        uv: pos2(0.0, uv_top),
        color,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: pos2(dest.right(), dest.top()),
        uv: pos2(1.0, uv_top),
        color,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: pos2(dest.right(), dest.bottom()),
        uv: pos2(1.0, uv_bottom),
        color,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: pos2(dest.left(), dest.bottom()),
        uv: pos2(0.0, uv_bottom),
        color,
    });
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}
