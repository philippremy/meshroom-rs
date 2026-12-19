//! Upstream's shape viewer, read only: the shapes of the selected node, from
//! its shape attributes and its shape files, drawn over the image.

use eframe::egui::{self, Align2, Color32, FontId, Stroke, Vec2, vec2};
use meshroom_core::evaluate::{Attribute, Data};
use serde_json::{Map, Value};

use crate::{
    model::Document,
    overlay::{Batch, Placement},
};

/// Upstream's colour for a shape without one.
const DEFAULT_COLOR: Color32 = Color32::from_rgb(0x33, 0x66, 0xcc);
const SURVEY_ERROR_COLOR: Color32 = Color32::from_rgb(0xb9, 0x4d, 0x0e);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Point,
    Line,
    Circle,
    Rectangle,
    Text,
    SurveyPoint,
}

impl Kind {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Point2d" => Self::Point,
            "Line2d" => Self::Line,
            "Circle" => Self::Circle,
            "Rectangle" => Self::Rectangle,
            "Text" => Self::Text,
            "SurveyPoint" => Self::SurveyPoint,
            _ => return None,
        })
    }

    /// The kind of a shape attribute, from what its geometry holds: the node
    /// descriptions keep no class names.
    fn of_geometry(names: &[&str]) -> Option<Self> {
        let has = |n: &str| names.contains(&n);
        Some(if has("X") && has("x") {
            Self::SurveyPoint
        } else if has("center") && has("radius") {
            Self::Circle
        } else if has("center") && has("size") {
            Self::Rectangle
        } else if has("a") && has("b") {
            Self::Line
        } else if has("x") && has("y") {
            Self::Point
        } else {
            return None;
        })
    }
}

/// One shape as seen in one view.
#[derive(Clone, Debug)]
pub struct Shape {
    pub kind: Kind,
    /// Its colours and sizes: `color`, `strokeColor`, `fillColor`,
    /// `strokeWidth`, `fontSize`.
    pub properties: Map<String, Value>,
    pub observation: Map<String, Value>,
}

/// Whether a node has shapes to show: upstream's `hasDisplayableShape`.
pub fn has_shapes(document: &Document, node: usize) -> bool {
    let attributes = document.inputs(node).iter().chain(document.outputs(node));
    attributes
        .into_iter()
        .any(|a| a.desc.semantic == "shapeFile" || shape_parts(a).is_some() || is_shape_list(a))
}

/// The shapes of a node in a view.
pub fn of_node(document: &Document, node: usize, view: i64) -> Vec<Shape> {
    let key = view.to_string();
    let mut shapes = Vec::new();
    for attribute in document.inputs(node).iter().chain(document.outputs(node)) {
        if attribute.desc.semantic == "shapeFile" {
            if let Some(path) = attribute.value().as_str().filter(|p| !p.is_empty()) {
                shapes.extend(from_file(std::path::Path::new(path), &key));
            }
            continue;
        }
        match &attribute.data {
            Data::List(items) if is_shape_list(attribute) => {
                shapes.extend(items.iter().filter_map(|item| from_attribute(item, &key)));
            }
            _ => shapes.extend(from_attribute(attribute, &key)),
        }
    }
    shapes
}

/// The colour, name and geometry of a shape attribute.
fn shape_parts<'a>(attribute: &'a Attribute) -> Option<(&'a [Attribute<'a>], Kind)> {
    let Data::Group(items) = &attribute.data else {
        return None;
    };
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    if !(names.contains(&"userName") && names.contains(&"userColor")) {
        return None;
    }
    let geometry = items.iter().find(|i| i.name == "geometry")?;
    let Data::Group(parts) = &geometry.data else {
        return None;
    };
    let part_names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
    Some((parts, Kind::of_geometry(&part_names)?))
}

