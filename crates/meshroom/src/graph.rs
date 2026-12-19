//! The graph editor's canvas. It only shows: panning, zooming and selecting.

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2, epaint::CubicBezierShape,
    pos2, vec2,
};

use crate::{
    icons,
    model::{Anchor, Document, GraphNode},
    theme::{self, Tip},
};

/// Upstream's node width, which positions in project files are spaced for.
const WIDTH: f32 = 160.0;
const HEADER: f32 = 24.0;
const STRIPE: f32 = 3.0;
const ROW: f32 = 15.0;

#[derive(Clone, Copy)]
enum Fit {
    /// The whole graph, however small.
    All,
    /// As much of it as can be read, from its start: what a project opens with.
    Start,
}

pub struct Canvas {
    pan: Vec2,
    zoom: f32,
    /// What to bring into view in the next frame.
    fit: Option<Fit>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.0,
            fit: Some(Fit::Start),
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

impl Canvas {
    pub fn fit(&mut self) {
        self.fit = Some(Fit::All);
    }

    /// Draws the graph; returns a node that was double-clicked.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        selected: &mut Option<usize>,
    ) -> Option<usize> {
        let (area, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, theme::window());
        if let Some(fit) = self.fit.take() {
            self.show(fit, document, area.size());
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
                if factor != 1.0 {
                    let zoom = (self.zoom * factor).clamp(0.05, 3.0);
                    let at = pointer - area.min;
                    self.pan = at - (at - self.pan) * (zoom / self.zoom);
                    self.zoom = zoom;
                }
            }
        }
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        let zoom = self.zoom;
        let origin = area.min + self.pan;
        let screen = |p: Pos2| origin + p.to_vec2() * zoom;
        let under = |at: Option<Pos2>| {
            let p = ((at? - origin) / zoom).to_pos2();
            document.nodes.iter().rposition(|n| rect(n).contains(p))
        };
        if response.clicked() {
            *selected = under(response.interact_pointer_pos());
        }
        let opened = if response.double_clicked() {
            under(response.interact_pointer_pos())
        } else {
            None
        };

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

        for edge in &document.edges {
            let from = &document.nodes[edge.from.0];
            let a = screen(anchor(from, edge.from.1, true));
            let b = screen(anchor(&document.nodes[edge.to.0], edge.to.1, false));
            let reach = vec2(((b.x - a.x) * 0.5).abs().max(30.0 * zoom), 0.0);
            let points = [a, a + reach, b - reach, b];
            if !area.intersects(Rect::from_points(&points)) {
                continue;
            }
            let near = *selected == Some(edge.from.0) || *selected == Some(edge.to.0);
            let color = if near { theme::SELECTED } else { theme::text() };
            let stroke = Stroke::new((1.3 * zoom).max(1.0), color);
            let curve =
                CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke);
            // Dashed where the value comes from another input, as upstream.
            if matches!(edge.from.1, Anchor::Input(_)) && zoom > 0.25 {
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

        // Text is rasterised for each size: keep to half points.
        let font = |size: f32| FontId::proportional((size * zoom * 2.0).round() / 2.0);
        let readable = zoom > 0.45;
        for (i, node) in document.nodes.iter().enumerate() {
            let shape = rect(node);
            let body = Rect::from_min_max(screen(shape.min), screen(shape.max));
            if !area.intersects(body.expand(8.0)) {
                continue;
            }
            let chosen = *selected == Some(i);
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
                screen,
                font(10.0),
                readable,
            );
        }

        theme::toolbar(ui, area, false, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(icons::with(icons::FULLSCREEN, "Fit"))
                    .tip("Show the whole graph (F)")
                    .clicked()
                {
                    self.fit();
                }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
            });
        });
        opened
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
