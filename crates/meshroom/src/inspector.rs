//! The node editor's attributes, read only.

use std::collections::HashMap;

use eframe::egui::{self, Id, RichText};
use meshroom_core::{
    Status,
    evaluate::{Attribute, Data},
};
use serde_json::Value;

use crate::{
    model::{Document, GraphNode},
    theme,
};

/// List items shown before asking for more: a project can have thousands of views.
const ITEMS: usize = 100;

#[derive(Default)]
pub struct Inspector {
    advanced: bool,
    /// How many items of a list are shown.
    limits: HashMap<Id, usize>,
    /// A node that a link was followed to.
    follow: Option<String>,
}

impl Inspector {
    /// Draws the node; returns the name of one whose link was clicked.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        selected: Option<usize>,
    ) -> Option<usize> {
        let Some(index) = selected.filter(|&i| i < document.nodes.len()) else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("Select a node to see its details").color(theme::weak()));
            });
            return None;
        };
        let node = &document.nodes[index];
        egui::ScrollArea::vertical()
            .id_salt(&node.name)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.header(ui, node);
                ui.separator();
                self.attributes(ui, node);
            });
        self.follow.take().and_then(|name| document.find(&name))
    }

    fn header(&mut self, ui: &mut egui::Ui, node: &GraphNode) {
        ui.heading(&node.label);
        let version = node.result.as_ref().ok().map(|n| n.desc.version.as_str());
        ui.label(
            RichText::new(match version {
                Some(version) => format!("{} {version}", node.node_type),
                None => node.node_type.clone(),
            })
            .color(theme::weak()),
        );
        ui.horizontal(|ui| {
            let status = node.status.status;
            let color = theme::status_color(status).unwrap_or(theme::weak());
            ui.label(RichText::new(theme::status_name(status)).color(color));
            let chunks = &node.status.chunks;
            if chunks.len() > 1 {
                let done = chunks.iter().filter(|&&c| c == Status::Success).count();
                ui.label(
                    RichText::new(format!("{done} of {} chunks", chunks.len()))
                        .color(theme::weak()),
                );
            }
        });
        if !node.comment.is_empty() {
            ui.label(&node.comment);
        }
        match &node.result {
            Err(error) => {
                ui.colored_label(theme::ERROR, error.to_string());
            }
            Ok(evaluated) => {
                if node
                    .stored_uid
                    .as_ref()
                    .is_some_and(|uid| *uid != evaluated.uid)
                {
                    ui.colored_label(
                        theme::WARNING,
                        "The id in the project file is not the one worked out here.",
                    );
                }
            }
        }
        if let Some(folder) = &node.folder {
            let folder = folder.display().to_string();
            small(ui, "Folder", &folder);
        }
        ui.checkbox(&mut self.advanced, "Advanced attributes");
    }

    fn attributes(&mut self, ui: &mut egui::Ui, node: &GraphNode) {
        let id = Id::unique(("attributes", &node.name));
        let Ok(evaluated) = &node.result else {
            if let Some(raw) = &node.raw {
                egui::CollapsingHeader::new("Inputs as stored")
                    .id_salt(id.with("raw"))
                    .default_open(true)
                    .show(ui, |ui| ui.monospace(clipped(raw, 20_000)));
            }
            return;
        };
        for (title, list, open) in [
            ("Inputs", &evaluated.inputs, true),
            ("Outputs", &evaluated.outputs, true),
        ] {
            egui::CollapsingHeader::new(title)
                .id_salt(id.with(title))
                .default_open(open)
                .show(ui, |ui| {
                    for attribute in list {
                        let used = node.outputs.iter().any(|p| p.name == attribute.name);
                        self.attribute(
                            ui,
                            attribute,
                            &attribute.desc.label,
                            id.with((title, &attribute.name)),
                            used,
                        );
                    }
                });
        }
        egui::CollapsingHeader::new("Command line")
            .id_salt(id.with("command"))
            .show(ui, |ui| match &evaluated.command_lines {
                Ok(lines) => {
                    for line in lines.iter().take(ITEMS) {
                        ui.add(
                            egui::Label::new(RichText::new(clipped(line, 20_000)).monospace())
                                .wrap(),
                        );
                    }
                    if lines.len() > ITEMS {
                        ui.label(format!("and {} more chunks", lines.len() - ITEMS));
                    }
                }
                Err(error) => {
                    ui.label(error.to_string());
                }
            });
        egui::CollapsingHeader::new("Documentation")
            .id_salt(id.with("documentation"))
            .show(ui, |ui| {
                ui.add(egui::Label::new(evaluated.desc.documentation.trim()).wrap());
            });
    }

    fn attribute(
        &mut self,
        ui: &mut egui::Ui,
        attribute: &Attribute,
        label: &str,
        id: Id,
        has_pin: bool,
    ) {
        let desc = attribute.desc;
        // As upstream: what is disabled is hidden unless something hangs on it.
        let shown =
            desc.visible && (attribute.enabled || has_pin) && (self.advanced || !desc.advanced);
        if !shown {
            return;
        }
        let label = if label.is_empty() {
            &attribute.name
        } else {
            label
        };
        if let Some(link) = &attribute.link {
            row(ui, label, &desc.description, |ui| {
                let text = RichText::new(format!("← {}", link.source)).italics();
                let value = clipped(&attribute.value().to_string(), 2000);
                if ui.link(text).on_hover_text(value).clicked() {
                    let node = link.source.split('.').next().unwrap_or_default();
                    self.follow = Some(node.to_owned());
                }
            });
            return;
        }
        match &attribute.data {
            Data::Value(value) => row(ui, label, &desc.description, |ui| show_value(ui, value)),
            Data::List(items) => {
                if items.is_empty() {
                    row(ui, label, &desc.description, |ui| {
                        ui.label(RichText::new("empty").color(theme::weak()));
                    });
                    return;
                }
                egui::CollapsingHeader::new(format!("{label} ({})", items.len()))
                    .id_salt(id)
                    .show(ui, |ui| {
                        let limit = *self.limits.get(&id).unwrap_or(&ITEMS);
                        for (i, item) in items.iter().take(limit).enumerate() {
                            self.attribute(ui, item, &format!("[{i}]"), id.with(i), false);
                        }
                        if items.len() > limit && ui.button("Show more").clicked() {
                            self.limits.insert(id, limit + ITEMS);
                        }
                    });
            }
            Data::Group(items) => {
                egui::CollapsingHeader::new(label)
                    .id_salt(id)
                    .show(ui, |ui| {
                        for item in items {
                            self.attribute(ui, item, &item.desc.label, id.with(&item.name), false);
                        }
                    });
            }
        }
    }
}

