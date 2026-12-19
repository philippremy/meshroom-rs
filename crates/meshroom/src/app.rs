//! The window: a toolbar, the docked panels and a line at the bottom.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Id, Key, Rect, RichText, ViewportCommand, vec2};
use eframe::egui_wgpu::RenderState;
use egui_dock::tab_viewer::OnCloseResponse;
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};

use crate::{
    features,
    gallery::{self, Gallery},
    graph::Canvas,
    icons,
    images::Images,
    inspector::Inspector,
    log::Log,
    model::{self, Document, Viewpoint},
    shapes,
    theme::{self, Tip},
    view3d::View3d,
    viewer2d::{self, Viewer2d},
};

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
enum Tab {
    Gallery,
    Image,
    Viewer3d,
    Graph,
    Node,
    Log,
}

/// What the tabs show.
struct Panels {
    document: Option<Document>,
    selected: Option<usize>,
    canvas: Canvas,
    inspector: Inspector,
    log: Log,
    images: Images,
    gallery: Gallery,
    viewer2d: Viewer2d,
    view3d: Option<View3d>,
    /// The `CameraInit` whose images the gallery shows, and those images.
    camera_init: Option<String>,
    views: Vec<Viewpoint>,
    intrinsics: Vec<model::Intrinsic>,
    /// The view shown in the 2D viewer.
    picked: Option<i64>,
    /// The node whose image outputs the 2D viewer can show, and which: 0 is
    /// the gallery's image.
    displayed: Option<String>,
    source: usize,
    /// The nodes the features overlay takes its data from.
    active: features::Active,
    /// The shapes of the selected node in the picked view, read once.
    shapes: Option<((usize, i64), Vec<shapes::Shape>)>,
    /// Why there is no project, or why the last one was not opened.
    message: Option<String>,
}

pub struct App {
    dock: DockState<Tab>,
    panels: Panels,
    #[cfg(feature = "screenshot")]
    pub capture: Option<crate::capture::Capture>,
}

impl App {
    pub fn new(
        ctx: &egui::Context,
        render: Option<RenderState>,
        document: Option<Document>,
    ) -> Self {
        // Upstream's arrangement: images above, graph below.
        let mut dock = DockState::new(vec![Tab::Gallery]);
        let surface = dock.main_surface_mut();
        let [top, bottom] = surface.split_below(NodeIndex::root(), 0.55, vec![Tab::Graph]);
        let [_, image] = surface.split_right(top, 0.27, vec![Tab::Image]);
        surface.split_right(image, 0.42, vec![Tab::Viewer3d]);
        surface.split_right(bottom, 0.6, vec![Tab::Node, Tab::Log]);
        let mut panels = Panels {
            document: None,
            selected: None,
            canvas: Canvas::default(),
            inspector: Inspector::default(),
            log: Log::default(),
            images: Images::new(ctx),
            gallery: Gallery::default(),
            viewer2d: Viewer2d::new(render.clone()),
            view3d: render.map(View3d::new),
            camera_init: None,
            views: Vec::new(),
            intrinsics: Vec::new(),
            picked: None,
            displayed: None,
            source: 0,
            active: features::Active::default(),
            shapes: None,
            message: None,
        };
        if let Some(document) = document {
            panels.show(document, ctx);
        }
        Self {
            dock,
            panels,
            #[cfg(feature = "screenshot")]
            capture: None,
        }
    }

    #[cfg(feature = "screenshot")]
    pub fn select(&mut self, name: &str) {
        let node = self.panels.document.as_ref().and_then(|d| d.find(name));
        self.panels.select(node);
    }

    #[cfg(feature = "screenshot")]
    pub fn show_metadata(&mut self) {
        self.panels.viewer2d.show_metadata();
    }

    #[cfg(feature = "screenshot")]
    pub fn show_features(&mut self, tracks: bool) {
        self.panels.viewer2d.features.on = true;
        if tracks {
            self.panels.viewer2d.features.show_tracks();
        }
    }

    #[cfg(feature = "screenshot")]
    pub fn show_log(&mut self) {
        if let Some(path) = self.dock.find_tab(&Tab::Log) {
            let _ = self.dock.set_active_tab(path);
        }
    }
}

impl Panels {
    fn open(&mut self, path: &Path, ctx: &egui::Context) {
        match Document::open(path) {
            Ok(document) => {
                self.canvas = Canvas::default();
                self.inspector = Inspector::default();
                self.log = Log::default();
                self.camera_init = None;
                self.shapes = None;
                self.displayed = None;
                self.picked = None;
                self.selected = None;
                self.show(document, ctx);
            }
            Err(error) => self.message = Some(format!("{}: {error}", path.display())),
        }
    }

