//! Upstream's Task Manager (`GraphEditor/TaskManager.qml`): the nodes of the last
//! computation in order, one row each, as a table with upstream's columns, and in the last
//! column a cell per chunk coloured by its status, filled as far as its program is. Next to it a toolbar with what can be
//! done here.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, vec2};
use meshroom_core::{Status, compute::Telemetry};

use crate::{chunks, icons, model::Document, theme};

/// Upstream's colour of a node that has no chunks yet.
const DARK_PURPLE: Color32 = Color32::from_rgb(0x5c, 0x48, 0x85);
const ROW: f32 = 18.0;
const HEADER: f32 = 30.0;
const GAP: f32 = 3.0;

/// What was done in the Task Manager.
pub enum Action {
    Select(usize),
    /// A node's chunk, which the Log, Statistics and Command Line tabs then show.
    SelectChunk(usize, usize),
    OpenFolder(usize),
    Stop,
}

/// Upstream's name of a status, as its table shows it.
fn state(status: Status) -> &'static str {
    match status {
        Status::None => "NONE",
        Status::Submitted => "SUBMITTED",
        Status::Running => "RUNNING",
        Status::Error => "ERROR",
        Status::Stopped => "STOPPED",
        Status::Killed => "KILLED",
        Status::Success => "SUCCESS",
    }
}

pub struct Table<'a> {
    pub document: &'a Document,
    /// The nodes of the last computation, in order.
    pub tasks: &'a [String],
    pub selected: Option<usize>,
    pub chunk: Option<usize>,
    pub computing: bool,
    /// What the programs of the computation report.
    pub telemetry: Option<&'a Telemetry>,
}

