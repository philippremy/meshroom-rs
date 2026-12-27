//! Upstream's Documentation tab: what the node type is, its documentation as Markdown, and
//! here also its attributes with their descriptions, which upstream shows only as tooltips.

use eframe::egui::{self, RichText};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use meshroom_core::desc::{Attribute, Kind, MrNodeType, NodeType};

use crate::{model::Document, theme};

#[derive(Default)]
pub struct Docs {
    cache: CommonMarkCache,
    advanced: bool,
}

impl Docs {
    pub fn ui(&mut self, ui: &mut egui::Ui, document: &Document, selected: Option<usize>) {
        let Some(node) = selected.and_then(|i| document.nodes.get(i)) else {
            hint(ui, "Select a node to see its documentation");
            return;
        };
        let Ok(evaluated) = &node.result else {
            hint(ui, &format!("{} is not a known node type", node.node_type));
            return;
        };
        let desc = evaluated.desc;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.heading(&desc.name);
                    ui.label(
                        RichText::new(format!("version {}", desc.version)).color(theme::weak()),
                    );
                });
                ui.add_space(4.0);
                facts(ui, desc, evaluated.size);
                ui.add_space(8.0);
                let text = desc.documentation.trim();
                if text.is_empty() {
                    ui.label(RichText::new("No documentation").color(theme::weak()));
                } else {
                    CommonMarkViewer::new().show(ui, &mut self.cache, text);
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Attributes").strong().size(15.0));
                    theme::check(ui, &mut self.advanced, "Advanced");
                });
                for (title, list) in [("Inputs", &desc.inputs), ("Outputs", &desc.outputs)] {
                    let shown: Vec<_> = list
                        .iter()
                        .filter(|a| a.visible && (self.advanced || !a.advanced))
                        .collect();
                    if shown.is_empty() {
                        continue;
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(title).color(theme::weak()));
                    for attribute in shown {
                        describe(ui, attribute);
                    }
                }
            });
    }
}

/// Upstream's table of the node type: what it is and how it runs.
fn facts(ui: &mut egui::Ui, desc: &NodeType, size: Option<usize>) {
    let program = desc
        .command_line
        .split_whitespace()
        .next()
        .map(|p| p.replace("{nodeType}", &desc.name));
    let runs = match (desc.kind, desc.mr_node_type, program) {
        (_, MrNodeType::Node, _) => "In Meshroom (Python upstream)".to_owned(),
        (Kind::AliceVision, _, Some(program)) => format!("The program {program}"),
        (_, _, Some(program)) => format!("The command {program}"),
        _ => "Nothing".to_owned(),
    };
    let split = match desc.parallelization {
        Some(p) if p.block_size > 0 => match size {
            Some(size) => format!(
                "In chunks of {} items: {} chunks for {size}",
                p.block_size,
                size.div_ceil(p.block_size)
            ),
            None => format!("In chunks of {} items", p.block_size),
        },
        Some(p) if p.static_nb_blocks > 0 => format!("In {} chunks", p.static_nb_blocks),
        _ => "Not split: one chunk".to_owned(),
    };
    let mut rows = vec![
        ("Type", desc.name.clone()),
        ("Version", desc.version.clone()),
        ("Category", desc.category.clone()),
        ("Runs", runs),
        ("Computed", split),
    ];
    if !desc.unsupported.is_empty() {
        rows.push(("Not supported here", desc.unsupported.join(", ")));
    }
    egui::Grid::new("docs facts")
        .num_columns(2)
        .striped(true)
        .spacing(egui::vec2(16.0, 4.0))
        .show(ui, |ui| {
            for (key, value) in rows {
                if value.is_empty() {
                    continue;
                }
                ui.label(RichText::new(key).color(theme::weak()));
                ui.add(egui::Label::new(value).wrap());
                ui.end_row();
            }
        });
}

/// An attribute: its label and name, type and default, and description.
fn describe(ui: &mut egui::Ui, attribute: &Attribute) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&attribute.label).strong());
                ui.label(
                    RichText::new(format!("--{}", attribute.name))
                        .monospace()
                        .color(theme::SELECTED),
                );
                let mut kind = format!("{:?}", attribute.kind);
                if let Some(value) = &attribute.value
                    && let Some(text) = default_text(value)
                {
                    kind += &format!(", default {text}");
                }
                ui.label(RichText::new(kind).small().color(theme::weak()));
                if attribute.advanced {
                    ui.label(RichText::new("advanced").small().color(theme::WARNING));
                }
            });
            let description = attribute.description.trim();
            if !description.is_empty() {
                ui.add(egui::Label::new(description).wrap());
            }
        });
}

/// A default worth showing: short, and not a template filled in per node.
fn default_text(value: &serde_json::Value) -> Option<String> {
    let text = match value {
        serde_json::Value::String(s) if s.contains('{') => return None,
        serde_json::Value::String(s) if s.is_empty() => "\"\"".to_owned(),
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(a) if a.is_empty() => return None,
        other => other.to_string(),
    };
    (text.chars().count() <= 60).then_some(text)
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.centered_and_justified(|ui| {
        ui.label(RichText::new(text).color(theme::weak()));
    });
}
