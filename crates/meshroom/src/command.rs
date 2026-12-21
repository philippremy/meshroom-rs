//! The command line of the selected node, chunk by chunk, laid out to be read: the program,
//! then one row per option with the attribute it comes from. What differs from one chunk to
//! the next is marked, and the line can be copied as Meshroom runs it, or laid out for a
//! shell.

use eframe::egui::{self, Color32, RichText};
use meshroom_core::{Status, compute::split_command, desc::NodeType};

use crate::{icons, model::Document, theme};

/// An option and what follows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Argument {
    /// Without its dashes; empty for words before any option.
    pub name: String,
    pub values: Vec<String>,
}

/// A command line split into its program and options.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub program: String,
    pub arguments: Vec<Argument>,
}

/// Splits a line as the shell would, then groups the words after each `--option`; an option
/// written `--name=value` is taken apart.
pub fn parse(line: &str) -> Result<Parsed, String> {
    let mut words = split_command(line)?.into_iter();
    let program = words.next().ok_or("an empty command line")?;
    let mut arguments: Vec<Argument> = Vec::new();
    for word in words {
        match word
            .strip_prefix("--")
            .filter(|n| !n.is_empty() && !is_number(&word))
        {
            Some(option) => {
                let (name, value) = match option.split_once('=') {
                    Some((name, value)) => (name, Some(value.to_owned())),
                    None => (option, None),
                };
                arguments.push(Argument {
                    name: name.to_owned(),
                    values: value.into_iter().collect(),
                });
            }
            None => match arguments.last_mut() {
                Some(argument) => argument.values.push(word),
                None => arguments.push(Argument {
                    name: String::new(),
                    values: vec![word],
                }),
            },
        }
    }
    Ok(Parsed { program, arguments })
}

fn is_number(word: &str) -> bool {
    word.parse::<f64>().is_ok()
}

/// The options whose value changes from chunk to chunk: those of the node type's range.
pub fn per_chunk(desc: &NodeType) -> Vec<String> {
    desc.command_line_range
        .split_whitespace()
        .filter_map(|w| w.strip_prefix("--"))
        .map(|w| w.split('=').next().unwrap_or(w).to_owned())
        .collect()
}

