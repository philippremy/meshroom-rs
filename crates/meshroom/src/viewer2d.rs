//! The 2D viewer: one image, panned and zoomed.

use std::path::Path;

use eframe::egui::{self, Color32, Rect, RichText, Vec2, pos2, vec2};

use crate::{
    icons,
    images::{Entry, Images},
    theme,
};

pub struct Viewer2d {
    /// Screen points for one pixel of the image.
    zoom: f32,
    /// Where the image's top left corner is, from the top left of the panel.
    pan: Vec2,
    /// The size of the image last shown: another size is fitted anew.
    size: Option<[usize; 2]>,
    fit: bool,
}

impl Default for Viewer2d {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
            size: None,
            fit: true,
        }
    }
}

/// Where the image comes from: the gallery, or an output of a node.
pub struct Sources<'a> {
    pub names: &'a [String],
    pub chosen: &'a mut usize,
}

impl Viewer2d {
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        images: &Images,
        file: Option<&Path>,
        sources: Sources,
    ) {
        let (area, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, Color32::from_rgb(0x16, 0x17, 0x19));

        // The full image, or its thumbnail meanwhile.
        let (entry, waiting) = match file.map(|f| (images.full(f), f)) {
            Some((Entry::Pending, f)) => (images.thumbnail(f), true),
            Some((entry, _)) => (entry, false),
            None => (Entry::Pending, false),
        };
        let mut pixel = None;
        if let Entry::Ready(texture, size) = &entry {
            if self.size != Some(*size) {
                self.size = Some(*size);
                self.fit = true;
            }
            let full = vec2(size[0] as f32, size[1] as f32);
            if std::mem::take(&mut self.fit) {
                self.zoom = (area.width() / full.x).min(area.height() / full.y) * 0.98;
                self.pan = (area.size() - full * self.zoom) / 2.0;
            }
            self.navigate(ui, &response, area);
            let shown = Rect::from_min_size(area.min + self.pan, full * self.zoom);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(texture.id(), shown, uv, Color32::WHITE);
            if let Some(at) = response.hover_pos() {
                let p = (at - shown.min) / self.zoom;
                if p.x >= 0.0 && p.y >= 0.0 && p.x < full.x && p.y < full.y {
                    pixel = Some(p);
                }
            }
        }
        let note = match (&entry, file) {
            (_, None) => Some(("Pick an image in the gallery".to_owned(), theme::WEAK)),
            (Entry::Failed(error), Some(file)) => {
                Some((format!("{}: {error}", file.display()), theme::WARNING))
            }
            (Entry::Pending, Some(_)) => Some(("Reading…".to_owned(), theme::WEAK)),
            _ => None,
        };
        if let Some((text, color)) = note {
            painter.text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(13.0),
                color,
            );
        }
        if let Some(file) = file {
            let text = file.display().to_string();
            let at = area.left_top() + vec2(8.0, 6.0);
            let galley =
                painter.layout_no_wrap(text, egui::FontId::proportional(11.0), theme::TEXT);
            let back = Rect::from_min_size(at - vec2(4.0, 2.0), galley.size() + vec2(8.0, 4.0));
            painter.rect_filled(back, 3.0, Color32::from_black_alpha(140));
            painter.galley(at, galley, theme::TEXT);
        }
        self.toolbar(ui, area, sources, pixel, waiting);
    }

    fn navigate(&mut self, ui: &egui::Ui, response: &egui::Response, area: Rect) {
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        if response.double_clicked() {
            self.fit = true;
        }
        if response.hovered()
            && let Some(pointer) = ui.input(|i| i.pointer.hover_pos())
        {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = (scroll * 0.002).exp() * pinch;
            if factor != 1.0 {
                self.zoom_at(pointer - area.min, self.zoom * factor);
            }
        }
    }

    /// Zooms keeping the image's point under `at` where it is.
    fn zoom_at(&mut self, at: Vec2, zoom: f32) {
        let zoom = zoom.clamp(0.01, 64.0);
        self.pan = at - (at - self.pan) * (zoom / self.zoom);
        self.zoom = zoom;
    }

    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        sources: Sources,
        pixel: Option<Vec2>,
        waiting: bool,
    ) {
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(area.shrink(8.0))
                .layout(egui::Layout::bottom_up(egui::Align::Min)),
        );
        egui::Frame::popup(bar.style()).show(&mut bar, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(icons::with(icons::CENTER_FOCUS_STRONG, "Fit"))
                    .on_hover_text("Fit the image (double-click)")
                    .clicked()
                {
                    self.fit = true;
                }
                let ppp = ui.ctx().pixels_per_point();
                if ui
                    .button("1:1")
                    .on_hover_text("One pixel of the image for one of the screen")
                    .clicked()
                {
                    self.zoom_at(area.size() / 2.0, 1.0 / ppp);
                }
                ui.label(format!("{:.0}%", self.zoom * ppp * 100.0));
                if waiting {
                    ui.label(RichText::new("preview").color(theme::WEAK));
                }
                if let Some(p) = pixel {
                    ui.label(
                        RichText::new(format!("{:.0}, {:.0}", p.x.floor(), p.y.floor()))
                            .monospace()
                            .color(theme::WEAK),
                    );
                }
                if sources.names.len() > 1 {
                    egui::ComboBox::from_id_salt("2d source")
                        .selected_text(&sources.names[*sources.chosen])
                        .show_ui(ui, |ui| {
                            for (i, name) in sources.names.iter().enumerate() {
                                ui.selectable_value(sources.chosen, i, name);
                            }
                        });
                }
            });
        });
    }
}
