//! Meshroom's icons: the Material Icons font it ships, under the Apache License
//! 2.0 (`assets/MaterialIcons-LICENSE.txt`). Codepoints are read from the font,
//! as upstream's `materialIcons.py` does.

use std::{collections::HashMap, sync::OnceLock};

use eframe::egui;

pub const ACCOUNT_TREE: &str = "\u{e97a}";
pub const ADD: &str = "\u{e145}";
pub const ADD_PHOTO_ALTERNATE: &str = "\u{e43e}";
pub const ASSESSMENT: &str = "\u{e85c}";
pub const BUILD: &str = "\u{e869}";
pub const CAMERA: &str = "\u{e3af}";
pub const CENTER_FOCUS_STRONG: &str = "\u{e3b4}";
pub const CHECK_CIRCLE_OUTLINE: &str = "\u{e92d}";
pub const CHEVRON_RIGHT: &str = "\u{e5cc}";
pub const CLEAR: &str = "\u{e14c}";
pub const CONTENT_CUT: &str = "\u{e14e}";
pub const CONTENT_PASTE: &str = "\u{e14f}";
pub const CODE: &str = "\u{e86f}";
pub const CONTENT_COPY: &str = "\u{e14d}";
pub const DELETE: &str = "\u{e872}";
pub const DELETE_SWEEP: &str = "\u{e16c}";
pub const DESCRIPTION: &str = "\u{e873}";
pub const FILE_DOWNLOAD: &str = "\u{e2c4}";
pub const ERROR_OUTLINE: &str = "\u{e001}";
pub const EXPAND_LESS: &str = "\u{e5ce}";
pub const EXPAND_MORE: &str = "\u{e5cf}";
pub const FAVORITE: &str = "\u{e87d}";
pub const FIBER_MANUAL_RECORD: &str = "\u{e061}";
pub const FOLDER_OPEN: &str = "\u{e2c8}";
pub const FULLSCREEN: &str = "\u{e5d0}";
pub const GRID_OFF: &str = "\u{e3eb}";
pub const GRID_ON: &str = "\u{e3ec}";
pub const GRID_VIEW: &str = "\u{e9b0}";
pub const HOME: &str = "\u{e88a}";
pub const IMAGE: &str = "\u{e3f4}";
pub const IMAGE_NOT_SUPPORTED: &str = "\u{f116}";
pub const INFO_OUTLINE: &str = "\u{e88f}";
pub const ISO: &str = "\u{e3f6}";
pub const LANGUAGE: &str = "\u{e894}";
pub const LINEAR_SCALE: &str = "\u{e260}";
pub const LINK: &str = "\u{e157}";
pub const LINK_OFF: &str = "\u{e16f}";
pub const LIST: &str = "\u{e896}";
pub const NAVIGATE_BEFORE: &str = "\u{e408}";
pub const NAVIGATE_NEXT: &str = "\u{e409}";
pub const OPEN_IN_NEW: &str = "\u{e89e}";
pub const PALETTE: &str = "\u{e40a}";
pub const PAUSE_CIRCLE: &str = "\u{e1a2}";
pub const PHOTO_LIBRARY: &str = "\u{e413}";
pub const PLAY_ARROW: &str = "\u{e037}";
pub const PLAY_CIRCLE: &str = "\u{e1c4}";
pub const RADIO_BUTTON_UNCHECKED: &str = "\u{e836}";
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
pub const STOP: &str = "\u{e047}";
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

/// The icon of this name, as upstream's QML names them (`MaterialIcons[name]`):
/// for the icons that pipeline templates name in their header.
pub fn named(name: &str) -> Option<&'static str> {
    static NAMES: OnceLock<HashMap<String, String>> = OnceLock::new();
    NAMES
        .get_or_init(|| read_names(FONT).unwrap_or_default())
        .get(name)
        .map(String::as_str)
}

/// Icon names that clash in QML, renamed as upstream does.
const RENAMED: [(&str, &str); 9] = [
    ("delete", "delete_"),
    ("class", "class_"),
    ("opacity", "opacity_"),
    ("transform", "transform_"),
    ("print", "print_"),
    ("public", "public_"),
    ("password", "pwd"),
    ("wifi_password", "wifi_pwd"),
    ("try", "try_"),
];

