//! The graph editor's canvas, with upstream's gestures: a box selects, a node
//! dragged moves the selection, a pin dragged to another links them; the
//! middle button, or Alt with the left one, pans; Alt and a click selects what
//! follows a node, Ctrl and Alt draw a line that cuts edges. Changes go back to
//! the caller to make.

use std::path::Path;

use eframe::egui::{
    self, Align2, Color32, FontId, Key, Modifiers, PointerButton, Pos2, Rect, Stroke, StrokeKind,
    Vec2, epaint::CubicBezierShape, pos2, vec2,
};
use meshroom_core::{Status, compute::Telemetry, desc::Type, registry};

use crate::{
    chunks,
    history::Change,
    icons,
    model::{Anchor, Document, GraphNode},
    theme::{self, Tip},
};

/// Upstream's node width, which positions in project files are spaced for.
const WIDTH: f32 = 160.0;
const HEADER: f32 = 24.0;
const STRIPE: f32 = 3.0;
/// The bar of a running node.
const PROGRESS: f32 = 4.0;
const ROW: f32 = 15.0;
/// Upstream's colours for nodes.
const COLORS: [[u8; 3]; 14] = [
    [0xE3, 0x5C, 0x03],
    [0xFF, 0xAD, 0x7D],
    [0xD0, 0xAE, 0x22],
    [0xC9, 0xC7, 0x70],
    [0x3D, 0x69, 0x53],
    [0x79, 0xC6, 0x2F],
    [0x02, 0x62, 0x7E],
    [0x2C, 0xB9, 0xCC],
    [0x14, 0x53, 0xE6],
    [0x50, 0x7D, 0xD0],
    [0x4D, 0x3E, 0x5C],
    [0xA2, 0x52, 0xBD],
    [0xB6, 0x15, 0x18],
    [0xC1, 0x61, 0x62],
];
/// How near, in points, the pointer has to be to a pin or an edge.
const REACH: f32 = 7.0;

#[derive(Clone, Copy)]
enum Fit {
    /// The whole graph, however small.
    All,
    /// As much of it as can be read, from its start: what a project opens with.
    Start,
}

/// What the canvas asks of its caller.
pub enum Action {
    /// A node double-clicked: show what it computed.
    Open(usize),
    Change(Change),
    /// Put these nodes on the clipboard.
    Copy(Vec<String>),
    /// And take them away.
    Cut(Vec<String>),
    /// Compute these nodes and what they need.
    Compute(Vec<String>),
    /// Remove what these nodes computed.
    DeleteData(Vec<String>),
    /// Set what is left submitted of these nodes back to nothing.
    ClearPending(Vec<String>),
}

enum Drag {
    Pan,
    /// The selection, moved by this much so far, in graph units.
    Nodes(Vec<String>, Vec2),
    /// From where, in graph units; whether it adds to the selection or takes
    /// away from it.
    Box(Pos2, Modifiers),
    /// From a pin: the node, where on it, and the link it would make.
    Link(usize, Anchor, String),
    /// A line that cuts the edges it crosses: from where, in graph units.
    Cut(Pos2),
}

/// The search for nodes: what for, and which of those found was gone to last.
#[derive(Default)]
struct Search {
    text: String,
    at: Option<usize>,
    /// Put the keyboard into the field in the next frame.
    focus: bool,
}

/// What a right click was on.
enum Menu {
    Nodes,
    Edge { node: String, path: String },
}

pub struct Canvas {
    pan: Vec2,
    zoom: f32,
    /// What to bring into view in the next frame.
    fit: Option<Fit>,
    /// The nodes selected, by name.
    selection: Vec<String>,
    drag: Option<Drag>,
    menu: Option<Menu>,
    /// The menu of node types to add: where, in graph units, and the search.
    adding: Option<(Pos2, String)>,
    search: Search,
    /// Whether the colours are shown.
    palette: bool,
    /// The clipboard was asked for from the menu: where its nodes go, in graph
    /// units, and when, as nothing comes back if it holds no text.
    pasting: Option<(Pos2, f64)>,
    /// Where the pointer was at the last right click, in graph units.
    clicked: Pos2,
    /// Whether keys typed are for the graph: the last click was in it.
    focused: bool,
    /// A computation runs: nothing else can be computed or removed.
    pub computing: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.0,
            fit: Some(Fit::Start),
            selection: Vec::new(),
            drag: None,
            menu: None,
            adding: None,
            search: Search::default(),
            palette: false,
            pasting: None,
            clicked: Pos2::ZERO,
            focused: false,
            computing: false,
        }
    }
}

fn rect(node: &GraphNode) -> Rect {
    let rows = node.outputs.len() + node.inputs.len();
    Rect::from_min_size(
        pos2(node.position[0], node.position[1]),
        vec2(WIDTH, HEADER + STRIPE + ROW * rows.max(1) as f32 + 6.0),
    )
}

/// Where an edge meets a node, in graph coordinates. An input has a second place
/// on the right, from which it passes its value on.
fn anchor(node: &GraphNode, anchor: Anchor, leaving: bool) -> Pos2 {
    let x = if leaving { WIDTH } else { 0.0 };
    let y = match anchor {
        Anchor::Node => HEADER / 2.0,
        Anchor::Output(row) => HEADER + STRIPE + ROW * (row as f32 + 0.5) + 2.0,
        Anchor::Input(row) => {
            HEADER + STRIPE + ROW * ((node.outputs.len() + row) as f32 + 0.5) + 2.0
        }
    };
    pos2(node.position[0] + x, node.position[1] + y)
}

fn pin_name(node: &GraphNode, at: Anchor) -> Option<&str> {
    match at {
        Anchor::Output(i) => node.outputs.get(i).map(|p| p.name.as_str()),
        Anchor::Input(i) => node.inputs.get(i).map(|p| p.name.as_str()),
        Anchor::Node => None,
    }
}

/// The type an attribute links as: a list as its items.
fn base_type(desc: &meshroom_core::desc::Attribute) -> (Type, &meshroom_core::desc::Attribute) {
    match (desc.kind, desc.element_desc.as_deref()) {
        (Type::ListAttribute, Some(element)) => (element.kind, element),
        _ => (desc.kind, desc),
    }
}

/// The kinds of a group's parts, depth first, as upstream compares groups.
fn flat_kinds(desc: &meshroom_core::desc::Attribute, out: &mut Vec<Type>) {
    for item in &desc.items {
        out.push(base_type(item).0);
        if item.kind.is_group() {
            flat_kinds(item, out);
        }
    }
}

/// Whether upstream lets `source` (`Node.attribute`) link to an input of
/// `node`: the same type, a choice its values' type, groups alike; no cycle.
fn can_link(document: &Document, source: &str, node: usize, input: &str) -> bool {
    let project = &document.project;
    let registry = registry();
    let to_node = &document.nodes[node];
    let Some((from_node, from_path)) = source.split_once('.') else {
        return false;
    };
    if to_node.result.is_err() {
        return false;
    }
    let (Ok(from), Ok(to)) = (
        project.attribute_desc(registry, from_node, from_path),
        project.attribute_desc(registry, &to_node.name, input),
    ) else {
        return false;
    };
    let (from_type, from_base) = base_type(from);
    let (to_type, to_base) = base_type(to);
    let compatible = if from_type == to_type {
        if from_type.is_group() {
            let (mut a, mut b) = (Vec::new(), Vec::new());
            flat_kinds(from_base, &mut a);
            flat_kinds(to_base, &mut b);
            a == b
        } else {
            true
        }
    } else if to_type == Type::ChoiceParam {
        let example = to_base.values.first();
        let expected = match example {
            Some(serde_json::Value::Number(n)) if n.is_i64() => Some(Type::IntParam),
            Some(serde_json::Value::Number(_)) => Some(Type::FloatParam),
            Some(serde_json::Value::String(_)) => Some(Type::StringParam),
            _ => None,
        };
        expected == Some(from_type)
    } else {
        false
    };
    if !compatible {
        return false;
    }
    // A list to a list that has items already.
    if from.kind == Type::ListAttribute
        && to.kind == Type::ListAttribute
        && project
            .stored(&to_node.name, input)
            .and_then(|v| v.as_array())
            .is_some_and(|items| !items.is_empty())
    {
        return false;
    }
    from_node != to_node.name && !project.ancestors(from_node).contains(&to_node.name)
}

