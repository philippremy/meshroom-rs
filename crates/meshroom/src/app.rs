//! The window: a toolbar, the docked panels and a line at the bottom.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Id, Key, Rect, RichText, ViewportCommand, vec2};
use eframe::egui_wgpu::RenderState;
use egui_dock::tab_viewer::OnCloseResponse;
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};

use crate::{
    features,
    gallery::{self, Gallery},
    graph::{Action, Canvas},
    history::{Change, History},
    home::{self, Home},
    icons,
    images::Images,
    inspector::Inspector,
    log::Log,
    model::{self, Document, Viewpoint},
    recent::Recent,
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
    /// The changes made, to undo and redo.
    history: History,
    /// The file name being typed to save to.
    save_as: Option<String>,
    /// What waits for an answer about unsaved changes.
    pending: Option<Pending>,
    /// What changes made with the current gesture, such as a drag, share.
    gesture: Option<u64>,
    gestures: u64,
    /// The projects opened and saved last.
    recent: Recent,
    /// The project is let go: back to the home page.
    go_home: bool,
}

/// What discards the changes made, once they are saved or let go.
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    Close,
    Open(PathBuf),
    Home,
}

pub struct App {
    dock: DockState<Tab>,
    panels: Panels,
    /// Shown while there is no project.
    home: Home,
    /// The window's title, as last set.
    title: String,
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
            history: History::default(),
            save_as: None,
            pending: None,
            gesture: None,
            gestures: 0,
            recent: Recent::load(ctx),
            go_home: false,
        };
        if let Some(document) = document {
            panels.start(document, ctx);
        }
        Self {
            dock,
            home: Home::new(),
            title: window_title(panels.document.as_ref(), false),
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

    /// Duplicates the node selected, as D in the graph does.
    #[cfg(feature = "screenshot")]
    pub fn duplicate(&mut self) {
        let name = self
            .panels
            .document
            .as_ref()
            .zip(self.panels.selected)
            .map(|(d, i)| d.nodes[i].name.clone());
        if let Some(name) = name {
            self.panels.change(Change::Duplicate(vec![name]));
        }
    }

    /// Shows a scene file in the 3D viewer, as opening a node does.
    #[cfg(feature = "screenshot")]
    pub fn show_scene(&mut self, file: &Path, ctx: &egui::Context) {
        if let Some(view3d) = &mut self.panels.view3d {
            view3d.load(file, ctx);
        }
    }

    #[cfg(feature = "screenshot")]
    pub fn set_point_size(&mut self, size: f32) {
        if let Some(view3d) = &mut self.panels.view3d {
            view3d.set_point_size(size);
        }
    }

    #[cfg(feature = "screenshot")]
    pub fn show_adding(&mut self) {
        self.panels.canvas.open_adding();
    }

    #[cfg(feature = "screenshot")]
    pub fn show_log(&mut self) {
        if let Some(path) = self.dock.find_tab(&Tab::Log) {
            let _ = self.dock.set_active_tab(path);
        }
    }
}

impl Panels {
    /// Opens a project, once the changes to this one are saved or let go.
    fn request_open(&mut self, path: &Path, ctx: &egui::Context) {
        if self.history.modified() {
            self.pending = Some(Pending::Open(path.into()));
        } else {
            self.open(path, ctx);
        }
    }

    fn open(&mut self, path: &Path, ctx: &egui::Context) {
        match Document::open(path) {
            Ok(document) => self.start(document, ctx),
            Err(error) => self.message = Some(format!("{}: {error}", path.display())),
        }
    }

    /// Shows another project from the start; a file goes first in the
    /// recent projects, as upstream does.
    fn start(&mut self, document: Document, ctx: &egui::Context) {
        self.canvas = Canvas::default();
        self.inspector = Inspector::default();
        self.log = Log::default();
        self.camera_init = None;
        self.shapes = None;
        self.displayed = None;
        self.picked = None;
        self.selected = None;
        if let model::Source::File(path) = &document.source {
            self.recent.add(path);
        }
        self.show(document, ctx);
    }

    /// Back to the home page, once the changes are saved or let go.
    fn request_home(&mut self) {
        if self.history.modified() {
            self.pending = Some(Pending::Home);
        } else {
            self.go_home = true;
        }
    }

