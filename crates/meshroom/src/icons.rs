//! Meshroom's icons: the Material Icons font it ships, under the Apache License
//! 2.0 (`assets/MaterialIcons-LICENSE.txt`). Codepoints are read from the font,
//! as upstream's `materialIcons.py` does.

use eframe::egui;

pub const ACCOUNT_TREE: &str = "\u{e97a}";
pub const ADD: &str = "\u{e145}";
pub const BUILD: &str = "\u{e869}";
pub const CAMERA: &str = "\u{e3af}";
pub const CENTER_FOCUS_STRONG: &str = "\u{e3b4}";
pub const CLEAR: &str = "\u{e14c}";
pub const CONTENT_COPY: &str = "\u{e14d}";
pub const DELETE: &str = "\u{e872}";
pub const FIBER_MANUAL_RECORD: &str = "\u{e061}";
pub const FOLDER_OPEN: &str = "\u{e2c8}";
pub const FULLSCREEN: &str = "\u{e5d0}";
pub const GRID_OFF: &str = "\u{e3eb}";
pub const GRID_ON: &str = "\u{e3ec}";
pub const IMAGE: &str = "\u{e3f4}";
pub const IMAGE_NOT_SUPPORTED: &str = "\u{f116}";
pub const INFO_OUTLINE: &str = "\u{e88f}";
pub const ISO: &str = "\u{e3f6}";
pub const LINK: &str = "\u{e157}";
pub const LINK_OFF: &str = "\u{e16f}";
pub const NAVIGATE_BEFORE: &str = "\u{e408}";
pub const NAVIGATE_NEXT: &str = "\u{e409}";
pub const PAUSE_CIRCLE: &str = "\u{e1a2}";
pub const PHOTO_LIBRARY: &str = "\u{e413}";
pub const PLAY_CIRCLE: &str = "\u{e1c4}";
pub const REDO: &str = "\u{e15a}";
pub const REFRESH: &str = "\u{e5d5}";
pub const REPEAT: &str = "\u{e040}";
pub const RESTART_ALT: &str = "\u{f053}";
pub const SAVE: &str = "\u{e161}";
pub const SAVE_AS: &str = "\u{eb60}";
pub const SCATTER_PLOT: &str = "\u{e268}";
pub const SEARCH: &str = "\u{e8b6}";
pub const SETTINGS: &str = "\u{e8b8}";
pub const SHUTTER_SPEED: &str = "\u{e43d}";
pub const SYNC: &str = "\u{e627}";
pub const TIMELINE: &str = "\u{e922}";
pub const TUNE: &str = "\u{e429}";
pub const UNDO: &str = "\u{e166}";
pub const VIDEOCAM: &str = "\u{e04b}";
pub const VIDEOCAM_OFF: &str = "\u{e04c}";

const FONT: &[u8] = include_bytes!("../assets/MaterialIcons-Regular.ttf");

/// The icon font, its glyphs lowered onto the middle of capital letters:
/// measured, they stood 0.14 of the font size too high.
pub fn font() -> egui::FontData {
    egui::FontData::from_static(FONT).tweak(egui::FontTweak {
        y_offset_factor: 0.14,
        ..Default::default()
    })
}

/// An icon and a word after it.
pub fn with(icon: &str, text: &str) -> String {
    format!("{icon} {text}")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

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
            ADD,
            BUILD,
            CAMERA,
            CENTER_FOCUS_STRONG,
            CLEAR,
            CONTENT_COPY,
            DELETE,
            FIBER_MANUAL_RECORD,
            FOLDER_OPEN,
            FULLSCREEN,
            GRID_OFF,
            GRID_ON,
            IMAGE,
            IMAGE_NOT_SUPPORTED,
            INFO_OUTLINE,
            ISO,
            LINK,
            LINK_OFF,
            NAVIGATE_BEFORE,
            NAVIGATE_NEXT,
            PAUSE_CIRCLE,
            PHOTO_LIBRARY,
            PLAY_CIRCLE,
            REDO,
            REFRESH,
            REPEAT,
            RESTART_ALT,
            SAVE,
            SAVE_AS,
            SCATTER_PLOT,
            SEARCH,
            SETTINGS,
            SHUTTER_SPEED,
            SYNC,
            TIMELINE,
            TUNE,
            UNDO,
            VIDEOCAM,
            VIDEOCAM_OFF,
        ] {
            let c = icon.chars().next().unwrap();
            assert!(fonts.has_glyph(&font, c), "{:x}", c as u32);
        }
    }
}
