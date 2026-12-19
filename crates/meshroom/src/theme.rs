//! Meshroom's dark palette, with rounder and better spaced controls.

use eframe::egui::{self, Color32};
use meshroom_core::Status;

pub const WINDOW: Color32 = Color32::from_rgb(50, 52, 55);
pub const BASE: Color32 = Color32::from_rgb(0x2b, 0x2d, 0x30);
pub const NODE: Color32 = Color32::from_rgb(0x38, 0x3b, 0x3f);
pub const HEADER: Color32 = Color32::from_rgb(0x2a, 0x2c, 0x2f);
pub const BORDER: Color32 = Color32::from_rgb(0x4a, 0x4d, 0x52);
pub const TEXT: Color32 = Color32::from_gray(205);
pub const WEAK: Color32 = Color32::from_gray(140);
pub const SELECTED: Color32 = Color32::from_rgb(0x03, 0xa9, 0xf4);
pub const HIGHLIGHT: Color32 = Color32::from_rgb(42, 130, 218);
pub const SUCCESS: Color32 = Color32::from_rgb(0x4c, 0xaf, 0x50);
pub const WARNING: Color32 = Color32::from_rgb(0xff, 0x98, 0x00);
pub const ERROR: Color32 = Color32::from_rgb(0xf4, 0x43, 0x36);

/// Upstream's colour of a status; none for a node never computed.
pub fn status_color(status: Status) -> Option<Color32> {
    match status {
        Status::None => None,
        Status::Submitted => Some(Color32::from_rgb(0x00, 0xbc, 0xd4)),
        Status::Running => Some(WARNING),
        Status::Error | Status::Killed => Some(ERROR),
        Status::Success => Some(Color32::from_rgb(0x4c, 0xaf, 0x50)),
        Status::Stopped => Some(Color32::from_rgb(0xe9, 0x1e, 0x63)),
    }
}

pub fn status_name(status: Status) -> &'static str {
    match status {
        Status::None => "not computed",
        Status::Submitted => "submitted",
        Status::Running => "running",
        Status::Error => "failed",
        Status::Stopped => "stopped",
        Status::Killed => "killed",
        Status::Success => "computed",
    }
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = WINDOW;
    visuals.window_fill = WINDOW;
    visuals.extreme_bg_color = BASE;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = HIGHLIGHT;
    visuals.selection.stroke = egui::Stroke::new(1.0, Color32::WHITE);
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = 6.0.into();
    }
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
    });
}