/// Opens a folder in the system's file manager.
pub fn reveal(folder: &Path) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    if let Err(error) = std::process::Command::new(program).arg(folder).spawn() {
        tracing::warn!("cannot open {}: {error}", folder.display());
    }
}

impl Canvas {
    pub fn fit(&mut self) {
        self.fit = Some(Fit::All);
    }

    /// Puts the keyboard into the search for nodes.
    pub fn search(&mut self) {
        self.search.focus = true;
    }

    /// Opens the menu of node types in the middle of the graph.
    #[cfg(feature = "screenshot")]
    pub fn open_adding(&mut self) {
        self.adding = Some((pos2(0.0, 0.0), "feat".into()));
    }

    /// Lays the graph out, shows the colours and searches, for a picture.
    #[cfg(feature = "screenshot")]
    pub fn show_arranged(&mut self, document: &Document) -> Option<Action> {
        self.fit();
        self.search.text = "map".into();
        self.palette = true;
        let selection = std::mem::take(&mut self.selection);
        let action = self.arrange(document, Arrange::Layout);
        self.selection = selection;
        action
    }

    /// Selects just these nodes, such as those a change made.
    pub fn select_only(&mut self, names: Vec<String>) {
        self.selection = names;
    }

    /// Draws the graph and takes what is done to it.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        telemetry: Option<&Telemetry>,
        selected: &mut Option<usize>,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let (area, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, theme::window());
        if let Some(fit) = self.fit.take() {
            self.show(fit, document, area.size());
        }
        // The selection follows the node shown in the inspector.
        self.selection.retain(|name| document.find(name).is_some());
        if let Some(node) = selected.and_then(|i| document.nodes.get(i))
            && !self.selection.contains(&node.name)
        {
            self.selection = vec![node.name.clone()];
        }
        let pressed_elsewhere =
            ui.input(|i| i.pointer.any_pressed()) && !response.hovered() && self.adding.is_none();
        if pressed_elsewhere {
            self.focused = false;
        }
        if response.is_pointer_button_down_on() {
            self.focused = true;
        }

        if response.hovered() {
            let (scroll, pinch, pointer) = ui.input(|i| {
                (
                    i.smooth_scroll_delta().y,
                    i.zoom_delta(),
                    i.pointer.hover_pos(),
                )
            });
            if let Some(pointer) = pointer {
                let factor = (scroll * 0.002).exp() * pinch;
                if factor != 1.0 && self.adding.is_none() {
                    let zoom = (self.zoom * factor).clamp(0.05, 3.0);
                    let at = pointer - area.min;
                    self.pan = at - (at - self.pan) * (zoom / self.zoom);
                    self.zoom = zoom;
                }
            }
        }
        let zoom = self.zoom;
        let origin = area.min + self.pan;
        let to_graph = |p: Pos2| ((p - origin) / zoom).to_pos2();
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let modifiers = ui.input(|i| i.modifiers);
        let under = |at: Option<Pos2>| {
            let p = to_graph(at?);
            document.nodes.iter().rposition(|n| rect(n).contains(p))
        };

        // Gestures.
        if response.drag_started() {
            // Where the button went down: a quick hand is further by now.
            let start = ui
                .input(|i| i.pointer.press_origin())
                .or(response.interact_pointer_pos());
            let middle = response.dragged_by(PointerButton::Middle);
            let primary = response.dragged_by(PointerButton::Primary);
            if primary && modifiers.alt && modifiers.command {
                self.drag = start.map(|p| Drag::Cut(to_graph(p)));
            } else if middle || modifiers.alt {
                self.drag = Some(Drag::Pan);
            } else if response.dragged_by(PointerButton::Primary) {
                if let Some((node, at)) = start.and_then(|p| self.pin_at(document, p, origin, true))
                {
                    let name = &document.nodes[node].name;
                    let pin = pin_name(&document.nodes[node], at).unwrap_or_default();
                    self.drag = Some(Drag::Link(node, at, format!("{name}.{pin}")));
                } else if let Some(node) = under(start) {
                    let name = document.nodes[node].name.clone();
                    if !self.selection.contains(&name) {
                        if !(modifiers.shift || modifiers.command) {
                            self.selection.clear();
                        }
                        self.selection.push(name);
                        *selected = Some(node);
                    }
                    self.drag = Some(Drag::Nodes(self.selection.clone(), Vec2::ZERO));
                } else if let Some(start) = start {
                    self.drag = Some(Drag::Box(to_graph(start), modifiers));
                }
            }
        }
        if response.dragged() {
            let delta = response.drag_delta();
            match &mut self.drag {
                Some(Drag::Pan) => self.pan += delta,
                Some(Drag::Nodes(_, moved)) => *moved += delta / zoom,
                _ => {}
            }
        }
        if response.drag_stopped() {
            match self.drag.take() {
                Some(Drag::Nodes(names, moved)) if moved != Vec2::ZERO => {
                    let places = names
                        .iter()
                        .filter_map(|name| {
                            let node = &document.nodes[document.find(name)?];
                            let p = pos2(node.position[0], node.position[1]) + moved;
                            Some((name.clone(), [p.x.round() as i64, p.y.round() as i64]))
                        })
                        .collect();
                    actions.push(Action::Change(Change::Move(places)));
                }
                Some(Drag::Box(from, with)) => {
                    if let Some(to) = pointer {
                        let chosen = Rect::from_two_pos(from, to_graph(to));
                        let inside: Vec<String> = document
                            .nodes
                            .iter()
                            .filter(|n| chosen.intersects(rect(n)))
                            .map(|n| n.name.clone())
                            .collect();
                        if with.command {
                            self.selection.retain(|n| !inside.contains(n));
                        } else {
                            if !with.shift {
                                self.selection.clear();
                            }
                            for name in inside {
                                if !self.selection.contains(&name) {
                                    self.selection.push(name);
                                }
                            }
                        }
                        *selected = self.selection.last().and_then(|n| document.find(n));
                    }
                }
                Some(Drag::Cut(from)) => {
                    let line = pointer.map(|to| [origin + from.to_vec2() * zoom, to]);
                    let cut = line.map_or(Vec::new(), |l| self.edges_across(document, l, origin));
                    if !cut.is_empty() {
                        let links = cut.into_iter().map(|i| {
                            let edge = &document.edges[i];
                            (document.nodes[edge.to.0].name.clone(), edge.target.clone())
                        });
                        actions.push(Action::Change(Change::Disconnects(links.collect())));
                    }
                }
                Some(Drag::Link(_, _, source)) => {
                    if let Some((node, Anchor::Input(row))) =
                        pointer.and_then(|p| self.pin_at(document, p, origin, false))
                        && let Some(input) = document.nodes[node].inputs.get(row)
                        && can_link(document, &source, node, &input.name)
                    {
                        actions.push(Action::Change(Change::Connect {
                            source,
                            node: document.nodes[node].name.clone(),
                            path: input.name.clone(),
                        }));
                    }
                }
                _ => {}
            }
        }
        if response.clicked() {
            let node = under(response.interact_pointer_pos());
            match node {
                Some(node) => {
                    let name = document.nodes[node].name.clone();
                    if modifiers.alt {
                        // The nodes that follow, and this one last: it is the one shown.
                        if !modifiers.shift {
                            self.selection.clear();
                        }
                        let mut following = document.project.descendants(&[&name]);
                        following.retain(|n| *n != name);
                        following.push(name);
                        self.selection.retain(|n| !following.contains(n));
                        self.selection.extend(following);
                    } else if modifiers.command {
                        if let Some(at) = self.selection.iter().position(|n| *n == name) {
                            self.selection.remove(at);
                        } else {
                            self.selection.push(name);
                        }
                    } else if modifiers.shift {
                        if !self.selection.contains(&name) {
                            self.selection.push(name);
                        }
                    } else {
                        self.selection = vec![name];
                    }
                    *selected = self.selection.last().and_then(|n| document.find(n));
                }
                None if !modifiers.any() => {
                    self.selection.clear();
                    *selected = None;
                }
                None if modifiers.alt => {
                    let at = response.interact_pointer_pos();
                    if let Some(edge) = at.and_then(|p| self.edge_at(document, p, origin)) {
                        let edge = &document.edges[edge];
                        actions.push(Action::Change(Change::Disconnect {
                            node: document.nodes[edge.to.0].name.clone(),
                            path: edge.target.clone(),
                        }));
                    }
                }
                None => {}
            }
        }
        if response.double_clicked()
            && let Some(node) = under(response.interact_pointer_pos())
        {
            actions.push(Action::Open(node));
        }
        if response.secondary_clicked() {
            let at = response.interact_pointer_pos();
            self.clicked = at.map_or(self.clicked, to_graph);
            if let Some(node) = under(at) {
                let name = document.nodes[node].name.clone();
                // A right click on a node out of the selection selects it.
                if !self.selection.contains(&name) {
                    self.selection = vec![name];
                    *selected = Some(node);
                }
                self.menu = Some(Menu::Nodes);
            } else if let Some(edge) = at.and_then(|p| self.edge_at(document, p, origin)) {
                let edge = &document.edges[edge];
                self.menu = Some(Menu::Edge {
                    node: document.nodes[edge.to.0].name.clone(),
                    path: edge.target.clone(),
                });
            } else {
                // Upstream's right click on the canvas: the node types.
                self.menu = None;
                self.adding = at.map(|p| (to_graph(p), String::new()));
            }
        }
        self.keys(
            ui,
            document,
            pointer.filter(|p| area.contains(*p)).map(to_graph),
            to_graph(area.center()),
            &mut actions,
        );