    /// Takes a project newly read, and what the viewers show of it first.
    fn show(&mut self, document: Document, ctx: &egui::Context) {
        let scene = document
            .default_scene_node()
            .and_then(|n| document.scene_file(n));
        self.document = Some(document);
        self.message = None;
        self.camera_init = None;
        self.views_changed();
        if let Some(view3d) = &mut self.view3d {
            match scene {
                Some(file) => view3d.load(&file, ctx),
                None => view3d.clear(None),
            }
        }
    }

    /// Reads the project and its cache again, keeping the view.
    fn reload(&mut self, ctx: &egui::Context) {
        let Some(document) = &self.document else {
            return;
        };
        match document.reload() {
            Ok(new) => {
                let name = self
                    .selected
                    .and_then(|i| document.nodes.get(i))
                    .map(|n| n.name.clone());
                self.selected = name.and_then(|name| new.find(&name));
                self.document = Some(new);
                self.log.forget();
                self.images.clear();
                self.viewer2d.features.forget();
                self.shapes = None;
                self.message = None;
                self.views_changed();
                // Nodes computed since may now provide the overlays.
                if let Some(document) = &self.document {
                    let init = self.camera_init.as_ref().and_then(|n| document.find(n));
                    self.active.reset(document, init);
                }
                if let Some(view3d) = &mut self.view3d
                    && let Some(file) = view3d.file().map(Path::to_owned)
                {
                    view3d.load(&file, ctx);
                }
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    /// Takes the images of the chosen `CameraInit`, or of the first one.
    fn views_changed(&mut self) {
        let Some(document) = &self.document else {
            return;
        };
        let inits = document.camera_inits();
        let chosen = self
            .camera_init
            .as_ref()
            .and_then(|name| document.find(name));
        let chosen = chosen
            .filter(|i| inits.contains(i))
            .or(inits.first().copied());
        if self.camera_init != chosen.map(|i| document.nodes[i].name.clone()) {
            self.active.reset(document, chosen);
        }
        self.camera_init = chosen.map(|i| document.nodes[i].name.clone());
        self.views = chosen.map(|i| document.viewpoints(i)).unwrap_or_default();
        // As upstream's gallery and sequence player: by file name, then path.
        self.views
            .sort_by(|a, b| (a.path.file_name(), &a.path).cmp(&(b.path.file_name(), &b.path)));
        self.intrinsics = chosen.map(|i| document.intrinsics(i)).unwrap_or_default();
        if !self.views.iter().any(|v| Some(v.view_id) == self.picked) {
            self.picked = self.views.first().map(|v| v.view_id);
        }
    }

    fn select(&mut self, node: Option<usize>) {
        self.selected = node;
        let Some(document) = &self.document else {
            return;
        };
        // As upstream, the images are those that the selected node works on.
        let init = node.and_then(|n| document.camera_init_of(n));
        if let Some(init) = init.map(|i| document.nodes[i].name.clone())
            && self.camera_init.as_ref() != Some(&init)
        {
            self.camera_init = Some(init);
            self.views_changed();
        }
    }

    /// Shows what a node computed in the viewers.
    fn open_node(&mut self, node: usize, ctx: &egui::Context) {
        let Some(document) = &self.document else {
            return;
        };
        self.active.activate(document, node);
        let images = document.image_outputs(node);
        if !images.is_empty() {
            self.displayed = Some(document.nodes[node].name.clone());
            self.source = 1;
        }
        if let Some(view3d) = &mut self.view3d
            && let Some(file) = document.scene_file(node)
        {
            view3d.load(&file, ctx);
        }
    }

    /// The shapes of the selected node in the picked view.
    fn shapes(&mut self) -> Vec<shapes::Shape> {
        let (Some(document), Some(node), Some(picked)) =
            (&self.document, self.selected, self.picked)
        else {
            return Vec::new();
        };
        if self.shapes.as_ref().map(|(key, _)| *key) != Some((node, picked)) {
            let found = match shapes::has_shapes(document, node) {
                true => shapes::of_node(document, node, picked),
                false => Vec::new(),
            };
            self.shapes = Some(((node, picked), found));
        }
        self.shapes
            .as_ref()
            .map(|(_, s)| s.clone())
            .unwrap_or_default()
    }

    /// The image the 2D viewer shows, the names of what it can show, and the
    /// template of the chosen node output, if one is.
    fn image(&mut self) -> (Option<PathBuf>, Vec<String>, Option<String>) {
        let mut names = vec!["Image Gallery".to_owned()];
        let view = self.views.iter().find(|v| Some(v.view_id) == self.picked);
        let mut templates = Vec::new();
        if let Some(document) = &self.document
            && let Some(node) = self.displayed.as_ref().and_then(|n| document.find(n))
        {
            for (name, template) in document.image_outputs(node) {
                names.push(format!("{}.{name}", document.nodes[node].label));
                templates.push(template);
            }
        }
        self.source = self.source.min(names.len() - 1);
        let template = (self.source > 0).then(|| templates.swap_remove(self.source - 1));
        let file = view.and_then(|view| file_of(template.as_deref(), view));
        (file, names, template)
    }

    /// Picks the image before or after the picked one.
    fn step(&mut self, by: isize) {
        let at = self
            .views
            .iter()
            .position(|v| Some(v.view_id) == self.picked);
        if let Some(at) = at {
            let next = (at as isize + by).clamp(0, self.views.len() as isize - 1);
            self.picked = Some(self.views[next as usize].view_id);
            self.gallery.reveal();
        }
    }
}

impl TabViewer for Panels {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> Id {
        Id::unique(*tab)
    }

    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        let (icon, name) = match tab {
            Tab::Gallery => (icons::PHOTO_LIBRARY, "Image Gallery"),
            Tab::Image => (icons::IMAGE, "Image Viewer"),
            Tab::Viewer3d => (icons::VIDEOCAM, "3D Viewer"),
            Tab::Graph => (icons::ACCOUNT_TREE, "Graph Editor"),
            Tab::Node => (icons::TUNE, "Node Editor"),
            Tab::Log => (icons::BUILD, "Log"),
        };
        icons::with(icon, name).into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        if self.document.is_none() {
            if *tab == Tab::Graph {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        "Drop a project file here, or start with one:\n\
                         meshroom PROJECT.mg\n\
                         meshroom -p photogrammetry",
                    );
                });
            }
            return;
        }
        match tab {
            Tab::Gallery => {
                let reconstructed = self
                    .view3d
                    .as_ref()
                    .map(View3d::reconstructed)
                    .unwrap_or_default();
                let document = self.document.as_ref().expect("a project");
                let inits = document.camera_inits();
                let sources: Vec<String> = inits
                    .iter()
                    .map(|&i| document.nodes[i].label.clone())
                    .collect();
                let mut source = inits
                    .iter()
                    .position(|&i| Some(&document.nodes[i].name) == self.camera_init.as_ref())
                    .unwrap_or(0);
                let before = source;
                let views = gallery::Views {
                    views: &self.views,
                    intrinsics: &self.intrinsics,
                    picked: &mut self.picked,
                    reconstructed: &reconstructed,
                    sources: &sources,
                    source: &mut source,
                };
                self.gallery.ui(ui, &self.images, views);
                if source != before {
                    self.camera_init = Some(document.nodes[inits[source]].name.clone());
                    self.views_changed();
                }
            }
            Tab::Image => {
                let shapes = self.shapes();
                let (file, names, template) = self.image();
                // The metadata of the view, when its own image is shown.
                let metadata = (template.is_none())
                    .then(|| self.views.iter().find(|v| Some(v.view_id) == self.picked))
                    .flatten()
                    .map(|v| &v.metadata);
                let view = self.views.iter().find(|v| Some(v.view_id) == self.picked);
                let document = self.document.as_ref().expect("a project");
                let view_ids: Vec<u32> = self.views.iter().map(|v| v.view_id as u32).collect();
                let (request, providers) = self.active.request(document, &view_ids);
                // Features and shapes are in the pixels of the file, which the
                // gallery's images are shown turned by their orientation.
                let orientation = match (&template, view) {
                    (None, Some(view)) => view
                        .metadata("Orientation")
                        .and_then(|o| o.trim().parse().ok())
                        .unwrap_or(1),
                    _ => 1,
                };
                let overlays = viewer2d::Overlays {
                    request,
                    providers,
                    shapes,
                    orientation,
                    view: self.picked.map(|v| v as u32),
                };
                let shown = viewer2d::Shown {
                    overlays,
                    file: file.as_deref(),
                    sources: viewer2d::Sources {
                        names: &names,
                        chosen: &mut self.source,
                    },
                    views: &self.views,
                    picked: &mut self.picked,
                    metadata,
                    file_of: &|view| file_of(template.as_deref(), view),
                };
                if self.viewer2d.ui(ui, &self.images, shown) {
                    self.gallery.reveal();
                }
            }
            Tab::Viewer3d => match &mut self.view3d {
                Some(view3d) => {
                    if let Some(view) = view3d.ui(ui) {
                        self.picked = Some(view);
                        self.gallery.reveal();
                    }
                }
                None => {
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new("No GPU drawing available").color(theme::weak()));
                    });
                }
            },
            Tab::Graph => {
                let document = self.document.as_ref().expect("a project");
                let mut selected = self.selected;
                let opened = self.canvas.ui(ui, document, &mut selected);
                if selected != self.selected {
                    self.select(selected);
                }
                if let Some(node) = opened {
                    self.open_node(node, ui.ctx());
                }
            }
            Tab::Node => {
                let document = self.document.as_ref().expect("a project");
                if let Some(node) = self.inspector.ui(ui, document, self.selected) {
                    self.select(Some(node));
                }
            }
            Tab::Log => {
                let document = self.document.as_ref().expect("a project");
                self.log.ui(ui, document, self.selected);
            }
        }
    }

    fn on_close(&mut self, _tab: &mut Tab) -> OnCloseResponse {
        OnCloseResponse::Ignore
    }

    fn scroll_bars(&self, _tab: &Tab) -> [bool; 2] {
        [false, false]
    }
}