fn is_shape_list(attribute: &Attribute) -> bool {
    match &attribute.data {
        Data::List(items) => items.first().is_some_and(|i| shape_parts(i).is_some()),
        Data::Value(_) | Data::Group(_) => attribute
            .desc
            .element_desc
            .as_ref()
            .is_some_and(|e| e.items.iter().any(|i| i.name == "geometry")),
    }
}

fn from_attribute(attribute: &Attribute, key: &str) -> Option<Shape> {
    let (parts, kind) = shape_parts(attribute)?;
    let value = attribute.value();
    let mut properties = Map::new();
    if let Some(color) = value.get("userColor").filter(|c| c.as_str() != Some("")) {
        properties.insert("color".into(), color.clone());
    }
    let observation = if kind == Kind::SurveyPoint {
        // Upstream's partial observation: each part at the key, or its default.
        let mut observation = Map::new();
        for part in parts {
            let value = match part.desc.keyable {
                true => part
                    .value()
                    .get(key)
                    .cloned()
                    .or_else(|| part.desc.value.clone()),
                false => Some(part.value()),
            };
            observation.insert(part.name.clone(), value.unwrap_or(Value::Null));
        }
        observation
    } else {
        observe(parts, key)?
    };
    Some(Shape {
        kind,
        properties,
        observation,
    })
}

/// Upstream's `getObservation`: every part at the key, or none if one is
/// missing there.
fn observe(parts: &[Attribute], key: &str) -> Option<Map<String, Value>> {
    let mut observation = Map::new();
    for part in parts {
        let value = match &part.data {
            Data::Group(children) => Value::Object(observe(children, key)?),
            _ if part.desc.keyable => part.value().get(key)?.clone(),
            _ => part.value(),
        };
        observation.insert(part.name.clone(), value);
    }
    Some(observation)
}

