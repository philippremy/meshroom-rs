//! The node editor: a node's attributes, editable as upstream's are. A value
//! linked to another node's, an output, and a node of a type not known here
//! are only shown.

use std::{collections::HashMap, path::PathBuf};

use eframe::egui::{self, Id, RichText};
use meshroom_core::{
    Status,
    desc::Type,
    edit::default_value,
    evaluate::{Attribute, Data},
};
use serde_json::Value;

use crate::{
    dialogs::{self, Dialog},
    history::Change,
    icons,
    model::{Document, GraphNode},
    theme::{self, Tip},
};

/// List items shown before asking for more: a project can have thousands of views.
const ITEMS: usize = 100;
/// Upstream's choices of `nodeDefaultLogLevel`.
const LOG_LEVELS: [&str; 6] = ["fatal", "error", "warning", "info", "debug", "trace"];

/// What the inspector asks of its caller.
#[derive(Default)]
pub struct Response {
    /// A node whose link was followed.
    pub follow: Option<usize>,
    /// Changes, and whether each goes on the one before, as while dragging.
    pub changes: Vec<(Change, bool)>,
}

#[derive(Default)]
pub struct Inspector {
    advanced: bool,
    /// How many items of a list are shown.
    limits: HashMap<Id, usize>,
    /// A node that a link was followed to.
    follow: Option<String>,
    /// The text being typed into a field, which is set when the field is left.
    editing: Option<(Id, String)>,
    /// The file or folder being chosen for a value: its node and path.
    choosing: Option<(String, String, Dialog<PathBuf>)>,
    changes: Vec<(Change, bool)>,
}

/// Where an attribute is: its node, and its path in it.
struct Place<'a> {
    node: &'a str,
    path: String,
    /// Whether it can be changed: an input of a known type, not linked.
    editable: bool,
}

