//! The 2D viewer: one image, panned and zoomed, with upstream's overlays of
//! features and shapes, its sequence player under it and its metadata beside
//! it.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Vec2, pos2, vec2,
};

use eframe::egui_wgpu::RenderState;

use crate::{
    canvas::Canvas,
    features::{Features, Providers, Request},
    icons,
    images::{Entry, Images},
    model::Viewpoint,
    overlay::Placement,
    response::Response,
    sfm_stats::{Panel, SfmStats},
    shapes::{self, Shape},
    theme::{self, Tip},
};

pub struct Viewer2d {
    /// Screen points for one pixel of the image.
    zoom: f32,
    /// Where the image's top left corner is, from the top left of the panel.
    pan: Vec2,
    /// The size of the image last shown: another size is fitted anew.
    size: Option<[usize; 2]>,
    fit: bool,
    player: Player,
    metadata: bool,
    search: String,
    /// Where the metadata's values start, as a part of its width.
    split: f32,
    pub features: Features,
    pub stats: SfmStats,
    response: Response,
    /// Where large overlays are drawn, when there is a GPU.
    canvas: Option<Canvas>,
}

/// Upstream's `SequencePlayer`: steps through the images at a frame rate.
struct Player {
    playing: bool,
    repeat: bool,
    fps: f32,
    /// When the shown frame was stepped to.
    stepped: Instant,
}

impl Viewer2d {
    pub fn new(render: Option<RenderState>) -> Self {
        Self {
            canvas: render.map(Canvas::new),
            ..Self::default()
        }
    }
}

impl Default for Viewer2d {
    fn default() -> Self {
        Self {
            canvas: None,
            zoom: 1.0,
            pan: Vec2::ZERO,
            size: None,
            fit: true,
            player: Player {
                playing: false,
                repeat: false,
                fps: 24.0,
                stepped: Instant::now(),
            },
            metadata: false,
            search: String::new(),
            split: 0.4,
            features: Features::default(),
            stats: SfmStats::default(),
            response: Response::default(),
        }
    }
}

/// Where the image comes from: the gallery, or an output of a node.
pub struct Sources<'a> {
    pub names: &'a [String],
    pub chosen: &'a mut usize,
}

/// What is drawn over the image.
pub struct Overlays {
    /// What the features overlay reads, and the nodes it comes from.
    pub request: Request,
    pub providers: Providers,
    /// The shapes of the selected node in this view.
    pub shapes: Vec<Shape>,
    /// The Exif orientation the image is shown turned by.
    pub orientation: u8,
    pub view: Option<u32>,
    /// The active `LdrToHdrCalibration`'s label, and its response file for the
    /// view once it is computed.
    pub calibration: Option<(String, Option<PathBuf>)>,
}

/// What the viewer shows and changes.
pub struct Shown<'a> {
    pub overlays: Overlays,
    pub file: Option<&'a Path>,
    pub sources: Sources<'a>,
    /// The images in the gallery's order, which the player steps through.
    pub views: &'a [Viewpoint],
    pub picked: &'a mut Option<i64>,
    /// The picked view's metadata, when its own image is shown.
    pub metadata: Option<&'a serde_json::Map<String, serde_json::Value>>,
    /// The file shown for a view, to read the next one ahead while playing.
    pub file_of: &'a dyn Fn(&Viewpoint) -> Option<PathBuf>,
}

impl Viewer2d {
    #[cfg(feature = "screenshot")]
    pub fn show_metadata(&mut self) {
        self.metadata = true;
    }