        // Where each node is drawn: moved along while dragged.
        let moved = |node: &GraphNode| -> Vec2 {
            match &self.drag {
                Some(Drag::Nodes(names, by)) if names.contains(&node.name) => *by,
                _ => Vec2::ZERO,
            }
        };
        let screen = |p: Pos2| origin + p.to_vec2() * zoom;
        let place = |node: &GraphNode, p: Pos2| screen(p + moved(node));

        // A dot grid.
        let step = 40.0 * zoom;
        if step > 12.0 {
            let dot = theme::palette().dots;
            let mut x = area.min.x + self.pan.x.rem_euclid(step);
            while x < area.max.x {
                let mut y = area.min.y + self.pan.y.rem_euclid(step);
                while y < area.max.y {
                    painter.circle_filled(pos2(x, y), 1.0, dot);
                    y += step;
                }
                x += step;
            }
        }

        let hovered_edge = pointer
            .filter(|p| area.contains(*p) && self.drag.is_none())
            .and_then(|p| self.edge_at(document, p, origin));
        let cut = match (&self.drag, pointer) {
            (Some(Drag::Cut(from)), Some(to)) => {
                self.edges_across(document, [screen(*from), to], origin)
            }
            _ => Vec::new(),
        };
        for (i, edge) in document.edges.iter().enumerate() {
            let from = &document.nodes[edge.from.0];
            let to = &document.nodes[edge.to.0];
            let a = place(from, anchor(from, edge.from.1, true));
            let b = place(to, anchor(to, edge.to.1, false));
            let near = self.selection.contains(&from.name) || self.selection.contains(&to.name);
            let color = if cut.contains(&i) {
                theme::ERROR
            } else if near || hovered_edge == Some(i) {
                theme::SELECTED
            } else {
                theme::text()
            };
            let dashed = matches!(edge.from.1, Anchor::Input(_));
            self.curve(&painter, area, a, b, color, dashed);
        }

        // Text is rasterised for each size: keep to half points.
        let font = |size: f32| FontId::proportional((size * zoom * 2.0).round() / 2.0);
        let readable = zoom > 0.45;
        for node in &document.nodes {
            let shape = rect(node);
            let body = Rect::from_min_max(place(node, shape.min), place(node, shape.max));
            if !area.intersects(body.expand(8.0)) {
                continue;
            }
            let chosen = self.selection.contains(&node.name);
            // Upstream's: 3-pixel corners, a soft shadow all round, the body
            // a little transparent.
            let corner = 3.0 * zoom;
            let shadow = egui::epaint::Shadow {
                offset: [0, 0],
                blur: (4.0 * zoom).round() as u8,
                spread: 0,
                color: Color32::from_black_alpha(if theme::is_light() { 50 } else { 110 }),
            };
            painter.add(shadow.as_shape(body, corner));
            painter.rect_filled(body, corner, theme::palette().node.gamma_multiply(0.85));
            let header = Rect::from_min_size(body.min, vec2(body.width(), HEADER * zoom));
            let header_color = match node.color {
                _ if chosen => theme::SELECTED,
                Some([r, g, b]) => Color32::from_rgb(r, g, b),
                None => theme::base(),
            };
            painter.rect_filled(header, corner, header_color);
            self.stripe(&painter, node, header, zoom);

            let outline = if node.result.is_err() {
                Stroke::new(1.5, theme::WARNING)
            } else if chosen {
                Stroke::new(1.5, theme::SELECTED)
            } else {
                Stroke::new(1.0, theme::border())
            };
            painter.rect_stroke(body, corner, outline, StrokeKind::Outside);
            // How far a running node is, along its lower edge; seen from afar too.
            if let Some(done) = chunks::node_fraction(telemetry, node) {
                let height = (PROGRESS * zoom).max(3.0);
                let bar =
                    Rect::from_min_max(body.left_bottom() - vec2(0.0, height), body.right_bottom());
                chunks::fill(&painter, bar, corner, theme::WARNING, Some(done));
            }

            if readable {
                // Dark text on a light header.
                let [r, g, b, _] = header_color.to_array().map(f32::from);
                let light = 0.299 * r + 0.587 * g + 0.114 * b > 140.0;
                let text = if chosen {
                    theme::highlighted_text()
                } else if light {
                    Color32::BLACK
                } else {
                    Color32::from_gray(235)
                };
                painter
                    .with_clip_rect(header.shrink2(vec2(6.0 * zoom, 0.0)).intersect(area))
                    .text(
                        header.left_center() + vec2(8.0 * zoom, 0.0),
                        Align2::LEFT_CENTER,
                        &node.label,
                        font(12.0),
                        text,
                    );
            }
            self.pins(
                &painter.with_clip_rect(body.expand(5.0 * zoom).intersect(area)),
                node,
                |p| place(node, p),
                font(10.0),
                readable,
            );
        }

