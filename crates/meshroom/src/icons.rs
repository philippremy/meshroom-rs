//! Meshroom's icons: the Material Icons font it ships, under the Apache License
//! 2.0 (`assets/MaterialIcons-LICENSE.txt`). Codepoints are read from the font,
//! as upstream's `materialIcons.py` does.

use std::sync::Arc;

use eframe::egui;

pub const ACCOUNT_TREE: &str = "\u{e97a}";
pub const BUILD: &str = "\u{e869}";
pub const CENTER_FOCUS_STRONG: &str = "\u{e3b4}";
pub const FULLSCREEN: &str = "\u{e5d0}";
pub const GRID_OFF: &str = "\u{e3eb}";
pub const GRID_ON: &str = "\u{e3ec}";
pub const IMAGE: &str = "\u{e3f4}";
pub const IMAGE_NOT_SUPPORTED: &str = "\u{f116}";
pub const LOCK: &str = "\u{e897}";
pub const PHOTO_LIBRARY: &str = "\u{e413}";
pub const REFRESH: &str = "\u{e5d5}";
pub const TUNE: &str = "\u{e429}";
pub const VIDEOCAM: &str = "\u{e04b}";
pub const VIDEOCAM_OFF: &str = "\u{e04c}";

const FONT: &[u8] = include_bytes!("../assets/MaterialIcons-Regular.ttf");

/// The icon font, its glyphs lowered onto the middle of capital letters:
/// measured, they stood 0.14 of the font size too high.
fn font() -> egui::FontData {
    egui::FontData::from_static(FONT).tweak(egui::FontTweak {
        y_offset_factor: 0.14,
        ..Default::default()
    })
}

/// Adds the icons after the text fonts, so that any text can hold them.
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("icons".into(), Arc::new(font()));
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("icons".into());
    }
    ctx.set_fonts(fonts);
}

/// An icon and a word after it.
pub fn with(icon: &str, text: &str) -> String {
    format!("{icon} {text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_in_the_font() {
        let mut definitions = egui::FontDefinitions::empty();
        definitions
            .font_data
            .insert("icons".into(), Arc::new(egui::FontData::from_static(FONT)));
        let only = egui::FontFamily::Name("icons".into());
        definitions
            .families
            .insert(only.clone(), vec!["icons".into()]);
        let mut fonts = egui::epaint::text::Fonts::new(Default::default(), definitions);
        let font = egui::FontId::new(14.0, only);
        for icon in [
            ACCOUNT_TREE,
            BUILD,
            CENTER_FOCUS_STRONG,
            FULLSCREEN,
            GRID_OFF,
            GRID_ON,
            IMAGE,
            IMAGE_NOT_SUPPORTED,
            LOCK,
            PHOTO_LIBRARY,
            REFRESH,
            TUNE,
            VIDEOCAM,
            VIDEOCAM_OFF,
        ] {
            let c = icon.chars().next().unwrap();
            assert!(fonts.has_glyph(&font, c), "{:x}", c as u32);
        }
    }
}