    /// Draws the viewer; whether the player picked another view.
    pub fn ui(&mut self, ui: &mut egui::Ui, images: &Images, shown: Shown) -> bool {
        let before = *shown.picked;
        egui::Panel::bottom("sequence player")
            .frame(
                egui::Frame::NONE
                    .fill(theme::window())
                    .inner_margin(egui::Margin::symmetric(4, 2)),
            )
            .show(ui, |ui| {
                self.player(
                    ui,
                    images,
                    shown.views,
                    shown.picked,
                    shown.file,
                    shown.file_of,
                )
            });
        self.features
            .update(ui.ctx(), shown.overlays.request.clone());
        let area = self.image(ui, images, shown.file, shown.sources, &shown.overlays);
        // Over the image, above the toolbar, as upstream's.
        let above = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - 30.0));
        let overlays = &shown.overlays;
        self.stats.ui(
            ui,
            above,
            overlays.request.sfm.as_ref(),
            &overlays.request.tracks,
            overlays.view,
        );
        let response = overlays
            .calibration
            .as_ref()
            .and_then(|(_, f)| f.as_deref());
        self.response.ui(ui, above, response);
        if self.features.on {
            // Upstream's information on the features, at the bottom left.
            egui::Area::new(egui::Id::unique("features info"))
                .pivot(Align2::LEFT_BOTTOM)
                .fixed_pos(pos2(area.left() + 4.0, area.bottom() - 34.0))
                .constrain_to(area)
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE
                        .fill(theme::window().gamma_multiply(0.85))
                        .corner_radius(2)
                        .inner_margin(egui::Margin::same(4))
                        .show(ui, |ui| {
                            self.features
                                .info(ui, &shown.overlays.providers, shown.overlays.view);
                        });
                });
        }
        if self.metadata {
            // Over the image's right side, above the toolbar, as upstream's.
            let width = 350.0f32.min(area.width() * 0.7);
            let rect = Rect::from_min_max(
                pos2(area.right() - width, area.top()),
                pos2(area.right(), area.bottom() - 30.0),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            egui::Frame::NONE
                .fill(theme::window().gamma_multiply(0.95))
                .inner_margin(egui::Margin::same(4))
                .show(&mut child, |ui| {
                    ui.set_min_size(rect.size() - vec2(8.0, 8.0));
                    self.metadata_view(ui, shown.metadata);
                });
        }
        *shown.picked != before
    }

    /// Draws the image and its toolbar; where.
    fn image(
        &mut self,
        ui: &mut egui::Ui,
        images: &Images,
        file: Option<&Path>,
        sources: Sources,
        overlays: &Overlays,
    ) -> Rect {
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, theme::backdrop());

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
            let place = Placement {
                orientation: overlays.orientation,
                shown: full,
                origin: shown.min,
                zoom: self.zoom,
            };
            shapes::paint(&painter, &overlays.shapes, &place);
            if self.features.on
                && let Some(view) = overlays.view
            {
                self.features
                    .paint(&painter, view, &place, area, self.canvas.as_mut());
            }
            if let Some(at) = response.hover_pos() {
                let p = (at - shown.min) / self.zoom;
                if p.x >= 0.0 && p.y >= 0.0 && p.x < full.x && p.y < full.y {
                    pixel = Some(p);
                }
            }
        }
        let note = match (&entry, file) {
            (_, None) => Some(("Pick an image in the gallery".to_owned(), theme::weak())),
            (Entry::Failed(error), Some(file)) => {
                Some((format!("{}: {error}", file.display()), theme::WARNING))
            }
            (Entry::Pending, Some(_)) => Some(("Reading…".to_owned(), theme::weak())),
            _ => None,
        };
        if let Some((text, color)) = note {
            painter.text(
                area.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(13.0),
                color,
            );
        }
        if let Some(file) = file {
            let text = file.display().to_string();
            let at = area.left_top() + vec2(8.0, 6.0);
            // Over the image: light on a dark backing in both palettes.
            let light = Color32::from_gray(220);
            let galley = painter.layout_no_wrap(text, FontId::proportional(11.0), light);
            let back = Rect::from_min_size(at - vec2(4.0, 2.0), galley.size() + vec2(8.0, 4.0));
            painter.rect_filled(back, 3.0, Color32::from_black_alpha(140));
            painter.galley(at, galley, light);
        }
        self.toolbar(ui, area, sources, pixel, waiting, overlays);
        area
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
        overlays: &Overlays,
    ) {
        theme::toolbar(ui, area, true, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(icons::with(icons::CENTER_FOCUS_STRONG, "Fit"))
                    .tip("Fit the image (double-click)")
                    .clicked()
                {
                    self.fit = true;
                }
                let ppp = ui.ctx().pixels_per_point();
                if ui
                    .button("1:1")
                    .tip("One pixel of the image for one of the screen")
                    .clicked()
                {
                    self.zoom_at(area.size() / 2.0, 1.0 / ppp);
                }
                ui.label(format!("{:.0}%", self.zoom * ppp * 100.0));
                if waiting {
                    ui.label(RichText::new("preview").color(theme::weak()));
                }
                if let Some(p) = pixel {
                    ui.label(
                        RichText::new(format!("{:.0}, {:.0}", p.x.floor(), p.y.floor()))
                            .monospace()
                            .color(theme::weak()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Upstream shows one of these at a time.
                    if theme::check(ui, &mut self.metadata, icons::INFO_OUTLINE)
                        .tip("Image Metadata")
                        .clicked()
                        && self.metadata
                    {
                        self.stats.shown = None;
                    }
                    let calibration = overlays.calibration.as_ref().map(|(label, _)| label);
                    ui.add_enabled_ui(calibration.is_some(), |ui| {
                        theme::check(ui, &mut self.response.on, icons::TIMELINE)
                    })
                    .inner
                    .tip(format!(
                        "Display Camera Response Function: {}",
                        calibration.map_or("No Node", String::as_str)
                    ));
                    let sfm = overlays.request.sfm.is_some();
                    let label = |what: &str| match &overlays.providers.sfm {
                        Some(node) if sfm => format!("StructureFromMotion {what}: {node}"),
                        _ => format!("StructureFromMotion {what}"),
                    };
                    for (panel, icon, what, enabled) in [
                        (Panel::Global, icons::LANGUAGE, "Global Statistics", sfm),
                        (
                            Panel::View,
                            icons::ASSESSMENT,
                            "Statistics",
                            sfm && overlays.view.is_some(),
                        ),
                    ] {
                        let mut on = self.stats.shown == Some(panel);
                        let clicked = ui
                            .add_enabled_ui(enabled, |ui| theme::check(ui, &mut on, icon))
                            .inner
                            .tip(label(what))
                            .clicked();
                        if clicked {
                            self.stats.shown = on.then_some(panel);
                            if on {
                                self.metadata = false;
                            }
                        }
                    }
                    theme::check(ui, &mut self.features.on, icons::SCATTER_PLOT)
                        .tip("Display Features");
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
        });
    }

    /// Upstream's sequence player: previous, frame, next, play, the timeline,
    /// the frame rate and repeat.
    fn player(
        &mut self,
        ui: &mut egui::Ui,
        images: &Images,
        views: &[Viewpoint],
        picked: &mut Option<i64>,
        file: Option<&Path>,
        file_of: &dyn Fn(&Viewpoint) -> Option<PathBuf>,
    ) {
        let count = views.len();
        let at = views.iter().position(|v| Some(v.view_id) == *picked);
        let mut frame = at.unwrap_or(0);
        let last = count.saturating_sub(1);
        let player = &mut self.player;
        if count == 0 {
            player.playing = false;
        }
        ui.horizontal(|ui| {
            theme::flat(ui);
            ui.add_enabled_ui(count > 0, |ui| {
                if ui
                    .button(icons::NAVIGATE_BEFORE)
                    .tip("Previous Frame")
                    .clicked()
                {
                    frame = frame.saturating_sub(1);
                }
                let mut shown = frame;
                ui.add(egui::DragValue::new(&mut shown).range(0..=last))
                    .tip("Frame");
                frame = shown;
                if ui.button(icons::NAVIGATE_NEXT).tip("Next Frame").clicked() {
                    frame = (frame + 1).min(last);
                }
                let (icon, tip) = if player.playing {
                    (icons::PAUSE_CIRCLE, "Pause Player")
                } else {
                    (icons::PLAY_CIRCLE, "Play Sequence")
                };
                let play = egui::Button::new(RichText::new(icon).size(18.0));
                if ui.add(play).tip(tip).clicked() {
                    player.playing = !player.playing;
                    if player.playing && frame == last && !player.repeat {
                        frame = 0;
                    }
                    player.stepped = Instant::now();
                }
            });
            let right = 150.0;
            let width = (ui.available_width() - right).max(60.0);
            if let Some(chosen) = timeline(ui, width, frame, count) {
                frame = chosen;
                player.playing = false;
            }
            ui.add(
                egui::DragValue::new(&mut player.fps)
                    .range(1.0..=120.0)
                    .speed(0.2)
                    .fixed_decimals(0)
                    .suffix(" FPS"),
            )
            .tip("Frames per second");
            theme::check(ui, &mut player.repeat, icons::REPEAT).tip("Repeat");
        });

        // Playing: the next frame once its time has come and the shown image
        // was read, as upstream waits for it.
        if player.playing && count > 0 {
            let step = Duration::from_secs_f32(1.0 / player.fps);
            let ready = file.is_none_or(|f| matches!(images.full(f), Entry::Ready(..)));
            let next = if frame >= last {
                player.repeat.then_some(0)
            } else {
                Some(frame + 1)
            };
            match next {
                None => player.playing = false,
                Some(next) => {
                    // Read the next image meanwhile.
                    if let Some(path) = file_of(&views[next]) {
                        images.full(&path);
                    }
                    let elapsed = player.stepped.elapsed();
                    if ready && elapsed >= step {
                        frame = next;
                        player.stepped = Instant::now();
                    }
                    ui.ctx().request_repaint_after(
                        step.saturating_sub(elapsed).max(Duration::from_millis(5)),
                    );
                }
            }
        }
        if count > 0 && Some(frame) != at {
            *picked = Some(views[frame].view_id);
        }
    }

    /// Upstream's `ImageMetadataView`: exposure, aperture and ISO, then every
    /// entry by group, filtered by a search.
    fn metadata_view(
        &mut self,
        ui: &mut egui::Ui,
        metadata: Option<&serde_json::Map<String, serde_json::Value>>,
    ) {
        let Some(metadata) = metadata else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("No metadata: only the gallery's images have theirs read")
                        .color(theme::weak()),
                );
            });
            return;
        };
        let text = |key: &str| {
            metadata
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
        };
        ui.horizontal(|ui| {
            ui.label(icons::SHUTTER_SPEED);
            ui.label(exposure(text("ExposureTime")));
            ui.add_space(4.0);
            ui.label(icons::CAMERA);
            let f = text("FNumber");
            ui.label(if f.is_empty() {
                String::new()
            } else {
                format!("f/{f}")
            });
            ui.add_space(4.0);
            ui.label(icons::ISO);
            ui.label(text("Exif:ISOSpeedRatings"));
        });
        ui.horizontal(|ui| {
            ui.label(icons::SEARCH);
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search")
                    .desired_width(f32::INFINITY),
            );
        });
        let entries = entries(metadata, &self.search);
        let gps = gps(metadata);
        let width = ui.available_width();
        let mut split = self.split;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(ui.available_height() - if gps.is_some() { 64.0 } else { 0.0 })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut group = None;
                let top = ui.cursor().top();
                for entry in &entries {
                    if group != Some(&entry.group) {
                        group = Some(&entry.group);
                        let (rect, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
                        ui.painter().rect_filled(rect, 0.0, theme::palette().mid);
                        ui.painter().text(
                            rect.left_center() + vec2(6.0, 0.0),
                            Align2::LEFT_CENTER,
                            &entry.group,
                            FontId::proportional(12.0),
                            theme::text(),
                        );
                    }
                    row(ui, width, split, &entry.key, &entry.value);
                }
                // The line between keys and values, dragged as upstream's.
                let x = ui.min_rect().left() + width * split;
                let line = Rect::from_x_y_ranges(x - 3.0..=x + 3.0, top..=ui.min_rect().bottom());
                let handle = ui.interact(line, egui::Id::unique("metadata split"), Sense::drag());
                if handle.dragged() {
                    split = (split + handle.drag_delta().x / width).clamp(0.2, 0.8);
                }
                if handle.hovered() || handle.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                ui.painter()
                    .vline(x, line.y_range(), Stroke::new(1.0, theme::palette().mid));
            });
        self.split = split;
        if let Some((latitude, longitude, altitude)) = gps {
            ui.separator();
            ui.label(theme::bold("GPS"));
            ui.label(format!("{latitude:.6}, {longitude:.6}, {altitude} m"));
            let url = format!(
                "https://www.openstreetmap.org/?mlat={latitude}&mlon={longitude}#map=16/{latitude}/{longitude}"
            );
            ui.hyperlink_to("Show on OpenStreetMap", url);
        }
    }
}

