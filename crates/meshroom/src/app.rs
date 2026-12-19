//! The window: a toolbar, the docked panels and a line at the bottom.

use std::path::Path;

use eframe::egui::{self, Color32, Id, Key, Rect, RichText, ViewportCommand, vec2};
use egui_dock::tab_viewer::OnCloseResponse;
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};

use crate::{graph::Canvas, inspector::Inspector, log::Log, model::Document, theme};

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
enum Tab {
    Graph,
    Node,
    Log,
}

/// What the tabs show.
#[derive(Default)]
struct Panels {
    document: Option<Document>,
    selected: Option<usize>,
    canvas: Canvas,
    inspector: Inspector,
    log: Log,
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
    pub fn new(document: Option<Document>) -> Self {
        let mut dock = DockState::new(vec![Tab::Graph]);
        dock.main_surface_mut()
            .split_right(NodeIndex::root(), 0.68, vec![Tab::Node, Tab::Log]);
        let panels = Panels {
            document,
            ..Panels::default()
        };
        Self {
            dock,
            panels,
            #[cfg(feature = "screenshot")]
            capture: None,
        }
    }

    #[cfg(feature = "screenshot")]
    pub fn select(&mut self, name: &str) {
        self.panels.selected = self.panels.document.as_ref().and_then(|d| d.find(name));
    }

    #[cfg(feature = "screenshot")]
    pub fn show_log(&mut self) {
        if let Some(path) = self.dock.find_tab(&Tab::Log) {
            let _ = self.dock.set_active_tab(path);
        }
    }
}

impl Panels {
    fn open(&mut self, path: &Path) {
        match Document::open(path) {
            Ok(document) => {
                *self = Panels {
                    document: Some(document),
                    ..Panels::default()
                };
            }
            Err(error) => self.message = Some(format!("{}: {error}", path.display())),
        }
    }

    /// Reads the project and its cache again, keeping the view.
    fn reload(&mut self) {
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
                self.message = None;
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }
}

impl TabViewer for Panels {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> Id {
        Id::unique(*tab)
    }

    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        match tab {
            Tab::Graph => "Graph Editor",
            Tab::Node => "Node Editor",
            Tab::Log => "Log",
        }
        .into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        let Some(document) = &self.document else {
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
        };
        match tab {
            Tab::Graph => self.canvas.ui(ui, document, &mut self.selected),
            Tab::Node => {
                if let Some(node) = self.inspector.ui(ui, document, self.selected) {
                    self.selected = Some(node);
                }
            }
            Tab::Log => self.log.ui(ui, document, self.selected),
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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(feature = "screenshot")]
        if let Some(capture) = &mut self.capture {
            capture.frame(&ctx);
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            self.panels.open(&path);
            if let Some(document) = &self.panels.document {
                ctx.send_viewport_cmd(ViewportCommand::Title(window_title(Some(document))));
            }
        }
        // Keys typed into a field are not commands.
        if ctx.memory(|m| m.focused().is_none()) {
            if ctx.input(|i| i.key_pressed(Key::F5)) {
                self.panels.reload();
            }
            if ctx.input(|i| i.key_pressed(Key::F)) {
                self.panels.canvas.fit();
            }
        }

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.heading("Meshroom");
                ui.separator();
                if let Some(document) = &self.panels.document {
                    ui.label(document.title());
                    ui.label(RichText::new("read only").small().color(theme::WEAK));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let button = egui::Button::new("Reload");
                    let ready = self.panels.document.is_some();
                    if ui.add_enabled(ready, button).on_hover_text("F5").clicked() {
                        self.panels.reload();
                    }
                });
            });
            if let Some(document) = &self.panels.document {
                progress(ui, document);
            }
        });
        egui::Panel::bottom("status").show(ui, |ui| {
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
                        .color(theme::WEAK),
                ),
                (None, None) => ui.label(
                    RichText::new("Not saved: no cache")
                        .small()
                        .color(theme::WEAK),
                ),
            }
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                DockArea::new(&mut self.dock)
                    .style(egui_dock::Style::from_egui(ui.style()))
                    .show_leaf_close_all_buttons(false)
                    .show_leaf_collapse_buttons(false)
                    .show_close_buttons(false)
                    .show_inside(ui, &mut self.panels);
            });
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
        let color = theme::status_color(node.status.status).unwrap_or(Color32::from_gray(38));
        let part = Rect::from_min_size(
            area.min + vec2(width * i as f32, 0.0),
            vec2((width - 2.0).max(1.0), area.height()),
        );
        ui.painter().rect_filled(part, 0.0, color);
    }
}