        // What is being dragged.
        match &self.drag {
            Some(Drag::Box(from, _)) => {
                if let Some(to) = pointer {
                    let chosen = Rect::from_two_pos(screen(*from), to);
                    painter.rect_filled(chosen, 0.0, theme::SELECTED.gamma_multiply(0.15));
                    painter.rect_stroke(
                        chosen,
                        0.0,
                        Stroke::new(1.0, theme::SELECTED),
                        StrokeKind::Inside,
                    );
                }
            }
            Some(Drag::Cut(from)) => {
                if let Some(to) = pointer {
                    painter.line_segment([screen(*from), to], Stroke::new(1.5, theme::ERROR));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
            }
            Some(Drag::Link(node, at, source)) => {
                if let Some(to) = pointer {
                    let a = screen(anchor(&document.nodes[*node], *at, true));
                    let target = self.pin_at(document, to, origin, false).filter(|(n, at)| {
                        let input = pin_name(&document.nodes[*n], *at).unwrap_or_default();
                        can_link(document, source, *n, input)
                    });
                    let (b, color) = match target {
                        Some((n, at)) => (
                            screen(anchor(&document.nodes[n], at, false)),
                            theme::SELECTED,
                        ),
                        None => (to, theme::text()),
                    };
                    self.curve(&painter, area, a, b, color, false);
                }
            }
            _ => {}
        }

        self.menus(&response, document, selected, &mut actions);
        self.adding_menu(ui, area, origin, &mut actions);

        theme::toolbar(ui, area, false, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(icons::with(icons::FULLSCREEN, "Fit"))
                    .tip("Show the whole graph (F)")
                    .clicked()
                {
                    self.fit();
                }
                if ui
                    .button(icons::ADD)
                    .tip("Add a node (Tab, or a right click on the graph)")
                    .clicked()
                {
                    self.adding = Some((to_graph(area.center()), String::new()));
                }
                self.arrange_buttons(ui, document, &mut actions);
                ui.separator();
                self.search_field(ui, document, area.size(), selected);
                ui.label(format!("{:.0}%", self.zoom * 100.0));
            });
        });
        actions
    }

    /// Upstream's Auto-Layout, its alignments, which it only has keys for, and its colours.
    fn arrange_buttons(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        actions: &mut Vec<Action>,
    ) {
        let several = self.selection.len() > 1;
        if ui
            .button(icons::LINEAR_SCALE)
            .tip(if several {
                "Lay out the selected nodes"
            } else {
                "Lay out the whole graph"
            })
            .clicked()
        {
            actions.extend(self.arrange(document, Arrange::Layout));
            if !several {
                self.fit();
            }
        }
        let colors = ui
            .add_enabled(
                !self.selection.is_empty(),
                egui::Button::new(icons::PALETTE),
            )
            .tip("Colour the selected nodes (C)");
        if colors.clicked() {
            self.palette ^= true;
        }
        self.palette &= !self.selection.is_empty();
        let mut chosen = None;
        egui::Popup::from_response(&colors)
            .open_bool(&mut self.palette)
            .align(egui::RectAlign::TOP)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                let swatch = |ui: &mut egui::Ui, color: Color32| {
                    let (rect, swatch) =
                        ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::click());
                    ui.painter().rect_filled(rect, 2.0, color);
                    if swatch.hovered() {
                        let stroke = Stroke::new(1.5, theme::text());
                        ui.painter()
                            .rect_stroke(rect, 2.0, stroke, StrokeKind::Inside);
                    }
                    (rect, swatch)
                };
                egui::Grid::new("node colours")
                    .min_col_width(0.0)
                    .spacing([3.0, 3.0])
                    .show(ui, |ui| {
                        let (rect, none) = swatch(ui, Color32::WHITE);
                        let line = [rect.left_bottom(), rect.right_top()];
                        ui.painter()
                            .line_segment(line, Stroke::new(2.0, theme::ERROR));
                        if none.on_hover_text("No colour").clicked() {
                            chosen = Some(String::new());
                        }
                        for (i, [r, g, b]) in COLORS.into_iter().enumerate() {
                            if (i + 1) % 5 == 0 {
                                ui.end_row();
                            }
                            if swatch(ui, Color32::from_rgb(r, g, b)).1.clicked() {
                                chosen = Some(format!("#{r:02X}{g:02X}{b:02X}"));
                            }
                        }
                    });
            });
        if let Some(color) = chosen {
            self.palette = false;
            let values = self.selection.iter().filter(|name| {
                let node = document.find(name).map(|i| &document.nodes[i]);
                node.is_some_and(|n| n.result.is_ok())
            });
            actions.push(Action::Change(Change::SetAll {
                values: values
                    .map(|n| (n.clone(), "color".into(), color.clone().into()))
                    .collect(),
                label: "Set Nodes Color".into(),
            }));
        }
    }

    fn arrange(&self, document: &Document, how: Arrange) -> Option<Action> {
        let names: Vec<&str> = self.selection.iter().map(String::as_str).collect();
        let project = &document.project;
        let height = |name: &str| {
            let node = document.find(name).map(|i| &document.nodes[i]);
            node.map_or(0, |n| rect(n).height().ceil() as i64)
        };
        let (places, label) = match how {
            Arrange::Layout => (project.auto_layout(&names, height), "Graph Auto-Layout"),
            Arrange::Row => (
                project.align_horizontally(&names),
                "Align nodes horizontally",
            ),
            Arrange::Column => (
                project.align_vertically(&names, height),
                "Align nodes vertically",
            ),
        };
        (!places.is_empty()).then(|| Action::Change(Change::Arrange(places, label)))
    }

    /// Upstream's search: Enter and the arrows go from one node found to the next.
    fn search_field(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        size: Vec2,
        selected: &mut Option<usize>,
    ) {
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.search.text)
                .hint_text(icons::with(icons::SEARCH, "Search"))
                .desired_width(130.0),
        );
        if std::mem::take(&mut self.search.focus) {
            field.request_focus();
        }
        if field.changed() {
            self.search.at = None;
        }
        let found = found(document, &self.search.text);
        if self.search.text.is_empty() {
            return;
        }
        let mut step = None;
        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            step = Some(!ui.input(|i| i.modifiers.shift));
            field.request_focus();
        }
        let any = !found.is_empty();
        let back = egui::Button::new(icons::NAVIGATE_BEFORE);
        if ui
            .add_enabled(any, back)
            .tip("Previous (Shift+Enter)")
            .clicked()
        {
            step = Some(false);
        }
        let next = egui::Button::new(icons::NAVIGATE_NEXT);
        if ui.add_enabled(any, next).tip("Next (Enter)").clicked() {
            step = Some(true);
        }
        if let Some(forward) = step
            && any
        {
            let count = found.len();
            let at = match (self.search.at, forward) {
                (None, true) => 0,
                (None, false) => count - 1,
                (Some(at), true) => (at + 1) % count,
                (Some(at), false) => (at + count - 1) % count,
            };
            self.search.at = Some(at);
            let node = found[at.min(count - 1)];
            self.selection = vec![document.nodes[node].name.clone()];
            *selected = Some(node);
            self.zoom = self.zoom.max(1.0);
            self.pan = size / 2.0 - rect(&document.nodes[node]).center().to_vec2() * self.zoom;
        }
        let at = self.search.at.map_or(0, |at| at + 1);
        ui.label(format!("{at}/{}", found.len()));
    }

    /// Upstream's keys over the graph.
    fn keys(
        &mut self,
        ui: &egui::Ui,
        document: &Document,
        pointer: Option<Pos2>,
        middle: Pos2,
        actions: &mut Vec<Action>,
    ) {
        // What the menu asked for comes back as if pasted with the keys.
        let now = ui.input(|i| i.time);
        let asked = self.pasting.filter(|(_, when)| now - when < 1.0);
        self.pasting = asked;
        if let Some((at, _)) = asked
            && let Some(text) = pasted(ui)
        {
            self.pasting = None;
            actions.push(paste(text, at));
        }
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        if !self.focused || typing || self.adding.is_some() {
            return;
        }
        if let Some(text) = pasted(ui) {
            actions.push(paste(text, pointer.unwrap_or(middle)));
        }
        let names = self.selection.clone();
        let (copy, cut) = ui.input(|i| {
            let any = |wanted: fn(&egui::Event) -> bool| i.events.iter().any(wanted);
            (
                any(|e| matches!(e, egui::Event::Copy)),
                any(|e| matches!(e, egui::Event::Cut)),
            )
        });
        let (row, column, color) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::SHIFT, Key::H),
                i.consume_key(Modifiers::SHIFT, Key::V),
                i.consume_key(Modifiers::NONE, Key::C),
            )
        });
        let (alt, delete, duplicate, disconnect, tab, escape) = ui.input_mut(|i| {
            let alt = i.modifiers.alt;
            let pressed = |i: &mut egui::InputState, key| {
                i.consume_key(Modifiers::NONE, key) || i.consume_key(Modifiers::ALT, key)
            };
            (
                alt,
                pressed(i, Key::Delete) || pressed(i, Key::Backspace),
                pressed(i, Key::D),
                i.consume_key(Modifiers::NONE, Key::X),
                i.consume_key(Modifiers::NONE, Key::Tab),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if escape {
            self.drag = None;
        }
        if tab && let Some(at) = pointer {
            self.adding = Some((at, String::new()));
        }
        if names.is_empty() {
            return;
        }
        if cut {
            actions.push(Action::Cut(names.clone()));
        } else if copy {
            actions.push(Action::Copy(names.clone()));
        }
        if row {
            actions.extend(self.arrange(document, Arrange::Row));
        }
        if column {
            actions.extend(self.arrange(document, Arrange::Column));
        }
        if color {
            self.palette ^= true;
        }
        if delete {
            actions.push(Action::Change(if alt {
                Change::RemoveFrom(names.clone())
            } else {
                Change::Remove(names.clone())
            }));
        }
        if duplicate {
            actions.push(Action::Change(if alt {
                Change::DuplicateFrom(names.clone())
            } else {
                Change::Duplicate(names.clone())
            }));
        }
        if disconnect {
            actions.push(Action::Change(disconnect_nodes(document, &names)));
        }
    }

    /// The menus of a right click on nodes or on an edge.
    fn menus(
        &mut self,
        response: &egui::Response,
        document: &Document,
        selected: &Option<usize>,
        actions: &mut Vec<Action>,
    ) {
        let names = self.selection.clone();
        let plural = if names.len() > 1 { "Nodes" } else { "Node" };
        let mut chosen = None;
        let mut arrange = None;
        let menu = response.context_menu(|ui| match &self.menu {
            Some(Menu::Nodes) => {
                let folder = selected
                    .and_then(|i| document.nodes.get(i))
                    .and_then(|n| n.folder.as_deref())
                    .filter(|f| f.is_dir());
                if ui
                    .add_enabled(
                        folder.is_some(),
                        egui::Button::new(icons::with(icons::FOLDER_OPEN, "Open Folder")),
                    )
                    .clicked()
                {
                    if let Some(folder) = folder {
                        reveal(folder);
                    }
                    ui.close();
                }
                ui.separator();
                let nodes: Vec<&GraphNode> = names
                    .iter()
                    .filter_map(|n| document.find(n))
                    .map(|i| &document.nodes[i])
                    .collect();
                let idle = !self.computing;
                if ui
                    .add_enabled(
                        idle,
                        egui::Button::new(icons::with(icons::PLAY_ARROW, "Compute")),
                    )
                    .tip("Compute the selected Node(s) and the nodes they need")
                    .clicked()
                {
                    actions.push(Action::Compute(names.clone()));
                    ui.close();
                }
                let pending = nodes
                    .iter()
                    .any(|n| matches!(n.status.status, Status::Submitted | Status::Running));
                if ui
                    .add_enabled(
                        idle && pending,
                        egui::Button::new(icons::with(icons::CLEAR, "Clear Pending Status")),
                    )
                    .tip("What a computation that is gone left submitted")
                    .clicked()
                {
                    actions.push(Action::ClearPending(names.clone()));
                    ui.close();
                }
                let names_given: Vec<&str> = names.iter().map(String::as_str).collect();
                let following = document.project.descendants(&names_given);
                let computed = |names: &[String]| {
                    let nodes = names.iter().filter_map(|n| document.find(n));
                    let mut folders = nodes.filter_map(|i| document.nodes[i].folder.as_deref());
                    folders.any(Path::is_dir)
                };
                ui.horizontal(|ui| {
                    let text = icons::with(icons::DELETE_SWEEP, "Delete Data");
                    let one = egui::Button::new(text);
                    if ui.add_enabled(idle && computed(&names), one).clicked() {
                        actions.push(Action::DeleteData(names.clone()));
                        ui.close();
                    }
                    let all = egui::Button::new("From Here");
                    if ui
                        .add_enabled(idle && computed(&following), all)
                        .tip("Delete Data of these and of the nodes that depend on them")
                        .clicked()
                    {
                        actions.push(Action::DeleteData(following.clone()));
                        ui.close();
                    }
                });
                ui.separator();
                let text = icons::with(icons::CONTENT_CUT, &format!("Cut {plural}"));
                if ui.button(text).clicked() {
                    actions.push(Action::Cut(names.clone()));
                    ui.close();
                }
                let text = icons::with(icons::CONTENT_COPY, &format!("Copy {plural}"));
                if ui.button(text).clicked() {
                    actions.push(Action::Copy(names.clone()));
                    ui.close();
                }
                let text = icons::with(icons::CONTENT_PASTE, "Paste Nodes");
                if ui
                    .button(text)
                    .tip("The nodes copied, here or in another project")
                    .clicked()
                {
                    self.pasting = Some((self.clicked, ui.input(|i| i.time)));
                    ui.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    ui.close();
                }
                if names.len() > 1 {
                    ui.menu_button("Arrange", |ui| {
                        for (text, how) in [
                            ("Align Horizontally (Shift+H)", Arrange::Row),
                            ("Align Vertically (Shift+V)", Arrange::Column),
                            ("Auto-Layout", Arrange::Layout),
                        ] {
                            if ui.button(text).clicked() {
                                arrange = Some(how);
                                ui.close();
                            }
                        }
                    });
                }
                ui.separator();
                if ui
                    .button(icons::with(
                        icons::LINK_OFF,
                        &format!("Disconnect {plural}"),
                    ))
                    .tip("Disconnect all edges from the selected Node(s)")
                    .clicked()
                {
                    chosen = Some(disconnect_nodes(document, &names));
                    ui.close();
                }
                let pair = |ui: &mut egui::Ui,
                            text: String,
                            one: Change,
                            all: Change,
                            chosen: &mut Option<Change>| {
                    ui.horizontal(|ui| {
                        if ui.button(&text).clicked() {
                            *chosen = Some(one);
                            ui.close();
                        }
                        if ui
                            .button("From Here")
                            .tip(format!("{text} and the nodes that depend on them"))
                            .clicked()
                        {
                            *chosen = Some(all);
                            ui.close();
                        }
                    });
                };
                pair(
                    ui,
                    icons::with(icons::CONTENT_COPY, &format!("Duplicate {plural}")),
                    Change::Duplicate(names.clone()),
                    Change::DuplicateFrom(names.clone()),
                    &mut chosen,
                );
                pair(
                    ui,
                    icons::with(icons::DELETE, &format!("Remove {plural}")),
                    Change::Remove(names.clone()),
                    Change::RemoveFrom(names.clone()),
                    &mut chosen,
                );
            }
            Some(Menu::Edge { node, path }) => {
                if ui
                    .button(icons::with(icons::LINK_OFF, "Remove Edge"))
                    .clicked()
                {
                    chosen = Some(Change::Disconnect {
                        node: node.clone(),
                        path: path.clone(),
                    });
                    ui.close();
                }
            }
            None => {
                ui.close();
            }
        });
        // Keys go to the graph after its menu was used.
        self.focused |= menu.is_some();
        if let Some(change) = chosen {
            actions.push(Action::Change(change));
        }
        if let Some(how) = arrange {
            actions.extend(self.arrange(document, how));
        }
    }

    /// Upstream's menu of node types, searched by name.
    fn adding_menu(&mut self, ui: &egui::Ui, area: Rect, origin: Pos2, actions: &mut Vec<Action>) {
        let Some((at, search)) = &mut self.adding else {
            return;
        };
        let at = *at;
        let screen = origin + at.to_vec2() * self.zoom;
        let mut added = None;
        let mut close = false;
        let inner = egui::Area::new(egui::Id::unique("add node"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .fixed_pos(screen)
            .constrain_to(area)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style())
                    .fill(theme::window())
                    .show(ui, |ui| {
                        ui.set_width(220.0);
                        let field = ui.add(
                            egui::TextEdit::singleline(search)
                                .hint_text(icons::with(icons::SEARCH, "Search"))
                                .desired_width(f32::INFINITY),
                        );
                        field.request_focus();
                        let wanted = search.to_lowercase();
                        let mut types: Vec<_> = registry()
                            .iter()
                            .filter(|t| {
                                wanted.is_empty() || t.name.to_lowercase().contains(&wanted)
                            })
                            .collect();
                        types.sort_by(|a, b| (&a.category, &a.name).cmp(&(&b.category, &b.name)));
                        let enter = ui.input(|i| i.key_pressed(Key::Enter));
                        if enter && let Some(first) = types.first() {
                            added = Some(first.name.clone());
                        }
                        if ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                        egui::ScrollArea::vertical()
                            .max_height(360.0)
                            .show(ui, |ui| {
                                theme::flat(ui);
                                let mut category = None;
                                for node_type in types {
                                    if category != Some(&node_type.category) {
                                        category = Some(&node_type.category);
                                        ui.label(
                                            egui::RichText::new(node_type.category.as_str())
                                                .small()
                                                .color(theme::weak()),
                                        );
                                    }
                                    let button = egui::Button::new(node_type.name.as_str())
                                        .min_size(vec2(ui.available_width(), 0.0));
                                    if ui.add(button).clicked() {
                                        added = Some(node_type.name.clone());
                                    }
                                }
                            });
                    });
            });
        let outside = ui.input(|i| i.pointer.any_pressed())
            && !inner.response.contains_pointer()
            && !inner
                .response
                .rect
                .contains(ui.input(|i| i.pointer.interact_pos()).unwrap_or_default());
        if let Some(node_type) = added {
            actions.push(Action::Change(Change::Add {
                node_type,
                position: [at.x.round() as i64, at.y.round() as i64],
            }));
            close = true;
        }
        if close || outside {
            self.adding = None;
        }
    }

    /// A pin near a point on the screen: one an edge can start from, or one
    /// it can end at.
    fn pin_at(
        &self,
        document: &Document,
        at: Pos2,
        origin: Pos2,
        leaving: bool,
    ) -> Option<(usize, Anchor)> {
        if self.zoom <= 0.2 {
            return None;
        }
        let screen = |p: Pos2| origin + p.to_vec2() * self.zoom;
        let reach = REACH.max(4.0 * self.zoom);
        for (n, node) in document.nodes.iter().enumerate().rev() {
            let outputs = (0..node.outputs.len()).map(Anchor::Output);
            let inputs = (0..node.inputs.len()).map(Anchor::Input);
            let pins: Vec<(Anchor, bool)> = if leaving {
                outputs
                    .map(|a| (a, true))
                    .chain(inputs.map(|a| (a, true)))
                    .collect()
            } else {
                inputs.map(|a| (a, false)).collect()
            };
            for (pin, side) in pins {
                if screen(anchor(node, pin, side)).distance(at) <= reach {
                    return Some((n, pin));
                }
            }
        }
        None
    }

    /// The edge near a point on the screen.
    fn edge_at(&self, document: &Document, at: Pos2, origin: Pos2) -> Option<usize> {
        let screen = |p: Pos2| origin + p.to_vec2() * self.zoom;
        let mut best = None;
        for (i, edge) in document.edges.iter().enumerate() {
            let a = screen(anchor(&document.nodes[edge.from.0], edge.from.1, true));
            let b = screen(anchor(&document.nodes[edge.to.0], edge.to.1, false));
            let points = self.curve_points(a, b);
            if !Rect::from_points(&points).expand(REACH).contains(at) {
                continue;
            }
            let curve = CubicBezierShape::from_points_stroke(
                points,
                false,
                Color32::TRANSPARENT,
                Stroke::NONE,
            );
            let line = curve.flatten(Some(0.5));
            let distance = line
                .windows(2)
                .map(|w| distance_to_segment(at, w[0], w[1]))
                .fold(f32::INFINITY, f32::min);
            if distance <= REACH && best.is_none_or(|(_, d)| distance < d) {
                best = Some((i, distance));
            }
        }
        best.map(|(i, _)| i)
    }

    /// The edges that a line on the screen crosses.
    fn edges_across(&self, document: &Document, line: [Pos2; 2], origin: Pos2) -> Vec<usize> {
        let screen = |p: Pos2| origin + p.to_vec2() * self.zoom;
        let crosses = |edge: &crate::model::Edge| {
            let a = screen(anchor(&document.nodes[edge.from.0], edge.from.1, true));
            let b = screen(anchor(&document.nodes[edge.to.0], edge.to.1, false));
            let points = self.curve_points(a, b);
            let curve = CubicBezierShape::from_points_stroke(
                points,
                false,
                Color32::TRANSPARENT,
                Stroke::NONE,
            );
            let flat = curve.flatten(Some(0.5));
            flat.windows(2).any(|w| cross(line, [w[0], w[1]]))
        };
        let edges = document.edges.iter().enumerate();
        edges.filter(|(_, e)| crosses(e)).map(|(i, _)| i).collect()
    }

    fn curve_points(&self, a: Pos2, b: Pos2) -> [Pos2; 4] {
        let reach = vec2(((b.x - a.x) * 0.5).abs().max(30.0 * self.zoom), 0.0);
        [a, a + reach, b - reach, b]
    }

    fn curve(
        &self,
        painter: &egui::Painter,
        area: Rect,
        a: Pos2,
        b: Pos2,
        color: Color32,
        dashed: bool,
    ) {
        let points = self.curve_points(a, b);
        if !area.intersects(Rect::from_points(&points)) {
            return;
        }
        let zoom = self.zoom;
        let stroke = Stroke::new((1.3 * zoom).max(1.0), color);
        let curve =
            CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke);
        // Dashed where the value comes from another input, as upstream.
        if dashed && zoom > 0.25 {
            let line = curve.flatten(Some(0.5));
            painter.extend(egui::Shape::dashed_line(
                &line,
                stroke,
                6.0 * zoom,
                4.0 * zoom,
            ));
        } else {
            painter.add(curve);
        }
    }

    /// The line under the header: a part for each chunk in its status colour.
    fn stripe(&self, painter: &egui::Painter, node: &GraphNode, header: Rect, zoom: f32) {
        let chunks = match &node.status.chunks[..] {
            [] => std::slice::from_ref(&node.status.status),
            chunks => chunks,
        };
        let width = header.width() / chunks.len() as f32;
        for (i, &chunk) in chunks.iter().enumerate() {
            let color = theme::status_color(chunk).unwrap_or(theme::border());
            let part = Rect::from_min_size(
                header.left_bottom() + vec2(width * i as f32, 0.0),
                vec2(width, STRIPE * zoom),
            );
            painter.rect_filled(part, 0.0, color);
        }
    }

    fn pins(
        &self,
        painter: &egui::Painter,
        node: &GraphNode,
        screen: impl Fn(Pos2) -> Pos2,
        font: FontId,
        readable: bool,
    ) {
        let zoom = self.zoom;
        if zoom <= 0.2 {
            return;
        }
        let ring = Stroke::new(1.2 * zoom, theme::text());
        let outputs = node
            .outputs
            .iter()
            .enumerate()
            .map(|(i, p)| (Anchor::Output(i), p));
        let inputs = node
            .inputs
            .iter()
            .enumerate()
            .map(|(i, p)| (Anchor::Input(i), p));
        for (at, pin) in outputs.chain(inputs) {
            let leaving = matches!(at, Anchor::Output(_));
            let point = screen(anchor(node, at, leaving));
            painter.circle(point, 3.0 * zoom, theme::base(), ring);
            if readable {
                let (align, dx) = if leaving {
                    (Align2::RIGHT_CENTER, -8.0)
                } else {
                    (Align2::LEFT_CENTER, 8.0)
                };
                painter.text(
                    point + vec2(dx * zoom, 0.0),
                    align,
                    &pin.label,
                    font.clone(),
                    theme::text(),
                );
            }
        }
    }

    fn show(&mut self, fit: Fit, document: &Document, size: Vec2) {
        let bounds = document
            .nodes
            .iter()
            .fold(Rect::NOTHING, |all, node| all.union(rect(node)));
        if !bounds.is_positive() {
            return;
        }
        let fitted = (size.x / bounds.width()).min(size.y / bounds.height()) * 0.95;
        // A long pipeline fitted whole cannot be read.
        let least = match fit {
            Fit::All => 0.05,
            Fit::Start => 0.6,
        };
        self.zoom = fitted.clamp(least, 1.3);
        self.pan = size / 2.0 - bounds.center().to_vec2() * self.zoom;
        if bounds.width() * self.zoom > size.x {
            self.pan.x = 24.0 - bounds.min.x * self.zoom;
        }
    }
}