impl Inspector {
    /// Draws the node.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        selected: Option<usize>,
    ) -> Response {
        self.chosen();
        let Some(index) = selected.filter(|&i| i < document.nodes.len()) else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("Select a node to see its details").color(theme::weak()));
            });
            return Response::default();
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
        Response {
            follow: self.follow.take().and_then(|name| document.find(&name)),
            changes: std::mem::take(&mut self.changes),
        }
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
                        "The id in the project file is not the one worked out here: \
                         saving writes the one worked out.",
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
        for (title, list, inputs) in [
            ("Inputs", &evaluated.inputs, true),
            ("Outputs", &evaluated.outputs, false),
        ] {
            egui::CollapsingHeader::new(title)
                .id_salt(id.with(title))
                .default_open(true)
                .show(ui, |ui| {
                    for attribute in list {
                        let used = node.outputs.iter().any(|p| p.name == attribute.name);
                        let place = Place {
                            node: &node.name,
                            path: attribute.name.clone(),
                            editable: inputs,
                        };
                        self.attribute(
                            ui,
                            attribute,
                            &attribute.desc.label,
                            id.with((title, &attribute.name)),
                            used,
                            place,
                        );
                    }
                });
        }
        if !evaluated.desc.command_line.trim().is_empty() {
            self.extra_arguments(ui, node, evaluated, id);
        }
        // Upstream's notes: what the node is called and how it looks.
        egui::CollapsingHeader::new("Notes")
            .id_salt(id.with("notes"))
            .show(ui, |ui| {
                for name in [
                    "label",
                    "color",
                    "comment",
                    "invalidation",
                    "nodeDefaultLogLevel",
                ] {
                    let Some(attribute) = evaluated.internal.iter().find(|a| a.name == name) else {
                        continue;
                    };
                    let place = Place {
                        node: &node.name,
                        path: name.into(),
                        editable: true,
                    };
                    let label = match name {
                        "label" => "Node's Label",
                        "color" => "Color",
                        "comment" => "Comments",
                        "invalidation" => "Invalidation Message",
                        _ => "Default Log Level",
                    };
                    self.attribute(ui, attribute, label, id.with(name), false, place);
                }
            });
    }

    /// Options the node has no attribute for, added to the end of its command lines: a
    /// port addition, which upstream drops when it saves the project.
    fn extra_arguments(
        &mut self,
        ui: &mut egui::Ui,
        node: &GraphNode,
        evaluated: &meshroom_core::Node,
        id: Id,
    ) {
        let current = evaluated.extra_arguments.as_str();
        egui::CollapsingHeader::new("Extra Arguments")
            .id_salt(id.with("extra"))
            .default_open(!current.is_empty())
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "Added to the end of each chunk's command, as typed in a shell, \
                         for options without an attribute. Changing them computes the node \
                         again. Upstream Meshroom drops them when it saves the project.",
                    )
                    .small()
                    .color(theme::weak()),
                );
                if let Some(text) = self.text(ui, id.with("extra text"), current, false) {
                    self.changes.push((
                        Change::ExtraArguments {
                            node: node.name.clone(),
                            text,
                        },
                        false,
                    ));
                }
                for problem in extra_problems(evaluated) {
                    ui.colored_label(theme::WARNING, problem);
                }
            });
    }

    /// Sets the value a file or folder was chosen for, once it is.
    fn chosen(&mut self) {
        let Some(chosen) = self.choosing.as_ref().and_then(|(.., d)| d.poll()) else {
            return;
        };
        let Some((node, path, _)) = self.choosing.take() else {
            return;
        };
        if let Some(file) = chosen {
            let value = Value::from(dialogs::value_of(&file));
            self.changes
                .push((Change::Set { node, path, value }, false));
        }
    }

    fn set(&mut self, place: &Place, value: Value, joins: bool) {
        self.changes.push((
            Change::Set {
                node: place.node.into(),
                path: place.path.clone(),
                value,
            },
            joins,
        ));
    }

    fn attribute(
        &mut self,
        ui: &mut egui::Ui,
        attribute: &Attribute,
        label: &str,
        id: Id,
        has_pin: bool,
        place: Place,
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
            let response = row(ui, label, &desc.description, |ui| {
                let text = RichText::new(format!("← {}", link.source)).italics();
                let value = clipped(&attribute.value().to_string(), 2000);
                if ui.link(text).tip(value).clicked() {
                    let node = link.source.split('.').next().unwrap_or_default();
                    self.follow = Some(node.to_owned());
                }
            });
            if place.editable {
                self.menu(&response, attribute, &place, true);
            }
            return;
        }
        let editable = place.editable && !desc.keyable;
        match &attribute.data {
            Data::Value(value) => {
                let response = row(ui, label, &desc.description, |ui| {
                    if editable {
                        self.editor(ui, attribute, value, id, &place);
                    } else {
                        show_value(ui, value);
                    }
                });
                if editable {
                    self.menu(&response, attribute, &place, false);
                }
            }
            Data::List(items) => {
                let header = egui::CollapsingHeader::new(format!("{label} ({})", items.len()))
                    .id_salt(id)
                    .show(ui, |ui| {
                        let limit = *self.limits.get(&id).unwrap_or(&ITEMS);
                        for (i, item) in items.iter().take(limit).enumerate() {
                            let path = format!("{}[{i}]", place.path);
                            ui.horizontal(|ui| {
                                if editable
                                    && ui
                                        .small_button(icons::CLEAR)
                                        .tip("Remove this item")
                                        .clicked()
                                {
                                    self.changes.push((
                                        Change::RemoveItem {
                                            node: place.node.into(),
                                            path: path.clone(),
                                        },
                                        false,
                                    ));
                                }
                                ui.vertical(|ui| {
                                    let item_place = Place {
                                        node: place.node,
                                        path,
                                        editable,
                                    };
                                    self.attribute(
                                        ui,
                                        item,
                                        &format!("[{i}]"),
                                        id.with(i),
                                        false,
                                        item_place,
                                    );
                                });
                            });
                        }
                        if items.len() > limit && ui.button("Show more").clicked() {
                            self.limits.insert(id, limit + ITEMS);
                        }
                        if editable
                            && ui
                                .button(icons::with(icons::ADD, "Add"))
                                .tip("Add an item at the end")
                                .clicked()
                        {
                            self.changes.push((
                                Change::Append {
                                    node: place.node.into(),
                                    path: place.path.clone(),
                                },
                                false,
                            ));
                        }
                    });
                if editable {
                    self.menu(&header.header_response, attribute, &place, false);
                }
            }
            Data::Group(items) => {
                let header = egui::CollapsingHeader::new(label)
                    .id_salt(id)
                    .show(ui, |ui| {
                        for item in items {
                            let item_place = Place {
                                node: place.node,
                                path: format!("{}.{}", place.path, item.name),
                                editable,
                            };
                            self.attribute(
                                ui,
                                item,
                                &item.desc.label,
                                id.with(&item.name),
                                false,
                                item_place,
                            );
                        }
                    });
                if editable {
                    self.menu(&header.header_response, attribute, &place, false);
                }
            }
        }
    }

    /// Upstream's menu on an attribute.
    fn menu(
        &mut self,
        response: &egui::Response,
        attribute: &Attribute,
        place: &Place,
        linked: bool,
    ) {
        let at_default = !linked && attribute.value() == default_value(attribute.desc);
        let mut chosen = None;
        response.context_menu(|ui| {
            if ui
                .button(icons::with(icons::CONTENT_COPY, "Copy"))
                .clicked()
            {
                let text = match attribute.value() {
                    Value::String(text) => text,
                    other => other.to_string(),
                };
                ui.ctx().copy_text(text);
                ui.close();
            }
            if ui
                .add_enabled(
                    !at_default,
                    egui::Button::new(icons::with(icons::RESTART_ALT, "Reset To Default Value")),
                )
                .clicked()
            {
                chosen = Some(Change::Reset {
                    node: place.node.into(),
                    path: place.path.clone(),
                });
                ui.close();
            }
            if linked
                && ui
                    .button(icons::with(icons::LINK_OFF, "Remove Edge"))
                    .clicked()
            {
                chosen = Some(Change::Disconnect {
                    node: place.node.into(),
                    path: place.path.clone(),
                });
                ui.close();
            }
        });
        if let Some(change) = chosen {
            self.changes.push((change, false));
        }
    }

    /// The control for a value, by its type.
    fn editor(
        &mut self,
        ui: &mut egui::Ui,
        attribute: &Attribute,
        value: &Value,
        id: Id,
        place: &Place,
    ) {
        let desc = attribute.desc;
        let enabled = attribute.enabled;
        ui.add_enabled_ui(enabled, |ui| match desc.kind {
            Type::BoolParam => {
                let mut on = value.as_bool().unwrap_or(false);
                if ui.checkbox(&mut on, "").changed() {
                    self.set(place, Value::Bool(on), false);
                }
            }
            Type::IntParam | Type::FloatParam => self.number(ui, attribute, value, place),
            Type::ChoiceParam if place.path == "nodeDefaultLogLevel" || !desc.values.is_empty() => {
                let values: Vec<Value> = if desc.values.is_empty() {
                    LOG_LEVELS.iter().map(|v| Value::from(*v)).collect()
                } else {
                    desc.values.clone()
                };
                let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                if desc.exclusive {
                    let mut chosen = None;
                    egui::ComboBox::from_id_salt(id)
                        .selected_text(text(value))
                        .width(ui.available_width().min(240.0))
                        .show_ui(ui, |ui| {
                            for choice in &values {
                                if ui.selectable_label(choice == value, text(choice)).clicked() {
                                    chosen = Some(choice.clone());
                                }
                            }
                        });
                    if let Some(choice) = chosen.filter(|c| c != value) {
                        self.set(place, choice, false);
                    }
                } else {
                    let set: Vec<Value> = value.as_array().cloned().unwrap_or_default();
                    ui.horizontal_wrapped(|ui| {
                        for choice in &values {
                            let mut on = set.contains(choice);
                            if ui.checkbox(&mut on, text(choice)).changed() {
                                // In the order of the choices, as upstream.
                                let new: Vec<Value> = values
                                    .iter()
                                    .filter(|c| if *c == choice { on } else { set.contains(c) })
                                    .cloned()
                                    .collect();
                                self.set(place, Value::Array(new), false);
                            }
                        }
                    });
                }
            }
            Type::ColorParam => {
                ui.horizontal(|ui| {
                    let current = value.as_str().unwrap_or_default();
                    let mut color = parse_color(current).unwrap_or(egui::Color32::GRAY);
                    if ui.color_edit_button_srgba(&mut color).changed() {
                        let [r, g, b, _] = color.to_array();
                        self.set(place, Value::from(format!("#{r:02x}{g:02x}{b:02x}")), true);
                    }
                    if let Some(text) = self.text(ui, id, current, false) {
                        self.set(place, Value::from(text), false);
                    }
                });
            }
            _ => {
                let current = match value {
                    Value::String(text) => text.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                let multiline = desc.semantic == "multiline" || place.path == "comment";
                if desc.kind == Type::File && !multiline {
                    // Not upstream's: a file or a folder chosen in a dialog.
                    let layout = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(layout, |ui| {
                        self.choose_button(ui, &current, place);
                        if let Some(text) = self.text(ui, id, &current, false) {
                            self.set(place, Value::from(text), false);
                        }
                    });
                } else if let Some(text) = self.text(ui, id, &current, multiline) {
                    self.set(place, Value::from(text), false);
                }
            }
        });
    }

    /// A menu to choose a file or a folder for a path in a dialog.
    fn choose_button(&mut self, ui: &mut egui::Ui, current: &str, place: &Place) {
        let mut folder = None;
        ui.add_enabled_ui(self.choosing.is_none(), |ui| {
            ui.menu_button(icons::FOLDER_OPEN, |ui| {
                if ui.button("Choose File…").clicked() {
                    folder = Some(false);
                }
                if ui.button("Choose Folder…").clicked() {
                    folder = Some(true);
                }
            })
            .response
            .tip("Choose a file or a folder");
        });
        if let Some(folder) = folder {
            let dialog = dialogs::choose_path(ui.ctx(), current, folder);
            self.choosing = Some((place.node.into(), place.path.clone(), dialog));
        }
    }

    fn number(&mut self, ui: &mut egui::Ui, attribute: &Attribute, value: &Value, place: &Place) {
        let desc = attribute.desc;
        let integer = desc.kind == Type::IntParam;
        let range = desc.range.as_ref().and_then(|r| {
            let at = |i: usize| r.get(i).and_then(Value::as_f64);
            Some((at(0)?, at(1)?, at(2).unwrap_or(0.0)))
        });
        let mut number = value.as_f64().unwrap_or(0.0);
        let response = match range {
            // Upstream's slider, its field taking any value.
            Some((low, high, step)) if high > low => {
                let mut slider = egui::Slider::new(&mut number, low..=high)
                    .clamping(egui::SliderClamping::Never);
                if integer {
                    slider = slider.integer();
                }
                if step > 0.0 {
                    slider = slider.step_by(step);
                }
                ui.add(slider)
            }
            _ => {
                let mut drag = egui::DragValue::new(&mut number);
                if integer {
                    drag = drag.speed(1.0).fixed_decimals(0);
                } else {
                    drag = drag.speed(0.01);
                }
                ui.add(drag)
            }
        };
        if response.changed() {
            let new = if integer {
                Value::from(number.round() as i64)
            } else {
                Value::from(number)
            };
            if new != *value {
                self.set(place, new, true);
            }
        }
    }

    /// A text field whose text is taken when it is left, or Enter typed; Escape
    /// gives up what was typed.
    fn text(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        current: &str,
        multiline: bool,
    ) -> Option<String> {
        let field = id.with("text");
        let mut text = match self.editing.take() {
            Some((editing, text)) if editing == field => text,
            other => {
                self.editing = other;
                current.to_owned()
            }
        };
        let edit = if multiline {
            egui::TextEdit::multiline(&mut text).desired_rows(3)
        } else {
            egui::TextEdit::singleline(&mut text)
        };
        let response = ui.add(edit.id(field).desired_width(f32::INFINITY));
        if response.has_focus() {
            self.editing = Some((field, text));
            return None;
        }
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
        (response.lost_focus() && !escaped && text != current).then_some(text)
    }
}