    /// Takes a project newly read, and what the viewers show of it first.
    fn show(&mut self, document: Document, ctx: &egui::Context) {
        self.history.clear();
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

    /// Reads the project and its cache again, keeping the view. A project
    /// changed here keeps its changes: only the cache is read again.
    fn reload(&mut self, ctx: &egui::Context) {
        let Some(document) = &self.document else {
            return;
        };
        let read = match self.history.modified() {
            true => Ok(document.with(document.project.clone())),
            false => document.reload(),
        };
        match read {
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

    /// Makes a change to the project, which can be undone.
    fn change(&mut self, change: Change) {
        self.change_joined(change, false);
    }

    /// Makes a change; one that joins goes with the others of the gesture, such
    /// as the values a slider passes while dragged.
    fn change_joined(&mut self, change: Change, joins: bool) {
        let gesture = if joins {
            if self.gesture.is_none() {
                self.gestures += 1;
                self.gesture = Some(self.gestures);
            }
            self.gesture
        } else {
            None
        };
        let Some(document) = &self.document else {
            return;
        };
        let mut project = document.project.clone();
        match change.apply(&mut project, &document.context()) {
            Ok(made) => {
                let before = document.project.clone();
                self.history.record(change.label(), before, gesture);
                self.replace(project);
                if let Some(document) = &self.document
                    && !made.is_empty()
                {
                    self.selected = made.last().and_then(|n| document.find(n));
                    self.canvas.select_only(made);
                }
                self.message = None;
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    fn undo(&mut self) {
        let Some(document) = &self.document else {
            return;
        };
        if let Some(project) = self.history.undo(document.project.clone()) {
            self.replace(project);
        }
    }

    fn redo(&mut self) {
        let Some(document) = &self.document else {
            return;
        };
        if let Some(project) = self.history.redo(document.project.clone()) {
            self.replace(project);
        }
    }

    /// Shows a changed project, keeping what is selected and shown.
    fn replace(&mut self, project: meshroom_core::Project) {
        let Some(document) = &self.document else {
            return;
        };
        let name = self
            .selected
            .and_then(|i| document.nodes.get(i))
            .map(|n| n.name.clone());
        let new = document.with(project);
        self.selected = name.and_then(|name| new.find(&name));
        self.document = Some(new);
        self.shapes = None;
        self.views_changed();
    }

    /// Saves to the project's file; a new project asks for one.
    fn save(&mut self) -> bool {
        let Some(document) = &self.document else {
            return false;
        };
        match &document.source {
            model::Source::File(path) => {
                let path = path.clone();
                self.write(&path)
            }
            model::Source::Pipeline { .. } | model::Source::Empty => {
                self.save_as = Some(String::new());
                false
            }
        }
    }

    /// Writes the project to a file, which it is then the project of.
    fn write(&mut self, path: &Path) -> bool {
        let Some(document) = &self.document else {
            return false;
        };
        match std::fs::write(path, document.saved_text()) {
            Ok(()) => {
                if document.source != model::Source::File(path.into()) {
                    let saved = document.saved_as(path);
                    self.document = Some(saved);
                }
                self.history.mark_saved();
                self.message = None;
                self.recent.add(path);
                true
            }
            Err(error) => {
                self.message = Some(format!("{}: {error}", path.display()));
                false
            }
        }
    }

    /// Goes on with what waited for the changes to be saved or let go.
    fn proceed(&mut self, ctx: &egui::Context) {
        match self.pending.take() {
            Some(Pending::Close) => {
                // Let go: closing again must not ask again.
                self.history.mark_saved();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Some(Pending::Open(path)) => self.open(&path, ctx),
            Some(Pending::Home) => {
                self.history.mark_saved();
                self.go_home = true;
            }
            None => {}
        }
    }

    /// Upstream's Undo, Redo, Save and Save As, as buttons.
    fn edit_buttons(&mut self, ui: &mut egui::Ui) {
        theme::flat(ui);
        let undo = self.history.undo_label().map(|l| format!("Undo \"{l}\""));
        let response = ui
            .add_enabled(undo.is_some(), egui::Button::new(icons::UNDO))
            .tip(undo.unwrap_or_else(|| "Undo".into()) + " (Ctrl+Z)");
        if response.clicked() {
            self.undo();
        }
        let redo = self.history.redo_label().map(|l| format!("Redo \"{l}\""));
        let response = ui
            .add_enabled(redo.is_some(), egui::Button::new(icons::REDO))
            .tip(redo.unwrap_or_else(|| "Redo".into()) + " (Ctrl+Shift+Z)");
        if response.clicked() {
            self.redo();
        }
        let new = matches!(
            self.document.as_ref().map(|d| &d.source),
            Some(model::Source::Pipeline { .. } | model::Source::Empty)
        );
        let response = ui
            .add_enabled(
                new || self.history.modified(),
                egui::Button::new(icons::SAVE),
            )
            .tip("Save (Ctrl+S)");
        if response.clicked() {
            self.save();
        }
        if ui
            .button(icons::SAVE_AS)
            .tip("Save As... (Ctrl+Shift+S)")
            .clicked()
        {
            self.save_as = Some(String::new());
        }
    }

    /// Upstream's question about unsaved changes, and the file to save to.
    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() && self.save_as.is_none() {
            let named = matches!(
                self.document.as_ref().map(|d| &d.source),
                Some(model::Source::File(_))
            );
            let title = match self.document.as_ref().map(|d| &d.source) {
                Some(model::Source::File(path)) => path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                _ => "Unsaved Project".into(),
            };
            let mut answer = None;
            egui::Modal::new(Id::unique("unsaved changes")).show(ctx, |ui| {
                ui.set_width(340.0);
                ui.heading(title);
                ui.add_space(4.0);
                ui.label(if named {
                    "Current project has unsaved modifications."
                } else {
                    "Current project has not been saved."
                });
                ui.label(
                    RichText::new(if named {
                        "Would you like to save those changes?"
                    } else {
                        "Would you like to save this project?"
                    })
                    .color(theme::weak()),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        answer = Some("save");
                    }
                    if ui.button("Discard").clicked() {
                        answer = Some("discard");
                    }
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        answer = Some("cancel");
                    }
                });
            });
            match answer {
                Some("save") => {
                    if self.save() {
                        self.proceed(ctx);
                    }
                }
                Some("discard") => self.proceed(ctx),
                Some(_) => self.pending = None,
                None => {}
            }
        }
        let Some(name) = &mut self.save_as else {
            return;
        };
        let folder = match self.document.as_ref().map(|d| &d.source) {
            Some(model::Source::File(path)) => path.parent().map(Path::to_owned),
            _ => std::env::current_dir().ok(),
        };
        let mut answer = None;
        egui::Modal::new(Id::unique("save as")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading("Save As");
            ui.add_space(4.0);
            ui.label("The project file, with its folder; .mg is added if left out.");
            let field = ui.add(
                egui::TextEdit::singleline(name)
                    .hint_text(
                        folder
                            .as_ref()
                            .map(|f| f.join("project.mg").display().to_string())
                            .unwrap_or_default(),
                    )
                    .desired_width(f32::INFINITY),
            );
            field.request_focus();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let typed = !name.trim().is_empty();
                if ui.add_enabled(typed, egui::Button::new("Save")).clicked()
                    || (typed && ui.input(|i| i.key_pressed(Key::Enter)))
                {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                let mut path = PathBuf::from(name.trim());
                if path.is_relative()
                    && let Some(folder) = &folder
                {
                    path = folder.join(path);
                }
                if path.extension().is_none_or(|e| e != "mg") {
                    path.as_mut_os_string().push(".mg");
                }
                self.save_as = None;
                if self.write(&path) {
                    self.proceed(ctx);
                }
            }
            Some(false) => {
                self.save_as = None;
                self.pending = None;
            }
            None => {}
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
                let actions = self.canvas.ui(ui, document, &mut selected);
                if selected != self.selected {
                    self.select(selected);
                }
                for action in actions {
                    match action {
                        Action::Open(node) => self.open_node(node, ui.ctx()),
                        Action::Change(change) => self.change(change),
                    }
                }
            }
            Tab::Node => {
                let document = self.document.as_ref().expect("a project");
                let response = self.inspector.ui(ui, document, self.selected);
                for (change, joins) in response.changes {
                    self.change_joined(change, joins);
                }
                if let Some(node) = response.follow {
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
        if std::mem::take(&mut self.panels.go_home) {
            // Upstream clears the project.
            self.panels.document = None;
            self.panels.history.clear();
            self.panels.message = None;
            self.home.reset();
            self.panels.recent.refresh();
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if self.panels.document.is_none() {
            if self.title != window_title(None, false) {
                self.title = window_title(None, false);
                ctx.send_viewport_cmd(ViewportCommand::Title(self.title.clone()));
            }
            if let Some(path) = dropped {
                self.open_from_home(home::Request::Open(path), &ctx);
            }
            if ctx.memory(|m| m.focused().is_none())
                && ctx.input_mut(|i| {
                    i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::P)
                })
            {
                theme::toggle(&ctx);
            }
            let request = self
                .home
                .ui(ui, &mut self.panels.recent, &self.panels.images);
            if let Some(request) = request {
                self.open_from_home(request, &ctx);
            }
            return;
        }
        if let Some(path) = dropped {
            self.panels.request_open(&path, &ctx);
        }
        // Upstream's title: the file, a star while it has unsaved changes.
        let title = window_title(
            self.panels.document.as_ref(),
            self.panels.history.modified(),
        );
        if self.title != title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        if ctx.input(|i| i.viewport().close_requested())
            && self.panels.history.modified()
            && self.panels.pending.is_none()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.panels.pending = Some(Pending::Close);
        }
        self.panels.dialogs(&ctx);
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
            let (undo, redo, save, save_as) = ctx.input_mut(|i| {
                let command = egui::Modifiers::COMMAND;
                let shifted = command | egui::Modifiers::SHIFT;
                (
                    i.consume_key(command, Key::Z),
                    i.consume_key(shifted, Key::Z) || i.consume_key(command, Key::Y),
                    i.consume_key(command, Key::S),
                    i.consume_key(shifted, Key::S),
                )
            });
            if undo {
                self.panels.undo();
            }
            if redo {
                self.panels.redo();
            }
            if save {
                self.panels.save();
            }
            if save_as && self.panels.document.is_some() {
                self.panels.save_as = Some(String::new());
            }
        }
        // A drag or an edit of a value is one change.
        if ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_released()) {
            self.panels.gesture = None;
        }
        if let Some(view3d) = &mut self.panels.view3d {
            view3d.pick(self.panels.picked);
        }

        egui::Panel::top("toolbar")
            .frame(bar_frame())
            .show(ui, |ui| {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    theme::flat(ui);
                    let home = egui::Button::new(RichText::new(icons::HOME).size(18.0));
                    if ui.add(home).tip("Home").clicked() {
                        self.panels.request_home();
                    }
                    ui.heading("Meshroom");
                    ui.separator();
                    if let Some(document) = &self.panels.document {
                        let modified = self.panels.history.modified();
                        ui.label(document.title() + if modified { "*" } else { "" });
                        ui.separator();
                        self.panels.edit_buttons(ui);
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

impl App {
    /// Opens what the home page asks for; it says why if that fails.
    fn open_from_home(&mut self, request: home::Request, ctx: &egui::Context) {
        let opened = match &request {
            home::Request::New(Some(path)) => Document::from_pipeline(path),
            home::Request::New(None) => Ok(Document::empty()),
            home::Request::Open(path) => Document::open(path),
        };
        match opened {
            Ok(document) => {
                self.home.message = None;
                self.panels.start(document, ctx);
            }
            Err(error) => {
                let path = match &request {
                    home::Request::New(path) => path.clone().unwrap_or_default(),
                    home::Request::Open(path) => path.clone(),
                };
                self.home.message = Some(format!("{}: {error}", path.display()));
            }
        }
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

pub fn window_title(document: Option<&Document>, modified: bool) -> String {
    let star = if modified { "*" } else { "" };
    match document {
        Some(document) => format!("{}{star} — Meshroom", document.title()),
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
