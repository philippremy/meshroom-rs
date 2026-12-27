//! Upstream's look: Qt's Fusion style with Meshroom's dark palette, or Qt's
//! light one, switched with Ctrl+Shift+P as upstream does.
//!
//! Upstream's QML lightens and darkens palette roles (`Qt.lighter(base, 1.4)`);
//! Qt does that in HSV, so the results are kept here as `QColor` gives them.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Color32, CornerRadius, Margin, Rect, Shadow, Stroke};
use meshroom_core::Status;

/// Qt's palette roles as upstream sets them, and the colours its QML derives.
pub struct Palette {
    pub window: Color32,
    pub base: Color32,
    pub alternate: Color32,
    pub button: Color32,
    pub mid: Color32,
    pub dark: Color32,
    pub text: Color32,
    /// Secondary text: paths, counts, hints.
    pub weak: Color32,
    pub highlight: Color32,
    pub highlighted_text: Color32,
    pub link: Color32,
    pub tooltip: Color32,
    pub tooltip_text: Color32,
    /// `window.darker(115)`: the top bar, the tab bars and the status bar.
    pub bar: Color32,
    /// `window.darker(130)`: toolbars over the viewers and the graph.
    pub toolbar: Color32,
    /// `base.lighter(140)`: a node's body.
    pub node: Color32,
    /// The dots of the graph's grid.
    pub dots: Color32,
    /// A button under the pointer, and pressed.
    pub hovered: Color32,
    pub pressed: Color32,
    pub light: bool,
}

/// Upstream's `PaletteManager.darkPalette`.
const DARK: Palette = Palette {
    window: rgb(50, 52, 55),
    base: rgb(33, 35, 37),
    alternate: rgb(46, 47, 48),
    button: rgb(57, 60, 63),
    mid: rgb(69, 72, 76),
    dark: rgb(29, 31, 32),
    text: rgb(200, 200, 200),
    weak: rgb(140, 140, 140),
    highlight: rgb(42, 130, 218),
    highlighted_text: Color32::WHITE,
    link: rgb(78, 166, 255),
    tooltip: rgb(33, 35, 37),
    tooltip_text: rgb(200, 200, 200),
    bar: rgb(43, 45, 48),
    toolbar: rgb(38, 40, 42),
    node: rgb(47, 49, 51),
    dots: rgb(62, 65, 69),
    hovered: rgb(66, 69, 73),
    pressed: rgb(50, 52, 55),
    light: false,
};

/// Qt's own Fusion palette, with upstream's changes to text and highlighted text.
const LIGHT: Palette = Palette {
    window: rgb(239, 239, 239),
    base: rgb(255, 255, 255),
    alternate: rgb(247, 247, 247),
    button: rgb(239, 239, 239),
    mid: rgb(184, 184, 184),
    dark: rgb(159, 159, 159),
    text: rgb(50, 50, 50),
    weak: rgb(120, 120, 120),
    highlight: rgb(48, 140, 198),
    highlighted_text: Color32::BLACK,
    link: rgb(64, 181, 255),
    tooltip: rgb(255, 255, 220),
    tooltip_text: Color32::BLACK,
    bar: rgb(208, 208, 208),
    toolbar: rgb(184, 184, 184),
    node: rgb(255, 255, 255),
    dots: rgb(208, 208, 208),
    hovered: rgb(249, 249, 249),
    pressed: rgb(208, 208, 208),
    light: true,
};

static IS_LIGHT: AtomicBool = AtomicBool::new(false);

pub fn palette() -> &'static Palette {
    if IS_LIGHT.load(Ordering::Relaxed) {
        &LIGHT
    } else {
        &DARK
    }
}

/// Upstream's colour of a selected node and of its edges, in both palettes.
pub const SELECTED: Color32 = rgb(0x03, 0xa9, 0xf4);
pub const SUCCESS: Color32 = rgb(0x4c, 0xaf, 0x50);
pub const WARNING: Color32 = rgb(0xff, 0x98, 0x00);
pub const ERROR: Color32 = rgb(0xf4, 0x43, 0x36);

pub fn window() -> Color32 {
    palette().window
}
pub fn base() -> Color32 {
    palette().base
}
pub fn text() -> Color32 {
    palette().text
}
pub fn weak() -> Color32 {
    palette().weak
}
pub fn highlight() -> Color32 {
    palette().highlight
}
pub fn highlighted_text() -> Color32 {
    palette().highlighted_text
}
pub fn border() -> Color32 {
    palette().mid
}
pub fn bar() -> Color32 {
    palette().bar
}
/// Behind images: the 2D viewer and the gallery's cells.
pub fn backdrop() -> Color32 {
    palette().dark
}