fn parse_color(text: &str) -> Option<egui::Color32> {
    let hex = text.strip_prefix('#')?;
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    match hex.len() {
        6 => Some(egui::Color32::from_rgb(
            channel(0)?,
            channel(2)?,
            channel(4)?,
        )),
        _ => None,
    }
}

/// A label and its value side by side; the response covers both, for a menu.
fn row(
    ui: &mut egui::Ui,
    label: &str,
    description: &str,
    value: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    ui.horizontal(|ui| {
        let width = (ui.available_width() * 0.42).clamp(90.0, 220.0);
        let height = ui.spacing().interact_size.y;
        let label = ui
            .allocate_ui_with_layout(
                egui::vec2(width, height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(width);
                    let response = ui.add(
                        egui::Label::new(label)
                            .truncate()
                            .sense(egui::Sense::click()),
                    );
                    if !description.is_empty() {
                        response.tip(description)
                    } else {
                        response
                    }
                },
            )
            .inner;
        value(ui);
        label
    })
    .inner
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
        response.tip(clipped(&full, 2000));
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
        path(ui, text, egui::TextStyle::Small).tip(text);
    });
}

/// The start of a text too long to lay out in one piece.
fn clipped(text: &str, length: usize) -> String {
    match text.char_indices().nth(length) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}

