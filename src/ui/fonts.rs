//! CJK font loading for egui.
//!
//! M1 uses a bundled font when present, otherwise falls back to common Windows
//! Chinese fonts. A redistributable subset is planned for M3.5.

use std::path::PathBuf;

use bevy::log::{info, warn};
use bevy_egui::egui;

const BUNDLED: &str = "assets/fonts/NotoSansSC-Regular.ttf";
const WINDOWS_FONTS: &[&str] = &["simhei.ttf", "Deng.ttf", "msyh.ttc", "simsun.ttc"];

pub fn install(ctx: &egui::Context) -> bool {
    let mut candidates = vec![PathBuf::from(BUNDLED)];
    if let Ok(windir) = std::env::var("WINDIR") {
        for name in WINDOWS_FONTS {
            candidates.push(PathBuf::from(&windir).join("Fonts").join(name));
        }
    }

    for path in candidates {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("cjk".to_owned(), egui::FontData::from_owned(bytes).into());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, "cjk".to_owned());
        }
        ctx.set_fonts(fonts);
        info!("CJK font loaded: {}", path.display());
        return true;
    }

    warn!("no CJK font found; Chinese text may render as boxes");
    false
}