impl eframe::App for App {
    #[cfg(feature = "screenshot")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if let Some(capture) = &mut self.capture {
            capture.input(input);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(feature = "screenshot")]
        if let Some(capture) = &mut self.capture {
            capture.frame(&ctx);
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            self.panels.open(&path, &ctx);
            if let Some(document) = &self.panels.document {
                ctx.send_viewport_cmd(ViewportCommand::Title(window_title(Some(document))));
            }
        }
        // Keys typed into a field are not commands.
        if ctx.memory(|m| m.focused().is_none()) {
            // Upstream's shortcut for its light and dark palettes.
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::P)
            }) {
                theme::toggle(&ctx);
            }
            if ctx.input(|i| i.key_pressed(Key::F5)) {
                self.panels.reload(&ctx);
            }
            if ctx.input(|i| i.key_pressed(Key::F)) {
                self.panels.canvas.fit();
            }
            if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                self.panels.step(-1);
            }
            if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
                self.panels.step(1);
            }
        }
        if let Some(view3d) = &mut self.panels.view3d {
            view3d.pick(self.panels.picked);
        }

        egui::Panel::top("toolbar")
            .frame(bar_frame())
            .show(ui, |ui| {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.heading("Meshroom");
                    ui.separator();
                    if let Some(document) = &self.panels.document {
                        ui.label(document.title());
                        ui.label(
                            RichText::new(icons::with(icons::LOCK, "read only"))
                                .small()
                                .color(theme::weak()),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let button = egui::Button::new(icons::with(icons::REFRESH, "Reload"));
                        let ready = self.panels.document.is_some();
                        if ui.add_enabled(ready, button).tip("F5").clicked() {
                            self.panels.reload(&ctx);
                        }
                    });
                });
                if let Some(document) = &self.panels.document {
                    progress(ui, document);
                }
            });
        egui::Panel::bottom("status")
            .frame(bar_frame())
            .show(ui, |ui| {
                let cache = self
                    .panels
                    .document
                    .as_ref()
                    .and_then(|d| d.cache_dir.as_ref());
                match (&self.panels.message, cache) {
                    (Some(message), _) => ui.colored_label(theme::ERROR, message),
                    (None, Some(cache)) => ui.label(
                        RichText::new(format!("Cache: {}", cache.display()))
                            .small()
                            .color(theme::weak()),
                    ),
                    (None, None) => ui.label(
                        RichText::new("Not saved: no cache")
                            .small()
                            .color(theme::weak()),
                    ),
                }
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                DockArea::new(&mut self.dock)
                    .style(theme::dock(ui.style()))
                    .show_leaf_close_all_buttons(false)
                    .show_leaf_collapse_buttons(false)
                    .show_close_buttons(false)
                    .show_inside(ui, &mut self.panels);
            });
    }
}

/// Upstream's top bar and status bar.
fn bar_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(theme::bar())
        .inner_margin(egui::Margin::symmetric(8, 2))
}

/// The file a view shows: its own image, or a node's output for it.
fn file_of(template: Option<&str>, view: &Viewpoint) -> Option<PathBuf> {
    match template {
        None => Some(view.path.clone()),
        Some(template) => model::image_file(template, view),
    }
}

pub fn window_title(document: Option<&Document>) -> String {
    match document {
        Some(document) => format!("{} — Meshroom", document.title()),
        None => "Meshroom".into(),
    }
}

/// Upstream's line under the toolbar: a part for each node, in its status colour.
fn progress(ui: &mut egui::Ui, document: &Document) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), egui::Sense::hover());
    let width = area.width() / document.nodes.len().max(1) as f32;
    for (i, node) in document
        .order
        .iter()
        .map(|&i| &document.nodes[i])
        .enumerate()
    {
        let color = theme::status_color(node.status.status).unwrap_or(theme::window());
        let part = Rect::from_min_size(
            area.min + vec2(width * i as f32, 0.0),
            vec2((width - 2.0).max(1.0), area.height()),
        );
        ui.painter().rect_filled(part, 0.0, color);
    }
}