/// What is wrong with a node's extra arguments: they cannot be read, or give an option
/// the node gives already, which its program refuses.
fn extra_problems(node: &meshroom_core::Node) -> Vec<String> {
    let extra = node.extra_arguments.as_str();
    if extra.is_empty() {
        return Vec::new();
    }
    let words = match meshroom_core::compute::split_command(extra) {
        Ok(words) => words,
        Err(error) => return vec![format!("Cannot be read: {error}")],
    };
    // The options of a chunk's line, without the extra ones at its end.
    let line = match &node.command_lines {
        Ok(lines) => lines.first().cloned(),
        Err(_) => node.command.clone().ok(),
    }
    .unwrap_or_default();
    let line = line.strip_suffix(extra).unwrap_or(&line);
    let given: Vec<String> = meshroom_core::compute::split_command(line)
        .unwrap_or_default()
        .iter()
        .filter_map(|w| option_name(w))
        .collect();
    words
        .iter()
        .filter_map(|w| option_name(w))
        .filter(|name| given.contains(name))
        .map(|name| {
            let attribute = node
                .inputs
                .iter()
                .find(|a| a.name == name)
                .map(|a| format!(": set its attribute {} instead", a.desc.label))
                .unwrap_or_default();
            format!("--{name} is given already, and given twice it is refused{attribute}")
        })
        .collect()
}

