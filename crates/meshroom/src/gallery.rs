//! The image gallery: the views of a `CameraInit`, as thumbnails with upstream's
//! badges, and counts that filter them.

use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, vec2,
};

use crate::{
    icons,
    images::{Entry, Images},
    model::{Intrinsic, Viewpoint},
    theme::{self, Tip},
};

const LABEL: f32 = 18.0;
const GAP: f32 = 8.0;
/// Upstream's `Colors.yellow`.
const YELLOW: Color32 = Color32::from_rgb(0xff, 0xeb, 0x3b);

/// Which views the gallery shows, as upstream's buttons under it choose.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    All,
    Estimated,
    NotEstimated,
}

pub struct Gallery {
    /// Width of a thumbnail, in points.
    side: f32,
    /// Scroll to the picked view in the next frame.
    reveal: bool,
    filter: Filter,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            side: 150.0,
            reveal: false,
            filter: Filter::All,
        }
    }
}

/// What the gallery shows and changes.
pub struct Views<'a> {
    pub views: &'a [Viewpoint],
    pub intrinsics: &'a [Intrinsic],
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
        // Like upstream, cameras are counted once something was reconstructed.
        let known = !views.reconstructed.is_empty();
        if !known {
            self.filter = Filter::All;
        }
        let estimated = views
            .views
            .iter()
            .filter(|v| views.reconstructed.contains(&v.view_id))
            .count();
        egui::Panel::bottom("gallery bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                theme::flat(ui);
                let count = |n: usize| if known { n.to_string() } else { "-".into() };
                let all = views.views.len();
                self.counter(ui, Filter::All, icons::IMAGE, all.to_string(), true)
                    .tip(format!("{all} Input Images"));
                let label = count(estimated);
                self.counter(ui, Filter::Estimated, icons::VIDEOCAM, label.clone(), known)
                    .tip(format!("{label} Estimated Cameras"));
                let label = count(all - estimated);
                self.counter(
                    ui,
                    Filter::NotEstimated,
                    icons::VIDEOCAM_OFF,
                    label.clone(),
                    known,
                )
                .tip(format!("{label} Non Estimated Cameras"));
                let n = views.intrinsics.len();
                ui.label(icons::with(icons::CAMERA, &n.to_string()))
                    .tip(format!("{n} Number of intrinsics"));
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
                        .tip("Thumbnails Scale");
                });
            });
        });
        let shown: Vec<&Viewpoint> = views
            .views
            .iter()
            .filter(|v| match self.filter {
                Filter::All => true,
                Filter::Estimated => views.reconstructed.contains(&v.view_id),
                Filter::NotEstimated => !views.reconstructed.contains(&v.view_id),
            })
            .collect();
        if shown.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("No images").color(theme::weak()));
            });
            return;
        }
        let width = ui.available_width();
        let columns = ((width - GAP) / (self.side + GAP)).floor().max(1.0) as usize;
        let side = ((width - GAP) / columns as f32 - GAP).max(40.0);
        let row = side * 0.75 + LABEL + GAP;
        let rows = shown.len().div_ceil(columns);

        let mut area = egui::ScrollArea::vertical()
            .id_salt("gallery")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reveal)
            && let Some(at) = shown.iter().position(|v| Some(v.view_id) == *views.picked)
        {
            let top = (at / columns) as f32 * row;
            area = area.vertical_scroll_offset((top - row).max(0.0));
        }
        area.show_rows(ui, row - ui.spacing().item_spacing.y, rows, |ui, range| {
            for line in range {
                ui.horizontal(|ui| {
                    ui.add_space(GAP);
                    for &view in shown.iter().skip(line * columns).take(columns) {
                        let cell = Cell {
                            view,
                            intrinsic: views.intrinsics.iter().find(|i| i.id == view.intrinsic_id),
                            done: known.then(|| views.reconstructed.contains(&view.view_id)),
                            picked: *views.picked == Some(view.view_id),
                            side,
                        };
                        if cell.ui(ui, images) {
                            *views.picked = Some(view.view_id);
                        }
                        ui.add_space(GAP - ui.spacing().item_spacing.x);
                    }
                });
            }
        });
    }

    /// One of upstream's counts under the gallery: an icon and a number that
    /// show only those views when checked.
    fn counter(
        &mut self,
        ui: &mut egui::Ui,
        filter: Filter,
        icon: &str,
        label: String,
        enabled: bool,
    ) -> egui::Response {
        let mut on = self.filter == filter;
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                theme::check(ui, &mut on, &icons::with(icon, &label))
            })
            .inner;
        if response.clicked() {
            // Unchecking one goes back to all the images, as upstream does.
            self.filter = if on { filter } else { Filter::All };
        }
        response
    }
}