/// Upstream's colour of a status; none for a node never computed.
pub fn status_color(status: Status) -> Option<Color32> {
    match status {
        Status::None => None,
        Status::Submitted => Some(rgb(0x00, 0xbc, 0xd4)),
        Status::Running => Some(WARNING),
        Status::Error | Status::Killed => Some(ERROR),
        Status::Success => Some(SUCCESS),
        Status::Stopped => Some(rgb(0xe9, 0x1e, 0x63)),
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

pub fn is_light() -> bool {
    IS_LIGHT.load(Ordering::Relaxed)
}

/// Upstream's `togglePalette`.
pub fn toggle(ctx: &egui::Context) {
    IS_LIGHT.fetch_xor(true, Ordering::Relaxed);
    apply(ctx);
}

/// Fusion's controls: flat fills, thin outlines, 2-point corners, no shadows.
pub fn apply(ctx: &egui::Context) {
    let p = palette();
    let mut visuals = if p.light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.override_text_color = Some(p.text);
    visuals.panel_fill = p.window;
    // Tooltips, menus and combo boxes.
    visuals.window_fill = p.tooltip;
    visuals.window_stroke = Stroke::new(1.0, p.mid);
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;
    visuals.window_corner_radius = CornerRadius::same(2);
    visuals.menu_corner_radius = CornerRadius::same(2);
    visuals.extreme_bg_color = p.base;
    visuals.faint_bg_color = p.alternate;
    visuals.hyperlink_color = p.link;
    visuals.selection.bg_fill = p.highlight;
    visuals.selection.stroke = Stroke::new(1.0, p.highlighted_text);
    // Fusion's slider handle.
    visuals.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 1.0 };
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = ERROR;

    let outline = if p.light { p.dark } else { p.base };
    let w = &mut visuals.widgets;
    w.noninteractive.bg_fill = p.window;
    w.noninteractive.weak_bg_fill = p.window;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.mid);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    for (state, fill) in [
        (&mut w.inactive, p.button),
        (&mut w.hovered, p.hovered),
        (&mut w.active, p.pressed),
        (&mut w.open, p.pressed),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, outline);
        state.fg_stroke = Stroke::new(1.0, p.text);
        state.expansion = 0.0;
    }
    // Check boxes, slider rails and text fields.
    w.inactive.bg_fill = p.base;
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.corner_radius = CornerRadius::same(2);
    }

    let theme = if p.light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.menu_margin = Margin::same(4);
        style.spacing.window_margin = Margin::symmetric(8, 6);
    });
}

/// Tool buttons as upstream draws them: no fill or outline until hovered, and
/// when checked, in the highlight colour rather than on it.
pub fn flat(ui: &mut egui::Ui) {
    let visuals = ui.visuals_mut();
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.selection.bg_fill = Color32::TRANSPARENT;
}

/// A checkable tool button: its text in the highlight colour while checked,
/// as upstream's `MaterialToolButton`.
pub fn check(ui: &mut egui::Ui, on: &mut bool, text: &str) -> egui::Response {
    let color = if *on {
        palette().highlight
    } else {
        palette().text
    };
    let mut response = ui.selectable_label(*on, egui::RichText::new(text).color(color));
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
}

/// A toolbar along the bottom of `area`, over what is drawn there, as upstream's
/// viewers and graph have: square, a little transparent, no shadow. `across`
/// makes it as wide as the area.
pub fn toolbar<R>(
    ui: &mut egui::Ui,
    area: Rect,
    across: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(area)
            .layout(egui::Layout::bottom_up(egui::Align::Min)),
    );
    egui::Frame::NONE
        .fill(palette().toolbar.gamma_multiply(0.92))
        .inner_margin(Margin::symmetric(6, 3))
        .show(&mut child, |ui| {
            if across {
                ui.set_width(ui.available_width());
            }
            flat(ui);
            add(ui)
        })
        .inner
}