/// A label and its value side by side.
fn row(ui: &mut egui::Ui, label: &str, description: &str, value: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let width = (ui.available_width() * 0.42).clamp(90.0, 220.0);
        let height = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(width);
                let response = ui.add(egui::Label::new(label).truncate());
                if !description.is_empty() {
                    response.on_hover_text(description);
                }
            },
        );
        value(ui);
    });
}

fn show_value(ui: &mut egui::Ui, value: &Value) {
    let text = match value {
        Value::Bool(value) => {
            tick(ui, *value);
            return;
        }
        Value::Null => {
            ui.label(RichText::new("set by the computation").color(theme::weak()));
            return;
        }
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(entries) => format!("{} keys", entries.len()),
        Value::Number(number) => number.to_string(),
    };
    let full = match value {
        Value::Object(_) => value.to_string(),
        _ => text.clone(),
    };
    let first = text.lines().next().unwrap_or_default();
    let response = if first.starts_with('/') {
        path(ui, first, egui::TextStyle::Body)
    } else {
        ui.add(egui::Label::new(clipped(first, 500)).truncate())
    };
    if !full.is_empty() {
        response.on_hover_text(clipped(&full, 2000));
    }
}

/// A box like Meshroom's, which cannot be clicked here.
fn tick(ui: &mut egui::Ui, set: bool) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    let stroke = egui::Stroke::new(1.0, theme::border());
    ui.painter()
        .rect(area, 3.0, theme::base(), stroke, egui::StrokeKind::Inside);
    if set {
        let at = |x: f32, y: f32| area.min + egui::vec2(x, y);
        ui.painter().line(
            vec![at(3.0, 7.0), at(6.0, 10.0), at(11.0, 4.0)],
            egui::Stroke::new(1.6, theme::text()),
        );
    }
}

/// A path on one line, cut at its start: the end says what it is.
fn path(ui: &mut egui::Ui, text: &str, style: egui::TextStyle) -> egui::Response {
    let font = style.resolve(ui.style());
    let width = |text: String| {
        let color = theme::text();
        ui.painter()
            .layout_no_wrap(text, font.clone(), color)
            .size()
            .x
    };
    let (available, full) = (ui.available_width(), width(clipped(text, 500)));
    let shown = if full <= available {
        text.to_owned()
    } else {
        let count = text.chars().count().min(500);
        let kept = ((count as f32 * available / full) as usize).saturating_sub(3);
        let skipped = text.chars().count().saturating_sub(kept);
        format!("…{}", text.chars().skip(skipped).collect::<String>())
    };
    ui.add(egui::Label::new(RichText::new(shown).font(font)).truncate())
}

/// A line of small text that is cut short where the panel ends.
fn small(ui: &mut egui::Ui, label: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).small().color(theme::weak()));
        path(ui, text, egui::TextStyle::Small).on_hover_text(text);
    });
}

/// The start of a text too long to lay out in one piece.
fn clipped(text: &str, length: usize) -> String {
    match text.char_indices().nth(length) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}