/// One line of the metadata: key, then value from `split` of the width on.
fn row(ui: &mut egui::Ui, width: f32, split: f32, key: &str, value: &str) {
    let font = FontId::proportional(12.0);
    let key_width = width * split - 10.0;
    let value_width = width * (1.0 - split) - 10.0;
    let painter = ui.painter();
    let key = painter.layout(key.to_owned(), font.clone(), theme::text(), key_width);
    let value = painter.layout(value.to_owned(), font, theme::text(), value_width);
    let height = key.size().y.max(value.size().y) + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    painter.galley(rect.min + vec2(6.0, 2.0), key, theme::text());
    painter.galley(
        rect.min + vec2(width * split + 4.0, 2.0),
        value,
        theme::text(),
    );
}

/// A metadata entry as upstream lists it.
struct MetadataEntry {
    group: String,
    key: String,
    value: String,
}

/// The entries whose `group:key=value` holds the search, case ignored, sorted
/// by it as upstream's.
fn entries(
    metadata: &serde_json::Map<String, serde_json::Value>,
    search: &str,
) -> Vec<MetadataEntry> {
    let search = search.to_lowercase();
    let mut entries: Vec<(String, MetadataEntry)> = metadata
        .iter()
        .map(|(name, value)| {
            let (group, key) = name
                .rsplit_once(':')
                .or_else(|| name.rsplit_once('/'))
                .unwrap_or(("-", name));
            let value = value.as_str().unwrap_or_default().to_owned();
            let raw = format!("{group}:{key}={value}");
            (
                raw,
                MetadataEntry {
                    group: group.to_owned(),
                    key: key.to_owned(),
                    value,
                },
            )
        })
        .filter(|(raw, _)| search.is_empty() || raw.to_lowercase().contains(&search))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.into_iter().map(|(_, entry)| entry).collect()
}