/// One thumbnail, its badges and its file name.
struct Cell<'a> {
    view: &'a Viewpoint,
    intrinsic: Option<&'a Intrinsic>,
    /// Whether the view has a camera, once something was reconstructed.
    done: Option<bool>,
    picked: bool,
    side: f32,
}

impl Cell<'_> {
    /// Draws the cell; whether it was clicked.
    fn ui(&self, ui: &mut egui::Ui, images: &Images) -> bool {
        let side = self.side;
        let (rect, response) =
            ui.allocate_exact_size(vec2(side, side * 0.75 + LABEL), Sense::click());
        let painter = ui.painter_at(rect.expand(2.0));
        let frame = Rect::from_min_size(rect.min, vec2(side, side * 0.75));
        painter.rect_filled(frame, 0.0, theme::backdrop());
        let mut failed = None;
        match images.thumbnail(&self.view.path) {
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
                    FontId::proportional(side * 0.2),
                    theme::text(),
                );
                failed = Some(error);
            }
        }
        if self.picked || response.hovered() {
            let color = if self.picked {
                theme::highlight()
            } else {
                theme::palette().mid
            };
            painter.rect_stroke(frame, 0.0, Stroke::new(2.0, color), StrokeKind::Inside);
        }
        let label = Rect::from_min_size(frame.left_bottom(), vec2(side, LABEL));
        if self.picked {
            painter.rect_filled(label, 0.0, theme::highlight());
        }
        let name = self
            .view
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let color = if self.picked {
            theme::highlighted_text()
        } else {
            theme::text()
        };
        let galley = painter.layout(
            name.into_owned(),
            FontId::proportional(11.0),
            color,
            side - 6.0,
        );
        let at = label.center() - galley.size() / 2.0;
        painter.with_clip_rect(label).galley(at, galley, color);

        // Upstream's row of badges along the top: the camera's intrinsics and
        // its rig on the left, whether it was reconstructed on the right.
        let id = self.view.view_id;
        let mut left = frame.left_top() + vec2(2.0, 2.0);
        if let Some(badge) = intrinsic_badge(self.view, self.intrinsic) {
            left.x = badge.show(ui, &painter, left, false, (id, 0)).right() + 2.0;
        }
        if self.view.rig_id >= 0 {
            rig_badge(self.view).show(ui, &painter, left, false, (id, 1));
        }
        if let Some(done) = self.done {
            let right = frame.right_top() + vec2(-2.0, 2.0);
            reconstruction_badge(done).show(ui, &painter, right, true, (id, 2));
        }
        if let Some(error) = failed {
            response.clone().tip(error);
        }
        response.clicked()
    }
}