/// Upstream's "Disconnect Node(s)": the edges between the nodes and others.
fn disconnect_nodes(document: &Document, names: &[String]) -> Change {
    let inside = |i: usize| names.contains(&document.nodes[i].name);
    let mut links = Vec::new();
    for (node, _) in document.project.nodes() {
        for (path, source) in document.project.links(node) {
            let from = source.split_once('.').map_or(source.as_str(), |(n, _)| n);
            let (Some(a), Some(b)) = (document.find(from), document.find(node)) else {
                continue;
            };
            if inside(a) != inside(b) {
                links.push((node.clone(), path));
            }
        }
    }
    Change::Disconnects(links)
}

/// Ways to place several nodes.
#[derive(Clone, Copy)]
enum Arrange {
    Layout,
    Row,
    Column,
}

/// The nodes whose label or name has a text in it, by label.
fn found(document: &Document, text: &str) -> Vec<usize> {
    let wanted = text.trim().to_lowercase();
    let nodes = document.nodes.iter().enumerate();
    let mut found: Vec<(String, usize)> = nodes
        .filter(|(_, n)| {
            !wanted.is_empty()
                && [&n.label, &n.name].map(|t| t.to_lowercase().contains(&wanted)) != [false; 2]
        })
        .map(|(i, n)| (n.label.to_lowercase(), i))
        .collect();
    found.sort();
    found.into_iter().map(|(_, i)| i).collect()
}

