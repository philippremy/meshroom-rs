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
