//! The image gallery: the views of a `CameraInit`, as thumbnails.

use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, vec2,
};

use crate::{
    icons,
    images::{Entry, Images},
    model::Viewpoint,
    theme,
};

const LABEL: f32 = 18.0;
const GAP: f32 = 8.0;

pub struct Gallery {
    /// Width of a thumbnail, in points.
    side: f32,
    /// Scroll to the picked view in the next frame.
    reveal: bool,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            side: 150.0,
            reveal: false,
        }
    }
}

/// What the gallery shows and changes.
pub struct Views<'a> {
    pub views: &'a [Viewpoint],
    pub picked: &'a mut Option<i64>,
    /// Views with a camera in the reconstruction shown in 3D.
    pub reconstructed: &'a [i64],
    /// The `CameraInit` nodes, by label, and the one shown.
    pub sources: &'a [String],
    pub source: &'a mut usize,
}

impl Gallery {
    pub fn reveal(&mut self) {
        self.reveal = true;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, images: &Images, views: Views) {
        egui::Panel::bottom("gallery bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                let shown = views.views.len();
                ui.label(icons::with(icons::IMAGE, &format!("{shown} images")));
                if !views.reconstructed.is_empty() {
                    let done = views
                        .views
                        .iter()
                        .filter(|v| views.reconstructed.contains(&v.view_id))
                        .count();
                    ui.label(
                        RichText::new(icons::with(
                            icons::VIDEOCAM,
                            &format!("{done} reconstructed"),
                        ))
                        .color(theme::weak()),
                    );
                }
                if views.sources.len() > 1 {
                    egui::ComboBox::from_id_salt("camera init")
                        .selected_text(&views.sources[*views.source])
                        .show_ui(ui, |ui| {
                            for (i, label) in views.sources.iter().enumerate() {
                                ui.selectable_value(views.source, i, label);
                            }
                        });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Slider::new(&mut self.side, 80.0..=320.0).show_value(false))
                        .on_hover_text("Size of the thumbnails");
                });
            });
        });
        if views.views.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("No images").color(theme::weak()));
            });
            return;
        }
        let width = ui.available_width();
        let columns = ((width - GAP) / (self.side + GAP)).floor().max(1.0) as usize;
        let side = ((width - GAP) / columns as f32 - GAP).max(40.0);
        let row = side * 0.75 + LABEL + GAP;
        let rows = views.views.len().div_ceil(columns);

        let mut area = egui::ScrollArea::vertical()
            .id_salt("gallery")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reveal)
            && let Some(at) = views
                .views
                .iter()
                .position(|v| Some(v.view_id) == *views.picked)
        {
            let top = (at / columns) as f32 * row;
            area = area.vertical_scroll_offset((top - row).max(0.0));
        }
        area.show_rows(ui, row - ui.spacing().item_spacing.y, rows, |ui, range| {
            for line in range {
                ui.horizontal(|ui| {
                    ui.add_space(GAP);
                    for view in views.views.iter().skip(line * columns).take(columns) {
                        // Like upstream, only marked once something was reconstructed.
                        let done = (!views.reconstructed.is_empty())
                            .then(|| views.reconstructed.contains(&view.view_id));
                        let picked = *views.picked == Some(view.view_id);
                        if cell(ui, images, view, side, picked, done) {
                            *views.picked = Some(view.view_id);
                        }
                        ui.add_space(GAP - ui.spacing().item_spacing.x);
                    }
                });
            }
        });
    }
}

/// One thumbnail and its file name; whether it was clicked.
fn cell(
    ui: &mut egui::Ui,
    images: &Images,
    view: &Viewpoint,
    side: f32,
    picked: bool,
    done: Option<bool>,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(side, side * 0.75 + LABEL), Sense::click());
    let painter = ui.painter_at(rect.expand(2.0));
    let frame = Rect::from_min_size(rect.min, vec2(side, side * 0.75));
    painter.rect_filled(frame, 2.0, theme::backdrop());
    match images.thumbnail(&view.path) {
        Entry::Ready(texture, _) => {
            let size = texture.resolution_vec2();
            let scale = (frame.width() / size.x).min(frame.height() / size.y);
            let shown = Rect::from_center_size(frame.center(), size * scale);
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(texture.id(), shown, uv, Color32::WHITE);
        }
        Entry::Pending => {}
        Entry::Failed(error) => {
            painter.text(
                frame.center(),
                Align2::CENTER_CENTER,
                icons::IMAGE_NOT_SUPPORTED,
                FontId::proportional(side * 0.25),
                theme::WARNING,
            );
            response.clone().on_hover_text(error);
        }
    }
    if let Some(done) = done {
        let (icon, color, tip) = match done {
            true => (icons::VIDEOCAM, theme::SUCCESS, "Camera: Reconstructed"),
            false => (
                icons::VIDEOCAM_OFF,
                theme::ERROR,
                "Camera: Not Reconstructed",
            ),
        };
        let badge = Rect::from_min_size(frame.left_top() + vec2(4.0, 4.0), vec2(22.0, 20.0));
        painter.rect_filled(badge, 4.0, theme::backdrop().gamma_multiply(0.8));
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            icon,
            FontId::proportional(15.0),
            color,
        );
        if response.hovered() && ui.rect_contains_pointer(badge) {
            response.clone().on_hover_text(tip);
        }
    }
    let label = Rect::from_min_size(frame.left_bottom(), vec2(side, LABEL));
    if picked {
        painter.rect_filled(label, 2.0, theme::highlight());
        painter.rect_stroke(
            frame,
            4.0,
            Stroke::new(2.0, theme::highlight()),
            StrokeKind::Inside,
        );
    } else if response.hovered() {
        painter.rect_stroke(
            frame,
            4.0,
            Stroke::new(1.0, theme::border()),
            StrokeKind::Inside,
        );
    }
    let name = view.path.file_name().unwrap_or_default().to_string_lossy();
    let font = FontId::proportional(11.0);
    let color = if picked {
        theme::highlighted_text()
    } else {
        theme::text()
    };
    let galley = painter.layout(name.into_owned(), font, color, side - 6.0);
    let at = label.center() - galley.size() / 2.0;
    painter.with_clip_rect(label).galley(at, galley, color);
    response
        .on_hover_text(view.path.display().to_string())
        .clicked()
}