/// The names of a ligature icon font, each with its glyph, as upstream's
/// `readMaterialIcons`: each icon is a ligature (in `GSUB`) turning the letters
/// of its name into its glyph, and `cmap` gives each glyph's codepoint. None
/// if the font is not laid out as expected.
fn read_names(data: &[u8]) -> Option<HashMap<String, String>> {
    let u16_at = |at: usize| Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let mut tables = HashMap::new();
    for i in 0..u16_at(4)? as usize {
        let record = 12 + 16 * i;
        tables.insert(data.get(record..record + 4)?, u32_at(record + 8)? as usize);
    }
    // The lowest codepoint of each glyph, from the (3, 10) format 12 subtable.
    let cmap = *tables.get(&b"cmap"[..])?;
    let mut codepoints: HashMap<u32, u32> = HashMap::new();
    for i in 0..u16_at(cmap + 2)? as usize {
        let record = cmap + 4 + 8 * i;
        let subtable = cmap + u32_at(record + 4)? as usize;
        if (u16_at(record)?, u16_at(record + 2)?) != (3, 10) || u16_at(subtable)? != 12 {
            continue;
        }
        for g in 0..u32_at(subtable + 12)? as usize {
            let group = subtable + 16 + 12 * g;
            let (start, end, glyph) = (u32_at(group)?, u32_at(group + 4)?, u32_at(group + 8)?);
            for codepoint in start..=end {
                codepoints
                    .entry(glyph + codepoint - start)
                    .or_insert(codepoint);
            }
        }
    }
    let coverage = |at: usize| -> Option<Vec<u32>> {
        let count = u16_at(at + 2)? as usize;
        if u16_at(at)? == 1 {
            return (0..count)
                .map(|i| Some(u16_at(at + 4 + 2 * i)? as u32))
                .collect();
        }
        let mut glyphs = Vec::new();
        for i in 0..count {
            let (start, end) = (u16_at(at + 4 + 6 * i)?, u16_at(at + 6 + 6 * i)?);
            glyphs.extend(start as u32..=end as u32);
        }
        Some(glyphs)
    };
    // (the glyphs of the letters of a name, the glyph of its icon)
    let gsub = *tables.get(&b"GSUB"[..])?;
    let lookups = gsub + u16_at(gsub + 8)? as usize;
    let mut ligatures: Vec<(Vec<u32>, u32)> = Vec::new();
    for i in 0..u16_at(lookups)? as usize {
        let lookup = lookups + u16_at(lookups + 2 + 2 * i)? as usize;
        for j in 0..u16_at(lookup + 4)? as usize {
            let mut kind = u16_at(lookup)?;
            let mut subtable = lookup + u16_at(lookup + 6 + 2 * j)? as usize;
            // An extension holds the actual subtable.
            if kind == 7 {
                kind = u16_at(subtable + 2)?;
                subtable += u32_at(subtable + 4)? as usize;
            }
            if kind != 4 {
                continue;
            }
            let first = coverage(subtable + u16_at(subtable + 2)? as usize)?;
            for (k, &first) in first.iter().enumerate() {
                let set = subtable + u16_at(subtable + 6 + 2 * k)? as usize;
                for m in 0..u16_at(set)? as usize {
                    let ligature = set + u16_at(set + 2 + 2 * m)? as usize;
                    let (glyph, count) = (u16_at(ligature)?, u16_at(ligature + 2)? as usize);
                    let mut letters = vec![first];
                    for c in 0..count.saturating_sub(1) {
                        letters.push(u16_at(ligature + 4 + 2 * c)? as u32);
                    }
                    ligatures.push((letters, glyph as u32));
                }
            }
        }
    }
    // By codepoint, so that a name shared by glyphs is numbered as upstream.
    ligatures.sort_by_key(|(_, glyph)| codepoints.get(glyph).copied().unwrap_or(u32::MAX));
    let mut names = HashMap::new();
    for (letters, glyph) in ligatures {
        let letters: Option<String> = letters
            .iter()
            .map(|g| codepoints.get(g).and_then(|&c| char::from_u32(c)))
            .collect();
        let (Some(mut name), Some(icon)) = (
            letters,
            codepoints.get(&glyph).and_then(|&c| char::from_u32(c)),
        ) else {
            continue;
        };
        if let Some((_, renamed)) = RENAMED.iter().find(|(from, _)| *from == name) {
            name = (*renamed).into();
        }
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            name.insert(0, '_');
        }
        let (mut unique, mut index) = (name.clone(), 2);
        while names.contains_key(&unique) {
            unique = format!("{name}{index}");
            index += 1;
        }
        names.insert(unique, icon.to_string());
    }
    Some(names)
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
            ADD_PHOTO_ALTERNATE,
            FILE_DOWNLOAD,
            BUILD,
            CAMERA,
            CENTER_FOCUS_STRONG,
            CHECK_CIRCLE_OUTLINE,
            CHEVRON_RIGHT,
            CLEAR,
            CODE,
            CONTENT_COPY,
            DELETE,
            DELETE_SWEEP,
            DESCRIPTION,
            ERROR_OUTLINE,
            EXPAND_LESS,
            EXPAND_MORE,
            FAVORITE,
            FIBER_MANUAL_RECORD,
            FOLDER_OPEN,
            FULLSCREEN,
            GRID_OFF,
            GRID_ON,
            GRID_VIEW,
            HOME,
            IMAGE,
            IMAGE_NOT_SUPPORTED,
            INFO_OUTLINE,
            ISO,
            LANGUAGE,
            ASSESSMENT,
            LINK,
            LINK_OFF,
            LIST,
            NAVIGATE_BEFORE,
            NAVIGATE_NEXT,
            OPEN_IN_NEW,
            PAUSE_CIRCLE,
            PHOTO_LIBRARY,
            PLAY_ARROW,
            PLAY_CIRCLE,
            RADIO_BUTTON_UNCHECKED,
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
            STOP,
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

    /// As upstream's `readMaterialIcons` gives them.
    #[test]
    fn names_from_the_font() {
        let names = read_names(FONT).unwrap();
        assert_eq!(names.len(), 2235);
        assert_eq!(named("home"), Some(HOME));
        assert_eq!(named("assessment"), Some(ASSESSMENT));
        assert_eq!(named("language"), Some(LANGUAGE));
        assert_eq!(named("add_photo_alternate"), Some(ADD_PHOTO_ALTERNATE));
        assert_eq!(named("file_download"), Some(FILE_DOWNLOAD));
        assert_eq!(named("view_in_ar"), Some("\u{e9fe}"));
        assert_eq!(named("_3d_rotation"), Some("\u{e84d}"));
        assert_eq!(named("delete_"), Some(DELETE));
        assert_eq!(named("flourescent2"), Some("\u{f00d}"));
        assert_eq!(named("delete"), None);
    }
}