/// Upstream's exposure: "1/250" below a second, else as written.
fn exposure(text: &str) -> String {
    match text.parse::<f64>() {
        Ok(seconds) if seconds > 0.0 && seconds < 1.0 => format!("1/{:.0}", 1.0 / seconds),
        _ => text.to_owned(),
    }
}

/// Latitude, longitude and altitude, from degrees, minutes and seconds as
/// upstream reads them.
fn gps(metadata: &serde_json::Map<String, serde_json::Value>) -> Option<(f64, f64, String)> {
    let text = |key: &str| metadata.get(key).and_then(|v| v.as_str());
    let degrees = |value: &str, reference: Option<&str>| {
        let mut sum = 0.0;
        for (i, part) in value.split(',').enumerate() {
            sum += part.trim().parse::<f64>().ok()? / 60f64.powi(i as i32);
        }
        Some(if matches!(reference, Some("S" | "W")) {
            -sum
        } else {
            sum
        })
    };
    let latitude = degrees(text("GPS:Latitude")?, text("GPS:LatitudeRef"))?;
    let longitude = degrees(text("GPS:Longitude")?, text("GPS:LongitudeRef"))?;
    let altitude = text("GPS:Altitude").unwrap_or("0").to_owned();
    Some((latitude, longitude, altitude))
}