impl Table<'_> {
    pub fn ui(&self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        ui.horizontal_top(|ui| {
            if let Some(chosen) = self.toolbar(ui) {
                action = Some(chosen);
            }
            ui.vertical(|ui| {
                if let Some(chosen) = self.table(ui) {
                    action = Some(chosen);
                }
            });
        });
        action
    }

    /// Upstream's column of task buttons, with what this port can do: stop.
    fn toolbar(&self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        egui::Frame::new()
            .stroke(Stroke::new(2.0, DARK_PURPLE))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(4, 6))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(22.0);
                    let stop =
                        egui::Button::new(egui::RichText::new(icons::STOP).size(18.0)).frame(false);
                    if ui
                        .add_enabled(self.computing, stop)
                        .on_hover_text("Stop the computation")
                        .clicked()
                    {
                        action = Some(Action::Stop);
                    }
                    let open =
                        egui::Button::new(egui::RichText::new(icons::FOLDER_OPEN).size(18.0))
                            .frame(false);
                    let folder = self
                        .selected
                        .filter(|&i| self.document.nodes[i].folder.is_some());
                    if ui
                        .add_enabled(folder.is_some(), open)
                        .on_hover_text("Open the selected node's folder")
                        .clicked()
                        && let Some(node) = folder
                    {
                        action = Some(Action::OpenFolder(node));
                    }
                });
            });
        action
    }

    fn table(&self, ui: &mut egui::Ui) -> Option<Action> {
        let font = FontId::proportional(12.0);
        let measure = |text: &str| {
            ui.fonts_mut(|f| f.layout_no_wrap(text.into(), font.clone(), Color32::WHITE))
                .size()
                .x
        };
        // Upstream's widths: each column as wide as its longest heading or value.
        let widths = [
            measure(&self.tasks.len().max(10).to_string()) + 20.0,
            200.0,
            measure("SUBMITTED") + 20.0,
            measure("Chunks Done") + 20.0,
            measure("Exec Mode") + 60.0,
        ];
        let window = theme::window();
        let cell_bg = theme::darker(window, 1.15);
        let head_bg = theme::darker(window, 1.30);
        let mut action = None;

        let width = ui.available_width();
        let (header, _) = ui.allocate_exact_size(vec2(width, HEADER), Sense::hover());
        let titles = [
            "Nb",
            "Node",
            "State",
            "Chunks Done",
            "Exec Mode",
            "Progress",
        ];
        for (rect, title) in columns(header, &widths).into_iter().zip(titles) {
            ui.painter().rect_filled(rect, 0.0, head_bg);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                title,
                font.clone(),
                theme::text(),
            );
        }
        ui.add_space(GAP);

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = GAP;
                if self.tasks.is_empty() {
                    ui.label(egui::RichText::new("Nothing computed yet").color(theme::weak()));
                }
                for (n, name) in self.tasks.iter().enumerate() {
                    let Some(i) = self.document.find(name) else {
                        continue;
                    };
                    let node = &self.document.nodes[i];
                    let selected = self.selected == Some(i);
                    let (row, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                    let cells = columns(row, &widths);
                    let (fill, color) = if selected {
                        (theme::text(), window)
                    } else {
                        (cell_bg, theme::text())
                    };
                    let statuses = &node.status.chunks;
                    let done = statuses.iter().filter(|&&c| c == Status::Success).count();
                    let texts = [
                        (n + 1).to_string(),
                        node.label.clone(),
                        state(node.status.status).to_owned(),
                        format!("{done}/{}", statuses.len()),
                        node.status.job.clone(),
                    ];
                    let painter = ui.painter_at(row);
                    for (rect, text) in cells.iter().zip(&texts) {
                        painter.rect_filled(*rect, 0.0, fill);
                        let text = elided(ui, text, font.clone(), rect.width() - 8.0);
                        painter.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            text,
                            font.clone(),
                            color,
                        );
                    }

                    // A cell per chunk; one bar in the node's colour before they are known.
                    let progress = cells[5];
                    let pointer = response.interact_pointer_pos();
                    if statuses.is_empty() {
                        let color = theme::status_color(node.status.status).unwrap_or(DARK_PURPLE);
                        let stroke = if selected {
                            Stroke::new(2.0, theme::lighter(color, 1.3))
                        } else {
                            Stroke::NONE
                        };
                        paint_chunk(&painter, progress, color, None, stroke);
                    } else {
                        let count = statuses.len() as f32;
                        let each = (progress.width() - (count - 1.0) * GAP) / count;
                        for (c, &status) in statuses.iter().enumerate() {
                            let left = progress.left() + c as f32 * (each + GAP);
                            let rect = Rect::from_min_size(
                                egui::pos2(left, progress.top()),
                                vec2(each.max(1.0), ROW),
                            );
                            let color = theme::status_color(status).unwrap_or(cell_bg);
                            let chosen = selected && self.chunk == Some(c);
                            let stroke = if chosen {
                                Stroke::new(2.0, theme::darker(color, 1.3))
                            } else {
                                Stroke::NONE
                            };
                            let done = chunks::fraction(self.telemetry, node, c);
                            paint_chunk(&painter, rect, color, done, stroke);
                            if response.clicked() && pointer.is_some_and(|p| rect.contains(p)) {
                                action = Some(Action::SelectChunk(i, c));
                            }
                        }
                    }
                    let response = response.on_hover_text(format!(
                        "{} ({}): {}",
                        node.label,
                        node.node_type,
                        theme::status_name(node.status.status)
                    ));
                    if response.clicked() && action.is_none() {
                        action = Some(Action::Select(i));
                    }
                    response.context_menu(|ui| {
                        let open =
                            ui.add_enabled(node.folder.is_some(), egui::Button::new("Open Folder"));
                        if open.clicked() {
                            action = Some(Action::OpenFolder(i));
                            ui.close();
                        }
                    });
                }
            });
        action
    }
}

/// The columns of a row: fixed widths, the last taking what is left.
fn columns(row: Rect, widths: &[f32; 5]) -> [Rect; 6] {
    let mut left = row.left();
    let mut rects = [Rect::NOTHING; 6];
    for (rect, &width) in rects.iter_mut().zip(widths) {
        *rect = Rect::from_min_max(
            egui::pos2(left, row.top()),
            egui::pos2(left + width, row.bottom()),
        );
        left += width + GAP;
    }
    let last = (left + 40.0).max(row.right());
    rects[5] = Rect::from_min_max(egui::pos2(left, row.top()), egui::pos2(last, row.bottom()));
    rects
}

fn paint_chunk(
    painter: &egui::Painter,
    rect: Rect,
    color: Color32,
    done: Option<f32>,
    stroke: Stroke,
) {
    let corners = CornerRadius::same(3);
    chunks::fill(painter, rect, corners, color, done);
    painter.rect_stroke(rect, corners, stroke, egui::StrokeKind::Inside);
}

/// The text cut to fit, with an ellipsis.
fn elided(ui: &egui::Ui, text: &str, font: FontId, width: f32) -> String {
    let fits = |t: &str| {
        ui.fonts_mut(|f| f.layout_no_wrap(t.into(), font.clone(), Color32::WHITE))
            .size()
            .x
            <= width
    };
    if fits(text) {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + "…";
        if fits(&candidate) {
            return candidate;
        }
    }
    String::new()
}