/// A line of a badge's tooltip, as upstream writes them.
enum Line {
    Bold(String),
    Plain(String),
    /// A metadata value, or "undefined" in italics.
    Field(&'static str, Option<String>),
    Gap,
}

/// Upstream's `ImageBadge`: an icon on the window colour, a little transparent.
struct Badge {
    icon: &'static str,
    color: Color32,
    tip: Vec<Line>,
}

impl Badge {
    /// Draws the badge with a corner at `at`, leftwards when `from_right`;
    /// where it was drawn.
    fn show(
        self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        at: egui::Pos2,
        from_right: bool,
        id: (i64, u8),
    ) -> Rect {
        let size = vec2(20.0, 20.0);
        let min = if from_right {
            at - vec2(size.x, 0.0)
        } else {
            at
        };
        let rect = Rect::from_min_size(min, size);
        painter.rect_filled(rect, 0.0, theme::window().gamma_multiply(0.6));
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            self.icon,
            FontId::proportional(14.0),
            self.color,
        );
        let response = ui.interact(
            rect,
            egui::Id::unique(("gallery badge", id)),
            Sense::hover(),
        );
        response.tip_ui(|ui| {
            for line in &self.tip {
                match line {
                    Line::Bold(text) => {
                        ui.label(theme::bold(text));
                    }
                    Line::Plain(text) => {
                        ui.label(text);
                    }
                    Line::Field(name, value) => {
                        // One label, so that the line is as high as the others.
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let color = theme::palette().tooltip_text;
                        let mut job = egui::text::LayoutJob::default();
                        let plain = egui::TextFormat::simple(font.clone(), color);
                        job.append(&format!(" - {name}: "), 0.0, plain.clone());
                        match value {
                            Some(value) => job.append(value, 0.0, plain),
                            None => job.append(
                                "undefined",
                                0.0,
                                egui::TextFormat {
                                    italics: true,
                                    ..plain
                                },
                            ),
                        }
                        ui.label(job);
                    }
                    Line::Gap => ui.add_space(8.0),
                }
            }
        });
        rect
    }
}

/// Upstream's `IntrinsicsIndicator`: how the camera's focal length was found,
/// and the metadata it was found from. None when it was not initialised.
fn intrinsic_badge(view: &Viewpoint, intrinsic: Option<&Intrinsic>) -> Option<Badge> {
    let or_none = |s: &str| {
        if s.is_empty() {
            "none".to_owned()
        } else {
            s.to_owned()
        }
    };
    let (mode, distortion, model) = match intrinsic {
        Some(i) => (
            or_none(&i.initialization),
            or_none(&i.distortion_initialization),
            i.model.clone(),
        ),
        None => ("unknown".into(), "unknown".into(), String::new()),
    };
    let make = view.metadata("Make");
    let camera = view.metadata("Model");
    let focal = view.metadata("FocalLength");
    let focal35 = view.metadata("FocalLengthIn35mmFilm");
    let serial = view
        .metadata("BodySerialNumber")
        .or(view.metadata("LensSerialNumber"));
    let sensor = view.metadata("AliceVision:SensorWidth");
    let estimation = view.metadata("AliceVision:SensorWidthEstimation");

    let mut tip = Vec::new();
    let color = match mode.as_str() {
        "calibrated" => {
            tip.push(Line::Bold("Camera Intrinsics: Calibrated".into()));
            tip.push(Line::Plain(
                "Focal Length has been initialized externally.".into(),
            ));
            theme::SUCCESS
        }
        "estimated" => {
            let status = if sensor.is_some() {
                "Estimated"
            } else {
                "Approximated"
            };
            tip.push(Line::Bold(format!("Camera Intrinsics: {status}")));
            tip.push(Line::Plain(format!(
                "Focal Length was estimated from Metadata{}",
                if sensor.is_some() {
                    " and Sensor Database."
                } else {
                    " only."
                }
            )));
            if sensor.is_none() {
                tip.push(Line::Plain(
                    "Add your Camera Model to the Sensor Database for more accurate results."
                        .into(),
                ));
            }
            if sensor.is_some() {
                theme::SUCCESS
            } else {
                YELLOW
            }
        }
        "unknown" => {
            tip.push(Line::Bold("Camera Intrinsics: Unknown".into()));
            tip.push(Line::Plain(
                "Focal Length could not be determined from metadata.".into(),
            ));
            tip.push(Line::Plain(
                "The default Field of View value was used as a fallback, \
                 which may lead to inaccurate result or failure."
                    .into(),
            ));
            let database = make.is_some() && camera.is_some() && sensor.is_none();
            tip.push(Line::Plain(format!(
                "Check for missing Image metadata{}",
                if database {
                    " and/or add your Camera Model to the Sensor Database."
                } else {
                    "."
                }
            )));
            if focal.is_some() {
                theme::WARNING
            } else {
                theme::ERROR
            }
        }
        _ => return None,
    };
    tip.push(Line::Gap);
    tip.push(Line::Bold(format!("Distortion: {distortion}")));
    if !model.is_empty() {
        tip.push(Line::Plain(format!("Distortion Model: {model}")));
    }
    tip.push(Line::Gap);
    tip.push(Line::Plain("[Metadata]".into()));
    let both = focal.is_some() && sensor.is_some();
    tip.push(Line::Field("Make", make));
    tip.push(Line::Field("Model", camera));
    tip.push(Line::Field("FocalLength", focal));
    if !both {
        tip.push(Line::Field("FocalLengthIn35mmFilm", focal35));
    }
    let sensor = sensor.map(|s| match estimation {
        Some(e) => format!("{s} (estimation: {e})"),
        None => s,
    });
    tip.push(Line::Field("SensorWidth", sensor));
    if serial.is_none() {
        tip.push(Line::Gap);
        tip.push(Line::Plain(
            "Warning: SerialNumber metadata is missing.".into(),
        ));
        tip.push(Line::Plain(
            "Images from different devices might incorrectly share the same camera \
             internal settings."
                .into(),
        ));
    }
    Some(Badge {
        icon: icons::CAMERA,
        color,
        tip,
    })
}