/// The name of `--name` or `--name=value`.
fn option_name(word: &str) -> Option<String> {
    let name = word.strip_prefix("--")?.split('=').next()?;
    (!name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit())).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_arguments_given_twice_or_unreadable_are_told() {
        let registry = meshroom_core::registry();
        let context = meshroom_core::Context::default();
        let mut project = meshroom_core::Project::parse(r#"{"header": {}, "graph": {}}"#).unwrap();
        let name = project.add_node(registry.get("ConvertSfMFormat").unwrap(), [0, 0]);
        let problems = |project: &meshroom_core::Project| {
            let evaluation = meshroom_core::evaluate::evaluate(project, registry, &context);
            let node = evaluation
                .into_iter()
                .find(|(n, _)| *n == name)
                .unwrap()
                .1
                .unwrap();
            extra_problems(&node)
        };
        project.set_extra_arguments(&name, "--newOption 1").unwrap();
        assert!(problems(&project).is_empty());
        project
            .set_extra_arguments(&name, "--verboseLevel=trace --newOption 1")
            .unwrap();
        let told = problems(&project);
        assert_eq!(told.len(), 1);
        assert!(
            told[0].starts_with("--verboseLevel is given already"),
            "{told:?}"
        );
        project
            .set_extra_arguments(&name, r#"--note "open"#)
            .unwrap();
        assert!(problems(&project)[0].starts_with("Cannot be read"));
    }
}
