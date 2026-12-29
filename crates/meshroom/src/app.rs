//! The window: a toolbar, the docked panels and a line at the bottom.

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

use av_telemetry::Interval;
use eframe::egui::{self, Id, Key, Rect, RichText, ViewportCommand, vec2};
use eframe::egui_wgpu::RenderState;
use egui_dock::tab_viewer::OnCloseResponse;
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use meshroom_core::{
    Status,
    compute::{self, Computation, Event, Outcome, Telemetry},
    registry,
};

use serde_json::Value;

use crate::{
    chunks,
    command::CommandLine,
    dialogs::{self, Dialog},
    docs::Docs,
    downloading::{self, Downloads},
    features,
    gallery::{self, Gallery},
    graph::{self, Action, Canvas},
    history::{Change, History},
    home::{self, Home},
    icons,
    images::Images,
    importing::Importer,
    inspector::Inspector,
    log::Log,
    model::{self, Document, Viewpoint},
    recent::Recent,
    shapes,
    statistics::Statistics,
    tasks,
    theme::{self, Tip},
    titlebar::Titlebar,
    view3d::View3d,
    viewer2d::{self, Viewer2d},
};

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub enum Tab {
    Gallery,
    Image,
    Viewer3d,
    Graph,
    Node,
    Log,
    Statistics,
    Command,
    Docs,
    Tasks,
}

/// What the tabs show.
struct Panels {
    document: Option<Document>,
    selected: Option<usize>,
    canvas: Canvas,
    inspector: Inspector,
    log: Log,
    statistics: Statistics,
    command_line: CommandLine,
    docs: Docs,
    /// The chunk picked in the Task Manager, of the selected node.
    chunk: Option<usize>,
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
    /// The file to save to, asked for.
    save_as: Option<SaveAs>,
    /// The project to open, being chosen.
    opening: Option<Dialog<PathBuf>>,
    /// What waits for an answer about unsaved changes.
    pending: Option<Pending>,
    /// What changes made with the current gesture, such as a drag, share.
    gesture: Option<u64>,
    gestures: u64,
    /// The projects opened and saved last.
    recent: Recent,
    /// The project is let go: back to the home page.
    go_home: bool,
    /// The computation running.
    computing: Option<Computing>,
    /// The nodes of the last computation, for the task manager.
    tasks: Vec<String>,
    /// Quitting waits for an answer about the computation running.
    quit_computing: bool,
    /// The nodes whose data waits to be deleted, once confirmed.
    delete: Option<Vec<String>>,
    /// Images being chosen or imported.
    importer: Importer,
    /// What is too large to ship, downloaded when wanted.
    downloads: Downloads,
    /// Where the graph editor was drawn last, which files dropped on it go to.
    graph_rect: Option<egui::Rect>,
    /// What the last action did, shown as long as nothing else is.
    notice: Option<String>,
    /// How often the programs sample their resource use.
    sampling: Interval,
}

/// A computation, what it tells, and when the status shown was last read.
struct Computing {
    computation: Computation,
    events: mpsc::Receiver<Event>,
    changed: bool,
    refreshed: Instant,
}

/// Save As, from being asked for to the file chosen.
enum SaveAs {
    Wanted,
    Choosing(Dialog<PathBuf>),
}

/// What discards the changes made, once they are saved or let go.
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    Close,
    Open(PathBuf),
    Home,
    /// A new project must be saved before it is computed: it has no cache.
    Compute(Vec<String>),
}