fn rig_badge(view: &Viewpoint) -> Badge {
    Badge {
        icon: icons::LINK,
        color: theme::text(),
        tip: vec![
            Line::Bold("Rig: Initialized".into()),
            Line::Plain(format!("Rig ID: {}", view.rig_id)),
            Line::Plain(format!("SubPose: {}", view.sub_pose_id)),
        ],
    }
}

fn reconstruction_badge(done: bool) -> Badge {
    let (icon, color, text) = if done {
        (icons::VIDEOCAM, theme::SUCCESS, "Camera: Reconstructed")
    } else {
        (
            icons::VIDEOCAM_OFF,
            theme::ERROR,
            "Camera: Not Reconstructed",
        )
    };
    Badge {
        icon,
        color,
        tip: vec![Line::Bold(text.into())],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(metadata: serde_json::Value) -> Viewpoint {
        Viewpoint {
            metadata: metadata.as_object().unwrap().clone(),
            ..Default::default()
        }
    }

    fn texts(badge: &Badge) -> Vec<String> {
        badge
            .tip
            .iter()
            .map(|line| match line {
                Line::Bold(t) | Line::Plain(t) => t.clone(),
                Line::Field(n, v) => format!(" - {n}: {}", v.as_deref().unwrap_or("undefined")),
                Line::Gap => String::new(),
            })
            .collect()
    }

    fn intrinsic(mode: &str) -> Intrinsic {
        Intrinsic {
            id: 1,
            initialization: mode.into(),
            distortion_initialization: String::new(),
            model: "pinhole".into(),
        }
    }

    #[test]
    fn estimated_from_the_database() {
        let v = view(serde_json::json!({
            "Make": "Apple", "Model": "iPhone 7", "Exif:FocalLength": "3.99",
            "AliceVision:SensorWidth": "4.890000",
        }));
        let badge = intrinsic_badge(&v, Some(&intrinsic("estimated"))).unwrap();
        assert_eq!(badge.color, theme::SUCCESS);
        let lines = texts(&badge);
        assert_eq!(lines[0], "Camera Intrinsics: Estimated");
        assert!(lines.contains(&"Distortion: none".into()));
        assert!(lines.contains(&" - Model: iPhone 7".into()));
        // Shown only when the focal length or the sensor is missing.
        assert!(!lines.iter().any(|l| l.contains("In35mm")));
        assert!(
            lines
                .iter()
                .any(|l| l.contains("SerialNumber metadata is missing"))
        );
    }

    #[test]
    fn approximated_and_unknown() {
        let v =
            view(serde_json::json!({ "Exif:FocalLength": "4.2", "Exif:BodySerialNumber": "7" }));
        let badge = intrinsic_badge(&v, Some(&intrinsic("estimated"))).unwrap();
        assert_eq!(badge.color, YELLOW);
        assert_eq!(texts(&badge)[0], "Camera Intrinsics: Approximated");
        assert!(!texts(&badge).iter().any(|l| l.contains("SerialNumber")));
        let unknown = intrinsic_badge(&v, None).unwrap();
        assert_eq!(unknown.color, theme::WARNING);
        assert!(intrinsic_badge(&v, Some(&intrinsic("none"))).is_none());
        assert!(intrinsic_badge(&v, Some(&intrinsic(""))).is_none());
    }
}