/// Upstream's timeline: a tick for each frame, numbered as space allows, and
/// the current frame marked; the frame clicked or dragged to.
fn timeline(ui: &mut egui::Ui, width: f32, frame: usize, count: usize) -> Option<usize> {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click_and_drag());
    let painter = ui.painter_at(rect.expand(2.0));
    let p = theme::palette();
    let inner = rect.shrink2(vec2(10.0, 0.0));
    let last = count.saturating_sub(1).max(1) as f32;
    let x_of = |f: usize| inner.left() + inner.width() * f as f32 / last;
    let rail = inner.top() + 8.0;
    painter.hline(inner.x_range(), rail, Stroke::new(2.0, p.mid));
    if count > 0 {
        // Numbers at least 40 points apart: 1, 2, 5, 10, 20, 50…
        let per = inner.width() / last;
        let mut step = 1;
        for candidate in [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000] {
            step = candidate;
            if per * candidate as f32 >= 40.0 {
                break;
            }
        }
        for f in 0..count {
            let x = x_of(f);
            let numbered = f % step == 0;
            if per >= 3.0 || numbered {
                let length = if numbered { 7.0 } else { 4.0 };
                painter.vline(x, rail..=rail + length, Stroke::new(1.0, p.weak));
            }
            if numbered {
                painter.text(
                    pos2(x, rail + 9.0),
                    Align2::CENTER_TOP,
                    f.to_string(),
                    FontId::proportional(10.0),
                    p.weak,
                );
            }
        }
        let x = x_of(frame.min(count - 1));
        painter.vline(x, rect.top()..=rect.bottom(), Stroke::new(2.0, p.highlight));
        let marker = vec![
            pos2(x - 6.0, rect.top()),
            pos2(x + 6.0, rect.top()),
            pos2(x, rect.top() + 7.0),
        ];
        painter.add(egui::Shape::convex_polygon(
            marker,
            p.highlight,
            Stroke::NONE,
        ));
    }
    let response = response.tip("Frame");
    if count > 0
        && (response.clicked() || response.dragged())
        && let Some(at) = response.interact_pointer_pos()
    {
        let f = ((at.x - inner.left()) / inner.width() * last).round();
        return Some((f.max(0.0) as usize).min(count - 1));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_as_upstream_lists_it() {
        let metadata = serde_json::json!({
            "Make": "Apple", "Exif:FNumber": "1.8", "GPS:Latitude": "37, 46, 30",
            "GPS:LatitudeRef": "N", "GPS:Longitude": "122, 25, 9.6", "GPS:LongitudeRef": "W",
            "oiio/ColorSpace": "sRGB",
        });
        let metadata = metadata.as_object().unwrap();
        let all = entries(metadata, "");
        let groups: Vec<_> = all
            .iter()
            .map(|e| (e.group.as_str(), e.key.as_str()))
            .collect();
        assert_eq!(
            groups,
            [
                ("-", "Make"),
                ("Exif", "FNumber"),
                ("GPS", "Latitude"),
                ("GPS", "LatitudeRef"),
                ("GPS", "Longitude"),
                ("GPS", "LongitudeRef"),
                ("oiio", "ColorSpace"),
            ]
        );
        assert_eq!(entries(metadata, "apple").len(), 1);
        let (latitude, longitude, altitude) = gps(metadata).unwrap();
        assert!((latitude - 37.775).abs() < 1e-9);
        assert!((longitude + 122.4193333).abs() < 1e-6);
        assert_eq!(altitude, "0");
        assert_eq!(exposure("0.004"), "1/250");
        assert_eq!(exposure("2"), "2");
    }
}