/// The dock's tabs as upstream's panels: headers on the bar colour, the
/// current one in the window colour, square.
pub fn dock(style: &egui::Style) -> egui_dock::Style {
    let p = palette();
    let mut dock = egui_dock::Style::from_egui(style);
    dock.main_surface_border_stroke = Stroke::NONE;
    dock.main_surface_border_rounding = CornerRadius::ZERO;
    dock.separator.width = 2.0;
    dock.separator.color_idle = p.bar;
    dock.separator.color_hovered = p.mid;
    dock.separator.color_dragged = p.highlight;
    dock.tab_bar.bg_fill = p.bar;
    dock.tab_bar.corner_radius = CornerRadius::ZERO;
    dock.tab_bar.hline_color = p.bar;
    dock.tab.tab_body.bg_fill = p.window;
    dock.tab.tab_body.stroke = Stroke::NONE;
    dock.tab.tab_body.corner_radius = CornerRadius::ZERO;
    dock.tab.hline_below_active_tab_name = false;
    for (state, fill, text) in [
        (&mut dock.tab.active, p.window, p.text),
        (&mut dock.tab.focused, p.window, p.text),
        (&mut dock.tab.active_with_kb_focus, p.window, p.text),
        (&mut dock.tab.focused_with_kb_focus, p.window, p.text),
        (&mut dock.tab.inactive, p.bar, p.weak),
        (&mut dock.tab.inactive_with_kb_focus, p.bar, p.weak),
        (&mut dock.tab.hovered, p.bar, p.text),
    ] {
        state.bg_fill = fill;
        state.text_color = text;
        state.outline_color = Color32::TRANSPARENT;
        state.corner_radius = CornerRadius::ZERO;
    }
    dock.overlay.selection_color = p.highlight.gamma_multiply(0.4);
    dock
}

/// Fusion's tooltip: the tooltip colours, a border in the text colour, square,
/// with a hard shadow one pixel down and right.
fn tooltip_frame() -> egui::Frame {
    let p = palette();
    egui::Frame::NONE
        .fill(p.tooltip)
        .stroke(Stroke::new(1.0, p.tooltip_text))
        .inner_margin(Margin::same(6))
        .shadow(Shadow {
            offset: [1, 1],
            blur: 0,
            spread: 0,
            color: Color32::from_black_alpha(128),
        })
}

/// Tooltips as upstream's: Fusion's frame, centred above the widget; when it
/// does not fit there, along its side, or below it.
pub trait Tip: Sized {
    fn tip(self, text: impl Into<egui::WidgetText>) -> Self;
    fn tip_ui(self, add: impl FnOnce(&mut egui::Ui)) -> Self;
}

impl Tip for egui::Response {
    fn tip(self, text: impl Into<egui::WidgetText>) -> Self {
        let text = text.into();
        self.tip_ui(|ui| {
            ui.label(text);
        })
    }

    fn tip_ui(self, add: impl FnOnce(&mut egui::Ui)) -> Self {
        let mut tooltip = egui::Tooltip::for_enabled(&self);
        tooltip.popup = tooltip
            .popup
            .align(egui::RectAlign::TOP)
            .align_alternatives(&[
                egui::RectAlign::TOP_START,
                egui::RectAlign::TOP_END,
                egui::RectAlign::BOTTOM,
                egui::RectAlign::BOTTOM_START,
                egui::RectAlign::BOTTOM_END,
            ])
            .gap(3.0)
            .frame(tooltip_frame());
        tooltip.show(|ui| {
            ui.visuals_mut().override_text_color = Some(palette().tooltip_text);
            ui.spacing_mut().item_spacing.y = 1.0;
            add(ui);
        });
        self
    }
}

/// `QColor::lighter`: the HSV value times `factor`; past white, less saturated.
pub fn lighter(color: Color32, factor: f32) -> Color32 {
    let (h, s, v) = hsv(color);
    let v = v * factor;
    let s = if v > 1.0 { (s - (v - 1.0)).max(0.0) } else { s };
    from_hsv(h, s, v.min(1.0), color.a())
}

/// `QColor::darker`: the HSV value divided by `factor`.
pub fn darker(color: Color32, factor: f32) -> Color32 {
    let (h, s, v) = hsv(color);
    from_hsv(h, s, v / factor, color.a())
}

fn hsv(color: Color32) -> (f32, f32, f32) {
    let [r, g, b] = [color.r(), color.g(), color.b()].map(|c| c as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let delta = max - min;
    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    (h / 6.0, if max == 0.0 { 0.0 } else { delta / max }, max)
}

fn from_hsv(h: f32, s: f32, v: f32, a: u8) -> Color32 {
    let sector = (h * 6.0).rem_euclid(6.0);
    let f = sector.fract();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match sector as u32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let byte = |c: f32| (c * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(byte(r), byte(g), byte(b), a)
}

/// Bold, for tooltips' headings: the system font's weight axis, as upstream's `<b>`.
pub fn bold(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).variation(*b"wght", 700.0)
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The palette's derived colours are what `QColor` gave.
    #[test]
    fn lighter_and_darker_as_qt() {
        assert_eq!(darker(DARK.window, 1.15), DARK.bar);
        assert_eq!(darker(DARK.window, 1.3), DARK.toolbar);
        assert_eq!(darker(LIGHT.window, 1.15), LIGHT.bar);
        assert_eq!(lighter(Color32::WHITE, 1.5), Color32::WHITE);
    }
}