/// A word quoted for a POSIX shell, or for `cmd.exe` on Windows, when it needs it.
fn quoted(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=,+@%".contains(c));
    if plain {
        word.to_owned()
    } else if cfg!(windows) {
        format!("\"{}\"", word.replace('"', "\\\""))
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// The line laid out for a shell: one option per line, continued with `\` (`^` on
/// Windows).
pub fn multiline(parsed: &Parsed) -> String {
    let continuation = if cfg!(windows) { " ^" } else { " \\" };
    let mut lines = vec![quoted(&parsed.program)];
    for argument in &parsed.arguments {
        let mut words: Vec<String> = Vec::new();
        if !argument.name.is_empty() {
            words.push(format!("--{}", argument.name));
        }
        words.extend(argument.values.iter().map(|v| quoted(v)));
        lines.push(format!("    {}", words.join(" ")));
    }
    lines.join(&format!("{continuation}\n"))
}

/// The items a chunk covers, as upstream's `rangeStart` and `rangeSize`.
fn range(chunk: usize, block_size: usize, full_size: usize) -> (usize, usize) {
    let start = chunk * block_size;
    (start, block_size.min(full_size.saturating_sub(start)))
}

#[derive(Default)]
pub struct CommandLine {
    chunk: usize,
    raw: bool,
}

impl CommandLine {
    /// Shows a chunk's command; the Task Manager picks one too.
    pub fn select_chunk(&mut self, chunk: usize) {
        self.chunk = chunk;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, document: &Document, selected: Option<usize>) {
        let Some(node) = selected.and_then(|i| document.nodes.get(i)) else {
            hint(ui, "Select a node to see its command line");
            return;
        };
        let evaluated = match &node.result {
            Ok(evaluated) => evaluated,
            Err(error) => {
                hint(
                    ui,
                    &format!("Its command line cannot be worked out: {error}"),
                );
                return;
            }
        };
        let lines = match &evaluated.command_lines {
            Ok(lines) if lines.iter().all(String::is_empty) => {
                let text = if evaluated.desc.python_methods.is_empty() {
                    "This node runs no program"
                } else {
                    "This node runs inside Meshroom, in Python upstream: it has no command line"
                };
                hint(ui, text);
                return;
            }
            Ok(lines) => lines,
            Err(error) => {
                hint(
                    ui,
                    &format!("Its command line is known once its inputs are: {error}"),
                );
                return;
            }
        };
        self.chunk = self.chunk.min(lines.len() - 1);
        let line = &lines[self.chunk];
        let parsed = parse(line);

        // What the chunks are, and which one is shown.
        let setup = evaluated.chunk_setup();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&node.label).strong());
            let text = match (lines.len(), setup) {
                (1, _) => "one command: the node is not split".to_owned(),
                (n, Some(setup)) if setup.block_size > 1 => format!(
                    "{n} commands, one per chunk of {} items out of {}: they differ in {}",
                    setup.block_size,
                    setup.full_size,
                    per_chunk(evaluated.desc)
                        .iter()
                        .map(|n| format!("--{n}"))
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
                (n, _) => format!("{n} commands, one per chunk"),
            };
            ui.label(RichText::new(text).color(theme::weak()));
        });
        if lines.len() > 1 {
            egui::ScrollArea::horizontal()
                .id_salt("command chunks")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for chunk in 0..lines.len() {
                            let status = node.status.chunks.get(chunk).copied();
                            let label = match setup {
                                Some(s) if s.block_size > 1 => {
                                    let (start, size) = range(chunk, s.block_size, s.full_size);
                                    format!("Chunk {chunk} · {start}–{}", start + size.max(1) - 1)
                                }
                                _ => format!("Chunk {chunk}"),
                            };
                            if chip(ui, &label, status, chunk == self.chunk).clicked() {
                                self.chunk = chunk;
                            }
                        }
                    });
                });
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.raw, false, "Options")
                .on_hover_text("One row per option, with the attribute it comes from");
            ui.selectable_value(&mut self.raw, true, "Shell")
                .on_hover_text("As typed in a terminal, one option per line");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if lines.len() > 1
                    && ui
                        .button(icons::with(icons::CONTENT_COPY, "Copy All"))
                        .on_hover_text("Every chunk's command, one per line")
                        .clicked()
                {
                    ui.ctx().copy_text(lines.join("\n"));
                }
                if ui
                    .button(icons::with(icons::CONTENT_COPY, "Copy"))
                    .on_hover_text("This command, on one line, as Meshroom runs it")
                    .clicked()
                {
                    ui.ctx().copy_text(line.clone());
                }
            });
        });
        ui.separator();

        let parsed = match parsed {
            Ok(parsed) => parsed,
            Err(error) => {
                ui.colored_label(theme::ERROR, format!("Cannot be read: {error}"));
                ui.add(egui::Label::new(RichText::new(line).monospace()).wrap());
                return;
            }
        };
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.raw {
                    let mut text = multiline(&parsed);
                    ui.add(
                        egui::TextEdit::multiline(&mut text)
                            .code_editor()
                            .desired_width(f32::INFINITY),
                    );
                } else {
                    let changing = per_chunk(evaluated.desc);
                    // They end the line: as many options as they make.
                    let extra = parse(&format!("extra {}", evaluated.extra_arguments))
                        .map_or(0, |p| {
                            p.arguments.iter().filter(|a| !a.name.is_empty()).count()
                        });
                    let marks = Marks {
                        changing: &changing,
                        chunked: lines.len() > 1,
                        extra,
                    };
                    options(ui, &parsed, evaluated.desc, &marks);
                }
            });
    }
}

/// The program, then a row for each option: its name, its values and the attribute it
/// comes from.
/// Which options are set apart.
struct Marks<'a> {
    /// Those of the node type's range, when there are chunks.
    changing: &'a [String],
    chunked: bool,
    /// How many of the last options are the node's extra arguments.
    extra: usize,
}

fn options(ui: &mut egui::Ui, parsed: &Parsed, desc: &NodeType, marks: &Marks) {
    ui.label(
        RichText::new(&parsed.program)
            .monospace()
            .strong()
            .size(15.0),
    );
    ui.add_space(4.0);
    // One row per option: its name with the attribute below it in a column as wide as
    // the longest name, its values wrapped in what is left.
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let column = parsed
        .arguments
        .iter()
        .map(|a| {
            let text = format!("--{}", a.name);
            ui.fonts_mut(|f| f.layout_no_wrap(text, font.clone(), Color32::WHITE))
                .size()
                .x
        })
        .fold(0.0, f32::max)
        .clamp(80.0, 260.0)
        + 12.0;
    for (n, argument) in parsed.arguments.iter().enumerate() {
        let attribute = desc
            .inputs
            .iter()
            .chain(&desc.outputs)
            .find(|a| a.name == argument.name);
        let per_chunk = marks.chunked && marks.changing.contains(&argument.name);
        let extra = n + marks.extra >= parsed.arguments.len();
        let fill = if n % 2 == 0 {
            ui.visuals().faint_bg_color
        } else {
            Color32::TRANSPARENT
        };
        egui::Frame::new()
            .fill(fill)
            .inner_margin(egui::Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(column, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(column);
                            name_cell(ui, argument, attribute, per_chunk, extra);
                        },
                    );
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        if argument.values.is_empty() {
                            ui.label(RichText::new("(switch)").italics().color(theme::weak()));
                        }
                        for value in &argument.values {
                            value_label(ui, value);
                        }
                    });
                });
            });
    }
}