/// Takes what was pasted in this frame.
fn pasted(ui: &egui::Ui) -> Option<String> {
    ui.input_mut(|i| {
        let at = (i.events.iter()).position(|e| matches!(e, egui::Event::Paste(_)))?;
        match i.events.remove(at) {
            egui::Event::Paste(text) => Some(text),
            _ => None,
        }
    })
}

fn paste(text: String, at: Pos2) -> Action {
    Action::Change(Change::Paste {
        text,
        position: [at.x, at.y].map(|v| f64::from(v.round())),
    })
}

/// Whether two segments cross.
fn cross([a, b]: [Pos2; 2], [c, d]: [Pos2; 2]) -> bool {
    let side = |p: Pos2, q: Pos2, r: Pos2| (q - p).x * (r - p).y - (q - p).y * (r - p).x;
    (side(a, b, c) > 0.0) != (side(a, b, d) > 0.0) && (side(c, d, a) > 0.0) != (side(c, d, b) > 0.0)
}

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 {
        ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + ab * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Event;
    use meshroom_core::Project;

    /// The editor without a window, given what a mouse and a keyboard would.
    struct Hands {
        ctx: egui::Context,
        canvas: Canvas,
        document: Document,
        selected: Option<usize>,
        modifiers: Modifiers,
        time: f64,
        commands: Vec<egui::ViewportCommand>,
    }

    const PAN: Vec2 = vec2(50.0, 50.0);

    impl Hands {
        fn new() -> Self {
            let project = Project::parse(
                r#"{"graph": {
                    "SfMTransform_1": {"nodeType": "SfMTransform", "position": [0, 0]},
                    "SfMTransform_2": {"nodeType": "SfMTransform", "position": [300, 0],
                                       "inputs": {"input": "{SfMTransform_1.output}"}},
                    "SfMTransform_3": {"nodeType": "SfMTransform", "position": [600, 0],
                                       "inputs": {"input": "{SfMTransform_2.output}"},
                                       "internalInputs": {"label": "The last"}}
                }}"#,
            )
            .unwrap();
            let mut hands = Self {
                ctx: egui::Context::default(),
                canvas: Canvas {
                    fit: None,
                    pan: PAN,
                    ..Canvas::default()
                },
                document: Document::empty().with(project),
                selected: None,
                modifiers: Modifiers::NONE,
                time: 0.0,
                commands: Vec::new(),
            };
            hands.give(vec![]);
            hands.give(vec![]);
            hands
        }

        fn give(&mut self, mut events: Vec<Event>) -> Vec<Action> {
            events.insert(0, Event::ModifiersChanged(self.modifiers));
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))),
                time: Some(self.time),
                events,
                ..egui::RawInput::default()
            };
            let mut actions = Vec::new();
            let output = self.ctx.clone().run_ui(input, |ui| {
                let shown = self.canvas.ui(ui, &self.document, None, &mut self.selected);
                actions.extend(shown);
            });
            for view in output.viewport_output.into_values() {
                self.commands.extend(view.commands);
            }
            actions
        }

        /// Makes the changes asked for, as the application does.
        fn apply(&mut self, actions: Vec<Action>) {
            for action in actions {
                if let Action::Change(change) = action {
                    let mut project = self.document.project.clone();
                    let made = change.apply(&mut project, &self.document.context());
                    self.document = self.document.with(project);
                    let made = made.unwrap();
                    self.selected = made.last().and_then(|n| self.document.find(n));
                    self.canvas.select_only(made);
                }
            }
        }

        fn button(&self, pos: Pos2, button: PointerButton, pressed: bool) -> Event {
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: self.modifiers,
            }
        }

        fn click(&mut self, at: Pos2, button: PointerButton) -> Vec<Action> {
            self.time += 1.0; // No double click.
            let mut actions = self.give(vec![Event::PointerMoved(at)]);
            actions.extend(self.give(vec![self.button(at, button, true)]));
            actions.extend(self.give(vec![self.button(at, button, false)]));
            actions
        }

        fn drag(&mut self, from: Pos2, to: Pos2) -> Vec<Action> {
            let left = PointerButton::Primary;
            let mut actions = self.give(vec![Event::PointerMoved(from)]);
            actions.extend(self.give(vec![self.button(from, left, true)]));
            for part in [0.3, 0.6, 1.0] {
                actions.extend(self.give(vec![Event::PointerMoved(from + (to - from) * part)]));
            }
            actions.extend(self.give(vec![self.button(to, left, false)]));
            actions
        }

        fn key(&mut self, key: Key) -> Vec<Action> {
            let event = |pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: self.modifiers,
            };
            let (down, up) = (event(true), event(false));
            let mut actions = self.give(vec![down]);
            actions.extend(self.give(vec![up]));
            actions
        }

        /// The middle of a node's header.
        fn node(&self, name: &str) -> Pos2 {
            let node = &self.document.nodes[self.document.find(name).unwrap()];
            pos2(node.position[0] + 80.0, node.position[1] + 10.0) + PAN
        }
    }

    const LEFT: PointerButton = PointerButton::Primary;

    #[test]
    fn copy_cut_and_paste() {
        let mut hands = Hands::new();
        // Nothing in the graph has been clicked: the keys are not for it.
        assert!(hands.give(vec![Event::Copy]).is_empty());
        hands.click(hands.node("SfMTransform_2"), LEFT);
        hands.modifiers = Modifiers::SHIFT;
        hands.click(hands.node("SfMTransform_3"), LEFT);
        hands.modifiers = Modifiers::NONE;
        let copied = hands.give(vec![Event::Copy]);
        let [Action::Copy(names)] = &copied[..] else {
            panic!("no copy");
        };
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(names, ["SfMTransform_2", "SfMTransform_3"]);
        let project = &hands.document.project;
        let text = project.copy_text(registry(), &hands.document.context(), &names);

        hands.give(vec![Event::PointerMoved(pos2(450.0, 450.0))]);
        let pasted = hands.give(vec![Event::Paste(text.clone())]);
        assert_eq!(pasted.len(), 1);
        hands.apply(pasted);
        // The middle of the two is at the pointer, and they are selected.
        assert_eq!(hands.canvas.selection, ["SfMTransform_4", "SfMTransform_5"]);
        assert_eq!(
            hands.document.project.position("SfMTransform_4"),
            [250, 400]
        );
        assert_eq!(
            hands.document.project.position("SfMTransform_5"),
            [550, 400]
        );
        let links = hands.document.project.links("SfMTransform_5");
        assert_eq!(links, [("input".into(), "SfMTransform_4.output".into())]);
        assert!(hands.document.project.links("SfMTransform_4").is_empty());

        let cut = hands.give(vec![Event::Cut]);
        assert!(matches!(&cut[..], [Action::Cut(names)] if names.len() == 2));

        // Typing into the search, neither goes to the graph.
        hands.canvas.search();
        hands.give(vec![]);
        assert!(hands.give(vec![Event::Paste("last".into())]).is_empty());
        assert!(hands.give(vec![Event::Cut]).is_empty());
    }

    #[test]
    fn the_menu_pastes_where_it_was_opened() {
        let mut hands = Hands::new();
        hands.click(hands.node("SfMTransform_1"), PointerButton::Secondary);
        assert_eq!(hands.canvas.selection, ["SfMTransform_1"]);
        assert_eq!(hands.canvas.clicked, pos2(80.0, 10.0));
        // What its entry does.
        hands.canvas.pasting = Some((hands.canvas.clicked, hands.time));
        let text = r#"{"SfMMerge_1": {"nodeType": "SfMMerge"}}"#;
        let actions = hands.give(vec![Event::Paste(text.into())]);
        hands.apply(actions);
        assert_eq!(hands.document.project.position("SfMMerge_1"), [80, 10]);
        // An empty clipboard answers nothing: later pastes are not taken for it.
        hands.canvas.pasting = Some((Pos2::ZERO, hands.time));
        hands.time += 2.0;
        hands.give(vec![]);
        assert!(hands.canvas.pasting.is_none());
    }

    #[test]
    fn alt_selects_what_follows() {
        let mut hands = Hands::new();
        hands.modifiers = Modifiers::ALT;
        assert!(hands.click(hands.node("SfMTransform_2"), LEFT).is_empty());
        assert_eq!(hands.canvas.selection, ["SfMTransform_3", "SfMTransform_2"]);
        assert_eq!(hands.selected, hands.document.find("SfMTransform_2"));
        // Dragging with Alt still moves the view.
        hands.drag(pos2(500.0, 500.0), pos2(530.0, 520.0));
        assert_ne!(hands.canvas.pan, PAN);
        assert_eq!(hands.canvas.selection.len(), 2);
    }

    #[test]
    fn a_line_cuts_edges() {
        let mut hands = Hands::new();
        hands.modifiers = Modifiers::ALT | Modifiers::COMMAND;
        // Between the first two nodes only.
        let actions = hands.drag(pos2(280.0, 60.0), pos2(285.0, 300.0));
        assert_eq!(hands.canvas.pan, PAN);
        assert_eq!(actions.len(), 1);
        hands.apply(actions);
        let project = &hands.document.project;
        assert!(project.links("SfMTransform_2").is_empty());
        assert_eq!(project.links("SfMTransform_3").len(), 1);
        // Where no edge is.
        let nothing = hands.drag(pos2(100.0, 500.0), pos2(300.0, 500.0));
        assert!(nothing.is_empty());

        // Alt and a click on one takes it away as well.
        hands.modifiers = Modifiers::ALT;
        let edge = &hands.document.edges[0];
        let nodes = &hands.document.nodes;
        let from = anchor(&nodes[edge.from.0], edge.from.1, true);
        let to = anchor(&nodes[edge.to.0], edge.to.1, false);
        let actions = hands.click(from + (to - from) / 2.0 + PAN, LEFT);
        hands.apply(actions);
        assert!(hands.document.edges.is_empty());
    }

    #[test]
    fn search_goes_from_one_to_the_next() {
        let mut hands = Hands::new();
        assert_eq!(found(&hands.document, "sfmtrans").len(), 3);
        assert_eq!(found(&hands.document, " LAST ").len(), 1);
        assert!(found(&hands.document, "").is_empty());
        hands.canvas.search();
        hands.give(vec![]);
        hands.give(vec![Event::Text("transform".into())]);
        assert_eq!(hands.canvas.search.text, "transform");
        let mut seen = Vec::new();
        for _ in 0..4 {
            hands.key(Key::Enter);
            seen.push(hands.canvas.selection.clone().concat());
            // In the middle of the view.
            let node = &hands.document.nodes[hands.selected.unwrap()];
            let middle = rect(node).center().to_vec2() * hands.canvas.zoom + hands.canvas.pan;
            assert!((middle - vec2(500.0, 350.0)).length() < 20.0, "{middle:?}");
        }
        assert_eq!(seen[0], seen[3]);
        assert_ne!(seen[0], seen[1]);
        hands.modifiers = Modifiers::SHIFT;
        hands.key(Key::Enter);
        assert_eq!(hands.canvas.selection.concat(), seen[2]);
    }

    #[test]
    fn nodes_are_arranged() {
        let mut hands = Hands::new();
        hands.modifiers = Modifiers::ALT;
        hands.click(hands.node("SfMTransform_1"), LEFT);
        hands.modifiers = Modifiers::SHIFT;
        let actions = hands.key(Key::V);
        assert!(
            matches!(&actions[..], [Action::Change(c)] if c.label() == "Align nodes vertically")
        );
        hands.apply(actions);
        let nodes = &hands.document.nodes;
        for (i, a) in nodes.iter().enumerate() {
            assert_eq!(a.position[0], 300.0);
            assert!(nodes[i + 1..].iter().all(|b| !rect(a).intersects(rect(b))));
        }
        hands.modifiers = Modifiers::NONE;
        assert!(hands.key(Key::H).is_empty());
    }
}