pub struct App {
    dock: DockState<Tab>,
    panels: Panels,
    /// When the last frame started, to space frames out.
    frame_started: Option<Instant>,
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
        // Upstream's arrangement (`ui/dockLayout.py`): images above; below, the graph
        // editor with the task manager next to it, and the node's tabs.
        let mut dock = DockState::new(vec![Tab::Gallery]);
        let surface = dock.main_surface_mut();
        let [top, bottom] =
            surface.split_below(NodeIndex::root(), 0.55, vec![Tab::Graph, Tab::Tasks]);
        let [_, image] = surface.split_right(top, 0.27, vec![Tab::Image]);
        surface.split_right(image, 0.42, vec![Tab::Viewer3d]);
        surface.split_right(
            bottom,
            0.6,
            vec![
                Tab::Node,
                Tab::Log,
                Tab::Statistics,
                Tab::Command,
                Tab::Docs,
            ],
        );
        let mut panels = Panels {
            document: None,
            selected: None,
            canvas: Canvas::default(),
            inspector: Inspector::default(),
            log: Log::default(),
            statistics: Statistics::default(),
            command_line: CommandLine::default(),
            docs: Docs::default(),
            chunk: None,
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
            opening: None,
            pending: None,
            gesture: None,
            gestures: 0,
            recent: Recent::load(ctx),
            go_home: false,
            computing: None,
            tasks: Vec::new(),
            quit_computing: false,
            delete: None,
            importer: Importer::default(),
            downloads: Downloads::default(),
            graph_rect: None,
            notice: None,
            sampling: Interval::Auto,
        };
        if let Some(document) = document {
            panels.start(document, ctx);
        }
        Self {
            dock,
            home: Home::new(),
            title: window_title(panels.document.as_ref(), false),
            panels,
            frame_started: None,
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
    pub fn arrange(&mut self) {
        let document = self.panels.document.as_ref();
        if let Some(Action::Change(change)) =
            document.and_then(|d| self.panels.canvas.show_arranged(d))
        {
            self.panels.change(change);
        }
    }

    #[cfg(feature = "screenshot")]
    pub fn show_metadata(&mut self) {
        self.panels.viewer2d.show_metadata();
    }

    #[cfg(feature = "screenshot")]
    pub fn show_sfm_stats(&mut self, panel: crate::sfm_stats::Panel) {
        self.panels.viewer2d.stats.shown = Some(panel);
    }

    #[cfg(feature = "screenshot")]
    pub fn show_downloads(&mut self) {
        self.panels.downloads.open = true;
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

    /// Shows files in the 3D viewer, as opening a node does.
    #[cfg(feature = "screenshot")]
    pub fn show_scene(&mut self, files: &[PathBuf], ctx: &egui::Context) {
        if let Some(view3d) = &mut self.panels.view3d {
            view3d.clear(None);
            for file in files {
                let label = file.file_name().unwrap_or_default().to_string_lossy();
                view3d.add(file, &label, ctx);
            }
        }
    }

    /// Draws the meshes of the 3D viewer so.
    #[cfg(feature = "screenshot")]
    pub fn set_mesh_drawing(&mut self, drawing: &str) {
        use crate::view3d::{Shading, WireframeMode as Wireframe};
        let mut parts = drawing.split(',');
        let shading = match parts.next() {
            Some("normal") => Shading::Normal,
            Some("shaded") => Shading::Shaded,
            _ => Shading::Textured,
        };
        let wireframe = match parts.next() {
            Some("both") => Wireframe::SolidAndWireframe,
            Some("wire") => Wireframe::Wireframe,
            _ => Wireframe::Solid,
        };
        let opacity = parts.next().and_then(|o| o.parse().ok()).unwrap_or(1.0);
        if let Some(view3d) = &mut self.panels.view3d {
            view3d.set_mesh_drawing(shading, wireframe, opacity);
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
    pub fn show_tasks(&mut self) {
        // With nothing computed yet, every node, to see the table filled.
        if self.panels.tasks.is_empty()
            && let Some(document) = &self.panels.document
        {
            self.panels.tasks = document.nodes.iter().map(|n| n.name.clone()).collect();
        }
        if let Some(path) = self.dock.find_tab(&Tab::Tasks) {
            let _ = self.dock.set_active_tab(path);
        }
    }

    /// Computes a node, as its menu's Compute does.
    #[cfg(feature = "screenshot")]
    pub fn compute(&mut self, name: &str) {
        self.panels.request_compute(vec![name.into()]);
    }

    #[cfg(feature = "screenshot")]
    pub fn show_log(&mut self) {
        if let Some(path) = self.dock.find_tab(&Tab::Log) {
            let _ = self.dock.set_active_tab(path);
        }
    }

    /// Imports files as dropped: on the graph editor with `on_graph`.
    #[cfg(feature = "screenshot")]
    pub fn import(&mut self, paths: &[PathBuf], on_graph: bool, ctx: &egui::Context) {
        self.panels.import(paths, on_graph, ctx);
    }

    #[cfg(feature = "screenshot")]
    pub fn show_statistics(&mut self) {
        if let Some(path) = self.dock.find_tab(&Tab::Statistics) {
            let _ = self.dock.set_active_tab(path);
        }
    }

    #[cfg(feature = "screenshot")]
    pub fn show_tab(&mut self, tab: Tab) {
        if let Some(path) = self.dock.find_tab(&tab) {
            let _ = self.dock.set_active_tab(path);
        }
    }
}

impl Panels {
    /// Opens a project, once the changes to this one are saved or let go.
    fn request_open(&mut self, path: &Path, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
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
        self.tasks.clear();
        self.canvas = Canvas::default();
        self.inspector = Inspector::default();
        self.log = Log::default();
        self.statistics = Statistics::default();
        self.importer.cancel();
        self.notice = None;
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
        if self.busy() {
            return;
        }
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
            .map(|n| document.scene_files(n))
            .unwrap_or_default();
        self.document = Some(document);
        self.message = None;
        self.camera_init = None;
        self.views_changed();
        if let Some(view3d) = &mut self.view3d {
            // As upstream: a project newly read shows its reconstruction only.
            view3d.clear(None);
            for (label, file) in scene {
                view3d.add(&file, &label, ctx);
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
                self.viewer2d.stats.forget();
                self.shapes = None;
                self.message = None;
                self.views_changed();
                // Nodes computed since may now provide the overlays.
                if let Some(document) = &self.document {
                    let init = self.camera_init.as_ref().and_then(|n| document.find(n));
                    self.active.reset(document, init);
                }
                if let Some(view3d) = &mut self.view3d {
                    view3d.reload(ctx);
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
        if self.busy() {
            return;
        }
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

    /// Puts nodes on the clipboard, as upstream's text.
    fn copy_nodes(&self, names: &[String], ctx: &egui::Context) {
        if let Some(document) = &self.document {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let text = (document.project).copy_text(registry(), &document.context(), &names);
            ctx.copy_text(text);
        }
    }

    fn undo(&mut self) {
        if self.busy() {
            return;
        }
        let Some(document) = &self.document else {
            return;
        };
        if let Some(project) = self.history.undo(document.project.clone()) {
            self.replace(project);
        }
    }

    fn redo(&mut self) {
        if self.busy() {
            return;
        }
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
                self.save_as = Some(SaveAs::Wanted);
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
            Some(Pending::Compute(targets)) => self.compute(targets),
            None => {}
        }
    }

    /// Upstream's Undo, Redo, Open, Save and Save As, as buttons.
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
        if ui
            .button(icons::FOLDER_OPEN)
            .tip("Open... (Ctrl+O)")
            .clicked()
        {
            self.ask_open(ui.ctx());
        }
        let response = ui
            .add_enabled(
                self.importer.running().is_none(),
                egui::Button::new(icons::ADD_PHOTO_ALTERNATE),
            )
            .tip("Import Images... (Ctrl+I)");
        if response.clicked() {
            self.ask_import(ui.ctx());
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
            .tip("Save (Ctrl+S); Save New Version: Ctrl+Alt+S");
        if response.clicked() {
            self.save();
        }
        if ui
            .button(icons::SAVE_AS)
            .tip("Save As... (Ctrl+Shift+S)")
            .clicked()
        {
            self.save_as = Some(SaveAs::Wanted);
        }
    }

    /// Upstream's question about unsaved changes, and the file to save to.
    fn dialogs(&mut self, ctx: &egui::Context) {
        if self
            .pending
            .as_ref()
            .is_some_and(|p| !matches!(p, Pending::Compute(_)))
            && self.save_as.is_none()
        {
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
        match &self.save_as {
            None => {}
            Some(SaveAs::Wanted) => {
                let dialog = dialogs::save_project(ctx, self.dialog_folder());
                self.save_as = Some(SaveAs::Choosing(dialog));
            }
            Some(SaveAs::Choosing(dialog)) => match dialog.poll() {
                None => {}
                Some(Some(path)) => {
                    self.save_as = None;
                    if self.write(&path) {
                        self.proceed(ctx);
                    }
                }
                Some(None) => {
                    self.save_as = None;
                    self.pending = None;
                }
            },
        }
        if let Some(chosen) = self.opening.as_ref().and_then(Dialog::poll) {
            self.opening = None;
            if let Some(path) = chosen {
                self.request_open(&path, ctx);
            }
        }
        if let Some(files) = self.importer.chosen() {
            self.import(&files, false, ctx);
        }
        self.imported();
    }

    /// Upstream's Import Images: the dialog starts where images were imported
    /// from last, else in the folder of the gallery's first image, else as the
    /// others.
    fn ask_import(&mut self, ctx: &egui::Context) {
        if self.document.is_none() || self.busy() {
            return;
        }
        let folder = self
            .importer
            .folder
            .clone()
            .filter(|f| f.is_dir())
            .or_else(|| {
                self.views
                    .first()
                    .and_then(|v| v.path.parent().map(Path::to_owned))
            })
            .or_else(|| self.dialog_folder());
        self.importer.ask(ctx, folder);
    }

    /// Files dropped or chosen, as upstream's `handleFilesUrl`: a project is
    /// opened; images go to the gallery's `CameraInit`, or to a new one when
    /// `new_node` or there is none; videos to a new `KeyframeSelection`; a
    /// panorama description to the `PanoramaInit` nodes.
    fn import(&mut self, paths: &[PathBuf], new_node: bool, ctx: &egui::Context) {
        let files = meshroom_core::import::FilesByType::of(paths, false);
        if let [project] = &files.projects[..] {
            self.request_open(project, ctx);
            return;
        }
        if let [template] = &files.templates[..] {
            self.request_open(template, ctx);
            return;
        }
        if self.document.is_none() {
            return;
        }
        if files.images.is_empty() && files.videos.is_empty() && files.panorama_info.is_empty() {
            self.message = Some("Nothing to import: no images, videos or panorama files".into());
            return;
        }
        if self.busy() {
            return;
        }
        let document = self.document.as_ref().expect("a project");
        let below = below_graph(&document.project);
        if !files.images.is_empty() {
            if let Some(images) = self.importer.running() {
                self.message = Some(format!("{images} images are being imported: wait for them"));
            } else {
                let node = self.camera_init.clone().filter(|_| !new_node);
                let (project, context) = (document.project.clone(), document.context());
                self.importer
                    .start(ctx, project, context, node, below, files.images.clone());
            }
        }
        if !files.videos.is_empty() {
            let videos: Vec<Value> = files
                .videos
                .iter()
                .map(|v| dialogs::value_of(v).into())
                .collect();
            let many = videos.len() > 1;
            self.change(Change::AddWith {
                node_type: "KeyframeSelection".into(),
                position: below,
                // Without images, which is the default, it only takes images. Those in EXR
                // tell the camera and the lens.
                values: vec![
                    ("inputPaths".into(), Value::Array(videos)),
                    ("outputExtension".into(), "exr".into()),
                ],
                label: "Add Node KeyframeSelection".into(),
            });
            if let Some(node) = self
                .selected
                .and_then(|i| self.document.as_ref()?.nodes.get(i))
            {
                let what = if many {
                    format!("a rig of {} synchronized cameras", files.videos.len())
                } else {
                    "the input video".into()
                };
                self.notice = Some(format!(
                    "New node '{}' added for {what}: compute it, then import the images it makes",
                    node.label
                ));
            }
        }
        match &files.panorama_info[..] {
            [] => {}
            [file] => {
                let Some(document) = &self.document else {
                    return;
                };
                let nodes: Vec<&model::GraphNode> = document
                    .nodes
                    .iter()
                    .filter(|n| n.node_type == "PanoramaInit")
                    .collect();
                if nodes.is_empty() {
                    self.message = Some(format!(
                        "No PanoramaInit node to set the panorama file {} on",
                        file.display()
                    ));
                    return;
                }
                let labels: Vec<String> = nodes.iter().map(|n| n.label.clone()).collect();
                let file = Value::from(dialogs::value_of(file));
                let values = nodes
                    .iter()
                    .flat_map(|n| {
                        [
                            (n.name.clone(), "initializeCameras".into(), "File".into()),
                            (n.name.clone(), "config".into(), file.clone()),
                        ]
                    })
                    .collect();
                self.change(Change::SetAll {
                    values,
                    label: "Set Panorama File".into(),
                });
                self.notice = Some(format!("Panorama file set on {}", labels.join(", ")));
            }
            many => {
                let names: Vec<String> = many.iter().map(|f| f.display().to_string()).collect();
                self.message = Some(format!(
                    "Several panorama files: none is used ({})",
                    names.join(", ")
                ));
            }
        }
    }

    /// The views and intrinsics of an import that ended, set as one change.
    fn imported(&mut self) {
        let Some((job, result)) = self.importer.finished() else {
            return;
        };
        let built = match result {
            Ok(built) => built,
            Err(error) => {
                self.message = Some(format!("Failed to Import Images: {error}"));
                return;
            }
        };
        let label = format!("Add {} Images", job.images);
        let node = job
            .node
            .filter(|n| self.document.as_ref().is_some_and(|d| d.find(n).is_some()));
        let change = match &node {
            Some(node) => Change::SetAll {
                values: vec![
                    (node.clone(), "viewpoints".into(), built.views),
                    (node.clone(), "intrinsics".into(), built.intrinsics),
                ],
                label,
            },
            None => Change::AddWith {
                node_type: "CameraInit".into(),
                position: job.position,
                values: vec![
                    ("viewpoints".into(), built.views),
                    ("intrinsics".into(), built.intrinsics),
                ],
                label,
            },
        };
        let before = self.history.undo_label().map(str::to_owned);
        self.change(change);
        if self.history.undo_label().map(str::to_owned) == before {
            return; // Not made.
        }
        // The gallery shows the images imported.
        let made = node.or_else(|| {
            let document = self.document.as_ref()?;
            Some(document.nodes.get(self.selected?)?.name.clone())
        });
        if made.is_some() {
            self.camera_init = made;
            self.views_changed();
        }
    }

    /// Where upstream's dialogs start: in the project's folder, else in the
    /// most recent project's.
    fn dialog_folder(&self) -> Option<PathBuf> {
        match self.document.as_ref().map(|d| &d.source) {
            Some(model::Source::File(path)) => path.parent().map(Path::to_owned),
            _ => self.recent.folder(),
        }
    }

    /// Upstream's Open: a project chosen in a dialog. Unlike upstream, the
    /// question about unsaved changes comes after, and not if none is chosen.
    fn ask_open(&mut self, ctx: &egui::Context) {
        if self.opening.is_none() && !self.busy() {
            self.opening = Some(dialogs::open_project(ctx, self.dialog_folder()));
        }
    }

    /// Upstream's Save New Version: the next free name with a number at its
    /// end, which the project is then the project of.
    fn save_new_version(&mut self) {
        if let Some(model::Source::File(path)) = self.document.as_ref().map(|d| &d.source) {
            let path = next_version(path);
            self.write(&path);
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
        if node != self.selected {
            self.chunk = None;
        }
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
        // Added to what the 3D viewer shows; with Ctrl (Cmd on macOS), shown alone.
        if let Some(view3d) = &mut self.view3d {
            let files = document.scene_files(node);
            for (label, file) in &files {
                view3d.add(file, label, ctx);
            }
            if !files.is_empty() && ctx.input(|i| i.modifiers.command) {
                let files: Vec<PathBuf> = files.into_iter().map(|(_, f)| f).collect();
                view3d.show_only(&files);
            }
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

/// Computing, as upstream's task manager does on this machine.
impl Panels {
    /// Whether a computation runs, which nothing may change the project
    /// under; says so when it does.
    fn busy(&mut self) -> bool {
        if self.computing.is_some() {
            self.message = Some("A computation is running: stop it first".into());
        }
        self.computing.is_some()
    }

    /// Computes the nodes, or the whole graph when none are given. A new
    /// project is saved first, which gives it its cache; changes are saved.
    fn request_compute(&mut self, targets: Vec<String>) {
        if self.busy() {
            return;
        }
        let Some(document) = &self.document else {
            return;
        };
        match document.source {
            model::Source::File(_) => {
                if !self.history.modified() || self.save() {
                    self.compute(targets);
                }
            }
            model::Source::Pipeline { .. } | model::Source::Empty => {
                self.pending = Some(Pending::Compute(targets));
                self.save_as = Some(SaveAs::Wanted);
            }
        }
    }

    fn compute(&mut self, targets: Vec<String>) {
        let Some(document) = &self.document else {
            return;
        };
        let context = document.context();
        match compute::plan(
            &document.project,
            registry(),
            &context,
            &targets,
            compute::Options::default(),
        ) {
            Err(error) => self.message = Some(error),
            Ok(nodes) if nodes.is_empty() => {
                self.message = Some("Nothing to compute: it is computed already".into());
            }
            Ok(nodes) => {
                // What the commands lack is downloaded first, if wanted.
                let commands: Vec<(String, String)> =
                    meshroom_core::evaluate::evaluate(&document.project, registry(), &context)
                        .into_iter()
                        .filter(|(name, _)| nodes.contains(name))
                        .filter_map(|(name, node)| Some((name, node.ok()?.command.ok()?)))
                        .collect();
                let needed = meshroom_core::plugins::needed_downloads(&commands);
                if !needed.is_empty() {
                    self.downloads.ask(targets, needed);
                    return;
                }
                let (sender, events) = mpsc::channel();
                self.tasks = nodes.clone();
                let computation = Computation::start(
                    document.project.clone(),
                    registry(),
                    context,
                    nodes,
                    compute::Options::default(),
                    self.sampling,
                    sender,
                );
                self.computing = Some(Computing {
                    computation,
                    events,
                    changed: true,
                    refreshed: Instant::now(),
                });
                self.message = None;
            }
        }
    }

    /// Shows the downloads, and takes what they changed: the values that
    /// use their variables are worked out again.
    fn downloads(&mut self, ctx: &egui::Context) {
        let outcome = self.downloads.ui(ctx);
        if matches!(
            outcome,
            Some(downloading::Outcome::Changed | downloading::Outcome::Compute(_))
        ) && let Some(document) = &self.document
        {
            self.document = Some(document.with(document.project.clone()));
        }
        match outcome {
            Some(downloading::Outcome::Compute(targets)) => self.request_compute(targets),
            Some(downloading::Outcome::Failed(error)) => self.message = Some(error),
            _ => {}
        }
    }

    fn stop(&mut self) {
        if let Some(computing) = &self.computing {
            computing.computation.stop();
        }
    }

    /// Takes what the computation tells: the statuses are read again a few
    /// times a second while it runs, and the project once it ends.
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(computing) = &mut self.computing else {
            return;
        };
        let mut outcome = None;
        for event in computing.events.try_iter() {
            match event {
                Event::Changed => computing.changed = true,
                // Read from the computation when drawn.
                Event::Started(_) | Event::Reported => {}
                Event::Done(done) => outcome = Some(done),
            }
        }
        if let Some(outcome) = outcome {
            self.computing = None;
            self.reload(ctx);
            self.message = match outcome {
                Outcome::Finished => None,
                Outcome::Stopped => Some("Computation stopped".into()),
                Outcome::Failed { node, message } => Some(format!("{node} failed: {message}")),
            };
            return;
        }
        if computing.changed && computing.refreshed.elapsed() > Duration::from_millis(300) {
            computing.changed = false;
            computing.refreshed = Instant::now();
            if let Some(document) = &self.document {
                // The same project: the nodes keep their places.
                self.document = Some(document.with(document.project.clone()));
                self.log.forget();
            }
        }
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    fn clear_pending(&mut self, names: &[String]) {
        let Some(document) = &self.document else {
            return;
        };
        for name in names {
            if let Some(Ok(node)) = document.find(name).map(|i| &document.nodes[i].result) {
                compute::clear_submitted(name, node);
            }
        }
        self.refresh();
    }

    fn delete_data(&mut self, names: &[String]) {
        let Some(document) = &self.document else {
            return;
        };
        let mut failed = Vec::new();
        for name in names {
            if let Some(Ok(node)) = document.find(name).map(|i| &document.nodes[i].result)
                && let Err(error) = compute::delete_data(node)
            {
                failed.push(format!("{}: {error}", node.internal_folder));
            }
        }
        self.refresh();
        if !failed.is_empty() {
            self.message = Some(failed.join("; "));
        }
    }

    /// The statuses read again; the project as it is.
    fn refresh(&mut self) {
        if let Some(document) = &self.document {
            self.document = Some(document.with(document.project.clone()));
            self.log.forget();
        }
    }

    /// Asks before quitting while computing, and before deleting data.
    fn computing_dialogs(&mut self, ctx: &egui::Context) {
        if self.quit_computing {
            let mut answer = None;
            egui::Modal::new(Id::unique("quit computing")).show(ctx, |ui| {
                ui.set_width(340.0);
                ui.heading("Computation in Progress");
                ui.add_space(4.0);
                ui.label("Nodes are being computed.");
                ui.label(RichText::new("Stop the computation and quit?").color(theme::weak()));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Stop and Quit").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        answer = Some(false);
                    }
                });
            });
            match answer {
                Some(true) => {
                    self.quit_computing = false;
                    // Dropped, it stops and waits for the program it runs.
                    self.computing = None;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                Some(false) => self.quit_computing = false,
                None => {}
            }
        }
        if let Some(names) = &self.delete {
            let mut answer = None;
            egui::Modal::new(Id::unique("delete data")).show(ctx, |ui| {
                ui.set_width(340.0);
                ui.heading("Delete Data");
                ui.add_space(4.0);
                let what = match names.as_slice() {
                    [one] => format!("Delete what {one} computed?"),
                    many => format!("Delete what these {} nodes computed?", many.len()),
                };
                ui.label(what);
                ui.label(
                    RichText::new("Their folders in the cache are removed.").color(theme::weak()),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Delete").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        answer = Some(false);
                    }
                });
            });
            if let Some(answer) = answer {
                let names = self.delete.take().unwrap_or_default();
                if answer {
                    self.delete_data(&names);
                }
            }
        }
    }

    /// Upstream's Compute and Stop, with how far the computation is.
    fn compute_buttons(&mut self, ui: &mut egui::Ui) {
        if self.computing.is_some() {
            let stop = egui::Button::new(icons::with(icons::STOP, "Stop"));
            if ui.add(stop).tip("Stop the computation").clicked() {
                self.stop();
            }
            if let Some(document) = &self.document {
                let done = (self.tasks.iter())
                    .filter_map(|n| document.find(n))
                    .filter(|&i| document.nodes[i].status.status == Status::Success)
                    .count();
                let running = (self.tasks.iter())
                    .filter_map(|n| Some((n, document.find(n)?)))
                    .find(|&(_, i)| document.nodes[i].status.status == Status::Running);
                ui.spinner();
                let text = format!("{done}/{}", self.tasks.len());
                let text = match running {
                    Some((name, i)) => {
                        let node = &document.nodes[i];
                        let reported = telemetry(&self.computing)
                            .and_then(|telemetry| reported(telemetry, name, &node.status.chunks));
                        format!("{text} {}{}", node.label, reported.unwrap_or_default())
                    }
                    None => text,
                };
                ui.label(RichText::new(text).color(theme::weak()));
            }
        } else {
            let ready = self.document.as_ref().is_some_and(|d| !d.nodes.is_empty());
            let compute = egui::Button::new(icons::with(icons::PLAY_ARROW, "Compute"));
            if ui
                .add_enabled(ready, compute)
                .tip("Compute the whole graph")
                .clicked()
            {
                self.request_compute(Vec::new());
            }
        }
    }
}

/// What the programs of the computation going on report.
fn telemetry(computing: &Option<Computing>) -> Option<&Telemetry> {
    computing.as_ref()?.computation.telemetry.as_deref()
}

/// How far the running chunk of a node is, as its program reported: ` 42 % Extract
/// features`. Programs that do not report, or report no steps yet, say nothing.
fn reported(telemetry: &Telemetry, node: &str, chunks: &[Status]) -> Option<String> {
    let chunk = chunks
        .iter()
        .position(|s| *s == Status::Running)
        .unwrap_or(0);
    telemetry.with(node, chunk, |live| {
        let progress = live.progress.as_ref().filter(|p| !p.steps.is_empty())?;
        let step = progress.running().last().map(|t| t.name.clone());
        let percent = (progress.fraction * 100.0).floor();
        Some(match step {
            Some(step) => format!(" {percent} % {step}"),
            None => format!(" {percent} %"),
        })
    })?
}

impl Panels {
    /// Shows a chunk of the selected node in the tabs that show one.
    fn select_chunk(&mut self, chunk: usize) {
        self.chunk = Some(chunk);
        self.log.select_chunk(chunk);
        self.statistics.select_chunk(chunk);
        self.command_line.select_chunk(chunk);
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
            Tab::Statistics => (icons::ASSESSMENT, "Statistics"),
            Tab::Command => (icons::CODE, "Command Line"),
            Tab::Docs => (icons::DESCRIPTION, "Documentation"),
            Tab::Tasks => (icons::LIST, "Task Manager"),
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
                let calibration = self.active.calibration(document).map(|(label, template)| {
                    let file = template
                        .zip(view)
                        .and_then(|(t, v)| model::image_file(&t, v));
                    (label, file)
                });
                let overlays = viewer2d::Overlays {
                    request,
                    providers,
                    shapes,
                    orientation,
                    view: self.picked.map(|v| v as u32),
                    calibration,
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
                self.graph_rect = Some(ui.max_rect());
                let document = self.document.as_ref().expect("a project");
                let mut selected = self.selected;
                self.canvas.computing = self.computing.is_some();
                let telemetry = telemetry(&self.computing);
                let actions = self.canvas.ui(ui, document, telemetry, &mut selected);
                if selected != self.selected {
                    self.select(selected);
                }
                for action in actions {
                    match action {
                        Action::Open(node) => self.open_node(node, ui.ctx()),
                        Action::Change(change) => self.change(change),
                        Action::Copy(names) => self.copy_nodes(&names, ui.ctx()),
                        Action::Cut(names) => {
                            self.copy_nodes(&names, ui.ctx());
                            self.change(Change::Cut(names));
                        }
                        Action::Compute(names) => self.request_compute(names),
                        Action::DeleteData(names) => self.delete = Some(names),
                        Action::ClearPending(names) => self.clear_pending(&names),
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
                let telemetry = telemetry(&self.computing);
                self.log.ui(ui, document, self.selected, telemetry);
            }
            Tab::Statistics => {
                let document = self.document.as_ref().expect("a project");
                if self
                    .statistics
                    .ui(ui, document, self.selected, &mut self.sampling)
                    && let Some(computing) = &self.computing
                {
                    computing.computation.set_interval(self.sampling);
                }
            }
            Tab::Command => {
                let document = self.document.as_ref().expect("a project");
                self.command_line.ui(ui, document, self.selected);
            }
            Tab::Docs => {
                let document = self.document.as_ref().expect("a project");
                self.docs.ui(ui, document, self.selected);
            }
            Tab::Tasks => {
                let document = self.document.as_ref().expect("a project");
                let table = tasks::Table {
                    document,
                    tasks: &self.tasks,
                    selected: self.selected,
                    chunk: self.chunk,
                    computing: self.computing.is_some(),
                    telemetry: telemetry(&self.computing),
                };
                match table.ui(ui) {
                    Some(tasks::Action::Select(node)) => self.select(Some(node)),
                    Some(tasks::Action::SelectChunk(node, chunk)) => {
                        self.select(Some(node));
                        self.select_chunk(chunk);
                    }
                    Some(tasks::Action::OpenFolder(node)) => {
                        let document = self.document.as_ref().expect("a project");
                        if let Some(folder) = &document.nodes[node].folder {
                            graph::reveal(folder);
                        }
                    }
                    Some(tasks::Action::Stop) => self.stop(),
                    None => {}
                }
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

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let titlebar = Titlebar::of(frame, &ctx);
        self.pace();
        dialogs::waiting(&ctx);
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
        let dropped = dropped.filter(|_| !dialogs::any_open());
        if std::mem::take(&mut self.home.downloads) {
            self.panels.downloads.open = true;
        }
        self.panels.downloads(&ctx);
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
                .ui(ui, titlebar, &mut self.panels.recent, &self.panels.images);
            if let Some(request) = request {
                self.open_from_home(request, &ctx);
            }
            return;
        }
        let dropped_all: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if dropped.is_some() && !dropped_all.is_empty() {
            // On the graph editor, images go to a new `CameraInit`.
            let at = ctx.input(|i| i.pointer.latest_pos());
            let on_graph = (self.panels.graph_rect)
                .zip(at)
                .is_some_and(|(rect, at)| rect.contains(at));
            self.panels.import(&dropped_all, on_graph, &ctx);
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
        // A screenshot closes the window without asking: dropped, the
        // computation stops and the changes are lost.
        #[cfg(feature = "screenshot")]
        let capturing = self.capture.is_some();
        #[cfg(not(feature = "screenshot"))]
        let capturing = false;
        if ctx.input(|i| i.viewport().close_requested())
            && self.panels.computing.is_some()
            && !capturing
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.panels.quit_computing = true;
        } else if ctx.input(|i| i.viewport().close_requested())
            && self.panels.history.modified()
            && self.panels.pending.is_none()
            && !capturing
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.panels.pending = Some(Pending::Close);
        }
        self.panels.poll(&ctx);
        self.panels.dialogs(&ctx);
        self.panels.computing_dialogs(&ctx);
        // Keys typed into a field, or while a file dialog is open, are not commands.
        if ctx.memory(|m| m.focused().is_none()) && !dialogs::any_open() {
            // Upstream's shortcut for its light and dark palettes.
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::P)
            }) {
                theme::toggle(&ctx);
            }
            if ctx.input(|i| i.key_pressed(Key::F5)) {
                self.panels.reload(&ctx);
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
                self.panels.canvas.search();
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
            // The most modifiers first: egui takes Ctrl+S for Ctrl+Shift+S too.
            let (redo, undo, save_as, new_version, save, open, import) = ctx.input_mut(|i| {
                let command = egui::Modifiers::COMMAND;
                let shifted = command | egui::Modifiers::SHIFT;
                let alt = command | egui::Modifiers::ALT;
                (
                    i.consume_key(shifted, Key::Z) || i.consume_key(command, Key::Y),
                    i.consume_key(command, Key::Z),
                    i.consume_key(shifted, Key::S),
                    i.consume_key(alt, Key::S),
                    i.consume_key(command, Key::S),
                    i.consume_key(command, Key::O),
                    i.consume_key(command, Key::I),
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
                self.panels.save_as = Some(SaveAs::Wanted);
            }
            if new_version {
                self.panels.save_new_version();
            }
            if open {
                self.panels.ask_open(&ctx);
            }
            if import {
                self.panels.ask_import(&ctx);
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
                toolbar(ui, titlebar, |ui| {
                    theme::flat(ui);
                    let home = egui::Button::new(RichText::new(icons::HOME).size(18.0));
                    if ui.add(home).tip("Home").clicked() {
                        self.panels.request_home();
                    }
                    ui.separator();
                    if let Some(document) = &self.panels.document {
                        let modified = self.panels.history.modified();
                        ui.label(document.title() + if modified { "*" } else { "" });
                        ui.separator();
                        self.panels.edit_buttons(ui);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let downloads =
                            egui::Button::new(RichText::new(icons::FILE_DOWNLOAD).size(16.0))
                                .selected(self.panels.downloads.open);
                        if ui.add(downloads).tip("Downloads").clicked() {
                            self.panels.downloads.open ^= true;
                        }
                        ui.separator();
                        let button = egui::Button::new(icons::with(icons::REFRESH, "Reload"));
                        let ready = self.panels.document.is_some();
                        if ui.add_enabled(ready, button).tip("F5").clicked() {
                            self.panels.reload(&ctx);
                        }
                        ui.separator();
                        self.panels.compute_buttons(ui);
                    });
                });
                if let Some(document) = &self.panels.document {
                    progress(ui, document, telemetry(&self.panels.computing));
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
                if let Some(status) = self.panels.downloads.status() {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(10.0));
                        ui.label(RichText::new(status).small());
                    });
                    return;
                }
                if let Some(images) = self.panels.importer.running() {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(10.0));
                        ui.label(RichText::new(format!("Importing {images} images…")).small());
                    });
                    return;
                }
                if let (None, Some(notice)) = (&self.panels.message, &self.panels.notice) {
                    ui.label(RichText::new(notice).small());
                    return;
                }
                let _ = match (&self.panels.message, cache) {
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
                };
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

/// The most frames a second: egui draws the whole window for each mouse move,
/// and the screen asks for up to 120. The GPU's load follows the rate, and
/// AliceVision's programs need the GPU, so fewer while computing.
const FRAMES_PER_SECOND: f64 = 60.0;
const FRAMES_PER_SECOND_COMPUTING: f64 = 30.0;

impl App {
    /// Waits for the time a frame has left, so that moving the pointer draws
    /// no more frames than the rate allows; what came meanwhile goes into the
    /// next frame.
    fn pace(&mut self) {
        let rate = if self.panels.computing.is_some() {
            FRAMES_PER_SECOND_COMPUTING
        } else {
            FRAMES_PER_SECOND
        };
        let frame = Duration::from_secs_f64(1.0 / rate);
        if let Some(started) = self.frame_started
            && let Some(left) = frame.checked_sub(started.elapsed())
        {
            std::thread::sleep(left);
        }
        self.frame_started = Some(Instant::now());
    }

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

/// The toolbar's row: in the title bar, beside the window's buttons, if that is
/// over the interface.
fn toolbar(ui: &mut egui::Ui, titlebar: Titlebar, contents: impl FnOnce(&mut egui::Ui)) {
    if titlebar.height == 0.0 {
        ui.add_space(2.0);
        ui.horizontal(contents);
        return;
    }
    // Without the frame's margin above.
    let mut bar = ui.max_rect();
    bar.min.y = 0.0;
    bar.set_height(titlebar.height);
    titlebar.handle(ui, bar.expand2(vec2(8.0, 0.0)), "toolbar handle");
    // Not as high as the bar, which separators would fill.
    let mut row = bar.shrink2(vec2(0.0, (bar.height() - 28.0).max(0.0) / 2.0));
    row.min.x = titlebar.buttons;
    let row = egui::UiBuilder::new()
        .max_rect(row)
        .layout(egui::Layout::left_to_right(egui::Align::Center));
    ui.scope_builder(row, contents);
    ui.advance_cursor_after_rect(bar);
}

/// Upstream's name for a new version of a project: the number at the end of
/// its name plus one, as wide as it was, or 1; the next free one.
fn next_version(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    // Python's `^(.+?)(\d+)$`: the digits at the end, but not the first character.
    let digits = stem.chars().rev().take_while(char::is_ascii_digit).count();
    let digits = digits.min(stem.chars().count().saturating_sub(1));
    let (base, mut version, width) = if digits > 0 {
        let split = stem.len() - digits;
        let number = &stem[split..];
        // Too many digits for a number: Python has no limit, so count on.
        let version = number.parse::<u128>().unwrap_or(u128::MAX - 1) + 1;
        (&stem[..split], version, digits)
    } else {
        (&stem[..], 1, 1)
    };
    loop {
        let candidate = path.with_file_name(format!("{base}{version:0width$}{extension}"));
        if !candidate.exists() {
            return candidate;
        }
        version += 1;
    }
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
        Some(document) => format!("{}{star} - {}", document.title(), crate::NAME),
        None => crate::NAME.into(),
    }
}

/// Upstream's line under the toolbar: a part for each node, in its status colour. That of a
/// running node is filled as far as it is.
fn progress(ui: &mut egui::Ui, document: &Document, telemetry: Option<&Telemetry>) {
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
        let done = chunks::node_fraction(telemetry, node);
        chunks::fill(ui.painter(), part, 0.0, color, done);
    }
}

/// Where upstream puts a node that has no place: below the others, at the
/// left of them.
fn below_graph(project: &meshroom_core::Project) -> [i64; 2] {
    let positions: Vec<[i64; 2]> = project
        .nodes()
        .keys()
        .map(|n| project.position(n))
        .collect();
    let left = positions.iter().map(|p| p[0]).min().unwrap_or(0);
    // Upstream's height of a node.
    let bottom = positions.iter().map(|p| p[1] + 120).max().unwrap_or(0);
    [left, bottom]
}

#[cfg(test)]
mod tests {
    #[test]
    fn new_nodes_go_below_the_others() {
        let project = meshroom_core::Project::parse(
            r#"{"graph": {"A": {"position": [40, 0]}, "B": {"position": [200, 300]}}}"#,
        )
        .unwrap();
        assert_eq!(super::below_graph(&project), [40, 420]);
        let empty = meshroom_core::Project::parse(r#"{"graph": {}}"#).unwrap();
        assert_eq!(super::below_graph(&empty), [0, 0]);
    }

    use super::*;

    #[test]
    fn new_versions_are_named_as_upstream() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/versions");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let next = |name: &str| {
            next_version(&dir.join(name))
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(next("scene.mg"), "scene1.mg");
        assert_eq!(next("scene1.mg"), "scene2.mg");
        assert_eq!(next("scene_001.mg"), "scene_002.mg");
        assert_eq!(next("scene_099.mg"), "scene_100.mg");
        assert_eq!(next("v9.mg"), "v10.mg");
        // The first character is never the number.
        assert_eq!(next("7.mg"), "71.mg");
        assert_eq!(next("123.mg"), "124.mg");
        std::fs::write(dir.join("scene2.mg"), "").unwrap();
        std::fs::write(dir.join("scene3.mg"), "").unwrap();
        assert_eq!(next("scene1.mg"), "scene4.mg");
    }
}