/// The shapes of a shape file in a view: an array, or an object with a
/// `shapes` array.
fn from_file(path: &std::path::Path, key: &str) -> Vec<Shape> {
    let Ok(text) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(data) = serde_json::from_slice::<Value>(&text) else {
        tracing::warn!("{}: not a shape file", path.display());
        return Vec::new();
    };
    let list = match &data {
        Value::Array(list) => list,
        Value::Object(object) => match object.get("shapes") {
            Some(Value::Array(list)) => list,
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    list.iter()
        .filter_map(|item| {
            let kind = Kind::from_name(item.get("type")?.as_str()?)?;
            let properties = item
                .get("properties")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let observations = item.get("observations").and_then(Value::as_object);
            let observation = match observations.filter(|o| !o.is_empty()) {
                Some(observations) => observations.get(key)?.as_object()?.clone(),
                None => properties.clone(),
            };
            Some(Shape {
                kind,
                properties,
                observation,
            })
        })
        .collect()
}

/// A number, also from a string, as upstream's `convertNumericStrings`.
fn number(value: Option<&Value>) -> Option<f32> {
    match value? {
        Value::Number(n) => n.as_f64().map(|n| n as f32),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn point(value: Option<&Value>) -> Option<Vec2> {
    let value = value?;
    Some(vec2(number(value.get("x"))?, number(value.get("y"))?))
}

/// A colour as Qt reads one: `#rgb`, `#rrggbb`, `#aarrggbb` or a few names.
fn color(value: Option<&Value>) -> Option<Color32> {
    let text = value?.as_str()?.trim();
    let hex = |s: &str| u8::from_str_radix(s, 16).ok();
    if let Some(digits) = text.strip_prefix('#') {
        return match digits.len() {
            3 => {
                let c: Vec<u8> = digits
                    .chars()
                    .map(|c| hex(&c.to_string()).map(|v| v * 17))
                    .collect::<Option<_>>()?;
                Some(Color32::from_rgb(c[0], c[1], c[2]))
            }
            6 => Some(Color32::from_rgb(
                hex(&digits[0..2])?,
                hex(&digits[2..4])?,
                hex(&digits[4..6])?,
            )),
            8 => Some(Color32::from_rgba_unmultiplied(
                hex(&digits[2..4])?,
                hex(&digits[4..6])?,
                hex(&digits[6..8])?,
                hex(&digits[0..2])?,
            )),
            _ => None,
        };
    }
    Some(match text.to_ascii_lowercase().as_str() {
        "red" => Color32::from_rgb(255, 0, 0),
        "green" => Color32::from_rgb(0, 128, 0),
        "blue" => Color32::from_rgb(0, 0, 255),
        "yellow" => Color32::from_rgb(255, 255, 0),
        "orange" => Color32::from_rgb(255, 165, 0),
        "cyan" => Color32::from_rgb(0, 255, 255),
        "magenta" => Color32::from_rgb(255, 0, 255),
        "white" => Color32::WHITE,
        "black" => Color32::BLACK,
        "transparent" => Color32::TRANSPARENT,
        _ => return None,
    })
}

/// Draws the shapes as upstream's layers: sizes of lines, points and text in
/// screen points, those of the shapes in pixels of the image.
pub fn paint(painter: &egui::Painter, shapes: &[Shape], place: &Placement) {
    let mut batch = Batch::default();
    let mut texts = Vec::new();
    for shape in shapes {
        let p = &shape.properties;
        let o = &shape.observation;
        let stroke_color = color(p.get("strokeColor"))
            .or_else(|| color(p.get("color")))
            .unwrap_or(DEFAULT_COLOR);
        let width = number(p.get("strokeWidth")).unwrap_or(2.0).max(0.05);
        let screen = |v: Vec2| place.screen(v.x, v.y);
        match shape.kind {
            Kind::Point => {
                if let Some(at) = point(Some(&Value::Object(o.clone()))) {
                    cross(&mut batch, screen(at), 12.0, width, stroke_color);
                }
            }
            Kind::SurveyPoint => {
                if o.get("picked2d") != Some(&Value::Bool(true)) {
                    continue;
                }
                let Some(at) = point(Some(&Value::Object(o.clone()))) else {
                    continue;
                };
                cross(&mut batch, screen(at), 12.0, width, stroke_color);
                let estimated = match (number(o.get("ex")), number(o.get("ey"))) {
                    (Some(x), Some(y)) if x.is_finite() && y.is_finite() => vec2(x, y),
                    _ => at,
                };
                batch.line(screen(at), screen(estimated), width, SURVEY_ERROR_COLOR);
            }
            Kind::Line => {
                let (Some(a), Some(b)) = (point(o.get("a")), point(o.get("b"))) else {
                    continue;
                };
                batch.line(screen(a), screen(b), width, stroke_color);
                // The arrow at its middle that shows its direction.
                let center = (a + b) / 2.0;
                let length = (b - a).length().max(1.0) * 0.1;
                let angle = (b.y - a.y).atan2(b.x - a.x);
                for turn in [-std::f32::consts::FRAC_PI_4, std::f32::consts::FRAC_PI_4] {
                    let wing = center - vec2((angle + turn).cos(), (angle + turn).sin()) * length;
                    batch.line(screen(wing), screen(center), width, stroke_color);
                }
            }
            Kind::Circle => {
                let (Some(center), Some(radius)) =
                    (point(o.get("center")), number(o.get("radius")))
                else {
                    continue;
                };
                let radius = radius.max(1.0);
                if let Some(fill) = color(p.get("fillColor")) {
                    painter.circle_filled(screen(center), radius * place.zoom, fill);
                }
                painter.circle_stroke(
                    screen(center),
                    radius * place.zoom,
                    Stroke::new(width, stroke_color),
                );
                for (from, to) in [
                    (vec2(-10.0, 0.0), vec2(10.0, 0.0)),
                    (vec2(0.0, -10.0), vec2(0.0, 10.0)),
                ] {
                    batch.line(
                        screen(center + from),
                        screen(center + to),
                        width,
                        stroke_color,
                    );
                }
            }
            Kind::Rectangle => {
                let size = o.get("size");
                let (Some(center), Some(w), Some(h)) = (
                    point(o.get("center")),
                    number(size.and_then(|s| s.get("width"))),
                    number(size.and_then(|s| s.get("height"))),
                ) else {
                    continue;
                };
                let half = vec2(w.abs().max(1.0), h.abs().max(1.0)) / 2.0;
                let corners = [
                    center + vec2(-half.x, -half.y),
                    center + vec2(half.x, -half.y),
                    center + vec2(half.x, half.y),
                    center + vec2(-half.x, half.y),
                ]
                .map(screen);
                if let Some(fill) = color(p.get("fillColor")) {
                    batch.triangle([corners[0], corners[1], corners[2]], fill);
                    batch.triangle([corners[2], corners[3], corners[0]], fill);
                }
                for i in 0..4 {
                    batch.line(corners[i], corners[(i + 1) % 4], width, stroke_color);
                }
            }
            Kind::Text => {
                let Some(center) = point(o.get("center")) else {
                    continue;
                };
                let content = o
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("Undefined")
                    .to_owned();
                let size = number(p.get("fontSize")).unwrap_or(10.0).max(1.0);
                let text_color = color(p.get("color")).unwrap_or(DEFAULT_COLOR);
                texts.push((screen(center), content, size, text_color));
            }
        }
    }
    painter.add(egui::Shape::mesh(batch.mesh));
    for (at, content, size, text_color) in texts {
        painter.text(
            at,
            Align2::CENTER_CENTER,
            content,
            FontId::proportional(size),
            text_color,
        );
    }
}

/// A cross `size` points from its centre to each end.
fn cross(batch: &mut Batch, at: egui::Pos2, size: f32, width: f32, color: Color32) {
    batch.line(at - vec2(size, 0.0), at + vec2(size, 0.0), width, color);
    batch.line(at - vec2(0.0, size), at + vec2(0.0, size), width, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_files_and_colours() {
        let file = serde_json::json!({"shapes": [
            {"name": "sphere", "type": "Circle", "properties": {"color": "#ff0000"},
             "observations": {"12": {"center": {"x": "10.5", "y": 20}, "radius": 4}}},
            {"name": "label", "type": "Text",
             "properties": {"center": {"x": 1, "y": 2}, "content": "hello"}},
        ]});
        let dir = std::env::current_dir()
            .unwrap()
            .join("../../tmp/meshroom-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shapes.json");
        std::fs::write(&path, file.to_string()).unwrap();
        let in_12 = from_file(&path, "12");
        assert_eq!(in_12.len(), 2);
        assert_eq!(in_12[0].kind, Kind::Circle);
        assert_eq!(
            point(in_12[0].observation.get("center")),
            Some(vec2(10.5, 20.0))
        );
        // Not seen in view 13; a shape without observations is in every view.
        let in_13 = from_file(&path, "13");
        assert_eq!(in_13.len(), 1);
        assert_eq!(in_13[0].kind, Kind::Text);

        let c = |s: &str| color(Some(&Value::String(s.into())));
        assert_eq!(c("#3366cc"), Some(DEFAULT_COLOR));
        assert_eq!(c("#f00"), Some(Color32::from_rgb(255, 0, 0)));
        assert_eq!(c("#80ff0000").map(|c| c.a()), Some(128));
        assert_eq!(c("nonsense"), None);
    }

    #[test]
    fn kinds_from_geometry() {
        assert_eq!(Kind::of_geometry(&["center", "radius"]), Some(Kind::Circle));
        assert_eq!(
            Kind::of_geometry(&["center", "size"]),
            Some(Kind::Rectangle)
        );
        assert_eq!(Kind::of_geometry(&["a", "b"]), Some(Kind::Line));
        assert_eq!(Kind::of_geometry(&["x", "y"]), Some(Kind::Point));
        assert_eq!(
            Kind::of_geometry(&["X", "Y", "Z", "x", "y", "ex", "ey"]),
            Some(Kind::SurveyPoint)
        );
    }
}