/// An option's name, and under it what it comes from.
fn name_cell(
    ui: &mut egui::Ui,
    argument: &Argument,
    attribute: Option<&meshroom_core::desc::Attribute>,
    per_chunk: bool,
    extra: bool,
) {
    if !argument.name.is_empty() {
        let color = if extra {
            theme::SUCCESS
        } else if per_chunk {
            theme::WARNING
        } else {
            theme::SELECTED
        };
        ui.add(
            egui::Label::new(
                RichText::new(format!("--{}", argument.name))
                    .monospace()
                    .color(color),
            )
            .truncate(),
        );
    }
    let note = match (attribute, argument.name.as_str()) {
        _ if extra => Some("extra argument".to_owned()),
        (Some(attribute), _) => Some(attribute.label.clone()),
        (None, "maxMemory" | "maxCores") => Some("limit of the machine".to_owned()),
        _ => None,
    };
    let note = match (note, per_chunk) {
        (Some(note), true) => Some(format!("{note} · per chunk")),
        (None, true) => Some("per chunk".to_owned()),
        (note, false) => note,
    };
    if let Some(note) = note {
        let response =
            ui.add(egui::Label::new(RichText::new(note).small().color(theme::weak())).truncate());
        if let Some(description) = attribute
            .map(|a| a.description.trim())
            .filter(|d| !d.is_empty())
        {
            response.on_hover_text(description);
        }
    }
}

/// A value, monospaced, its `${VARIABLES}` set apart: they are filled in when computed.
fn value_label(ui: &mut egui::Ui, value: &str) {
    if value.is_empty() {
        ui.label(RichText::new("\"\"").monospace().color(theme::weak()));
        return;
    }
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    let mut rest = value;
    let plain = |color: Color32| egui::TextFormat::simple(font.clone(), color);
    while let Some(start) = rest.find("${") {
        let Some(length) = rest[start..].find('}') else {
            break;
        };
        job.append(&rest[..start], 0.0, plain(theme::text()));
        job.append(&rest[start..start + length + 1], 0.0, plain(theme::WARNING));
        rest = &rest[start + length + 1..];
    }
    job.append(rest, 0.0, plain(theme::text()));
    job.wrap.max_width = ui.available_width();
    job.wrap.break_anywhere = false;
    let response = ui.add(egui::Label::new(job).wrap());
    if value.contains("${") {
        response.on_hover_text("Filled in from Meshroom's environment when computed");
    }
}

/// A chunk to pick, coloured by its status.
fn chip(ui: &mut egui::Ui, text: &str, status: Option<Status>, chosen: bool) -> egui::Response {
    let fill = status
        .and_then(theme::status_color)
        .map_or(theme::base(), |c| c.gamma_multiply(0.55));
    let text = RichText::new(text).color(theme::text());
    let button = egui::Button::new(text)
        .fill(fill)
        .corner_radius(3.0)
        .stroke(if chosen {
            egui::Stroke::new(2.0, theme::SELECTED)
        } else {
            egui::Stroke::NONE
        });
    let name = status.map_or("not computed", theme::status_name);
    ui.add(button).on_hover_text(name)
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.centered_and_justified(|ui| {
        ui.label(RichText::new(text).color(theme::weak()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_grouped_with_their_values() {
        let parsed = parse(
            r#"aliceVision_featureExtraction --input "/a b/c.sfm" --describerTypes dspsift akaze --rangeStart 0 --rangeSize 40 --maxMemory=1024 --offset -0.5"#,
        )
        .unwrap();
        assert_eq!(parsed.program, "aliceVision_featureExtraction");
        let names: Vec<_> = parsed.arguments.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "input",
                "describerTypes",
                "rangeStart",
                "rangeSize",
                "maxMemory",
                "offset"
            ]
        );
        assert_eq!(parsed.arguments[0].values, ["/a b/c.sfm"]);
        assert_eq!(parsed.arguments[1].values, ["dspsift", "akaze"]);
        assert_eq!(parsed.arguments[4].values, ["1024"]);
        assert_eq!(parsed.arguments[5].values, ["-0.5"]);
    }

    #[test]
    fn words_before_any_option_are_kept() {
        let parsed = parse("tool first second --flag").unwrap();
        assert_eq!(parsed.arguments[0].name, "");
        assert_eq!(parsed.arguments[0].values, ["first", "second"]);
        assert!(parsed.arguments[1].values.is_empty());
        assert!(parse("").is_err());
    }

    #[test]
    #[cfg(not(windows))]
    fn the_shell_layout_quotes_what_needs_it() {
        let parsed = parse(r#"prog --input "/a b/c.sfm" --name "it's" --empty """#).unwrap();
        assert_eq!(
            multiline(&parsed),
            "prog \\\n    --input '/a b/c.sfm' \\\n    --name 'it'\\''s' \\\n    --empty ''"
        );
    }

    #[test]
    fn chunks_cover_their_range() {
        assert_eq!(range(0, 40, 100), (0, 40));
        assert_eq!(range(2, 40, 100), (80, 20));
    }
}
