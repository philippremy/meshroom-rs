//! What the views that show a node's chunks share: the pills to pick one with, how far the
//! running ones are, and the steps of a chunk's program.

use av_telemetry::{Task, TaskState};
use eframe::egui::{self, Color32, CornerRadius, Rect, RichText};
use meshroom_core::{Status, compute::Telemetry};

use crate::{icons, model::GraphNode, theme};

/// The items a chunk covers, as upstream's `rangeStart` and `rangeSize`.
fn range(chunk: usize, block_size: usize, full_size: usize) -> (usize, usize) {
    let start = chunk * block_size;
    (start, block_size.min(full_size.saturating_sub(start)))
}

/// The first and last item of a chunk, if it is one of several items.
fn items(chunk: usize, block_size: usize, full_size: usize) -> Option<String> {
    if block_size <= 1 {
        return None;
    }
    Some(match range(chunk, block_size, full_size) {
        (start, 0 | 1) => start.to_string(),
        (start, size) => format!("{start} to {}", start + size - 1),
    })
}

/// A row with a pill for each of `count` chunks, with the items it covers, in its status
/// colour. Nothing for a single chunk.
pub fn picker(ui: &mut egui::Ui, node: &GraphNode, count: usize, chosen: &mut usize) {
    if count <= 1 {
        return;
    }
    let setup = node.result.as_ref().ok().and_then(|n| n.chunk_setup());
    let (block_size, full_size) = setup.map_or((0, 0), |s| (s.block_size, s.full_size));
    egui::ScrollArea::horizontal()
        .id_salt("chunks")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for chunk in 0..count {
                    let status = node.status.chunks.get(chunk).copied();
                    let items = items(chunk, block_size, full_size);
                    if pill(ui, chunk, items, status, chunk == *chosen).clicked() {
                        *chosen = chunk;
                    }
                }
            });
        });
}

/// The chunk's number, and dimmer the items it covers.
fn pill(
    ui: &mut egui::Ui,
    chunk: usize,
    items: Option<String>,
    status: Option<Status>,
    chosen: bool,
) -> egui::Response {
    let fill = status
        .and_then(theme::status_color)
        .map_or(theme::base(), |c| c.gamma_multiply(0.55));
    let font = egui::TextStyle::Button.resolve(ui.style());
    let part = |color| egui::TextFormat::simple(font.clone(), color);
    let mut text = egui::text::LayoutJob::default();
    text.append(&format!("Chunk {chunk}"), 0.0, part(theme::text()));
    if let Some(items) = &items {
        text.append(items, 8.0, part(theme::text().gamma_multiply(0.7)));
    }
    let button = egui::Button::new(text)
        .fill(fill)
        .corner_radius(3.0)
        .stroke(if chosen {
            egui::Stroke::new(2.0, theme::SELECTED)
        } else {
            egui::Stroke::NONE
        });
    let name = status.map_or("not computed", theme::status_name);
    ui.add(button).on_hover_text(match items {
        Some(items) => format!("Items {items}, {name}"),
        None => name.to_owned(),
    })
}

/// How much of a running chunk is done, from 0 to 1, if its program says.
pub fn fraction(telemetry: Option<&Telemetry>, node: &GraphNode, chunk: usize) -> Option<f32> {
    if node.status.chunks.get(chunk) != Some(&Status::Running) {
        return None;
    }
    telemetry?.with(&node.name, chunk, |live| {
        let progress = live.progress.as_ref().filter(|p| !p.steps.is_empty())?;
        Some(progress.fraction as f32)
    })?
}

/// How much of a running node is done, over all its chunks.
pub fn node_fraction(telemetry: Option<&Telemetry>, node: &GraphNode) -> Option<f32> {
    if node.status.status != Status::Running {
        return None;
    }
    whole(&node.status.chunks, |chunk| {
        fraction(telemetry, node, chunk)
    })
}

/// `None` if nothing is known: a single chunk whose program does not say.
fn whole(chunks: &[Status], running: impl Fn(usize) -> Option<f32>) -> Option<f32> {
    let mut is_known = chunks.len() > 1;
    let mut done = 0.0;
    for (chunk, status) in chunks.iter().enumerate() {
        done += match status {
            Status::Success => 1.0,
            Status::Running => {
                let fraction = running(chunk);
                is_known |= fraction.is_some();
                fraction.unwrap_or(0.0)
            }
            _ => 0.0,
        };
    }
    is_known.then_some(done / chunks.len() as f32)
}

/// Fills a bar in a colour, pale beyond the part that is done.
pub fn fill(
    painter: &egui::Painter,
    bar: Rect,
    corners: impl Into<CornerRadius>,
    color: Color32,
    fraction: Option<f32>,
) {
    let corners = corners.into();
    let Some(fraction) = fraction else {
        painter.rect_filled(bar, corners, color);
        return;
    };
    painter.rect_filled(bar, corners, theme::window());
    painter.rect_filled(bar, corners, color.gamma_multiply(0.35));
    let mut done = bar;
    done.set_width(bar.width() * fraction.clamp(0.0, 1.0));
    painter
        .with_clip_rect(done.intersect(painter.clip_rect()))
        .rect_filled(bar, corners, color);
}

/// The steps of a chunk's program: which are done, how far the running one is, and how long
/// each took. `now` is the time if the program is still running.
pub fn steps(ui: &mut egui::Ui, whole: &Task, now: Option<f64>) {
    let percent = (whole.fraction * 100.0).floor();
    let time = seconds(whole, now).map_or(String::new(), |s| {
        let word = if now.is_some() { "after" } else { "in" };
        format!(" {word} {}", duration(s))
    });
    let most = (ui.available_height() * 0.5).max(60.0);
    egui::CollapsingHeader::new(format!("Steps: {percent} %{time}"))
        .id_salt("steps")
        .default_open(true)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("step list")
                .max_height(most)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    rows(ui, &whole.steps, 0, now);
                });
        });
}

fn rows(ui: &mut egui::Ui, steps: &[Task], depth: usize, now: Option<f64>) {
    // Those without a weight are left out by the program's options.
    for step in steps.iter().filter(|step| step.weight > 0.0) {
        let (icon, color, text) = match step.state {
            TaskState::Finished if step.started.is_some() => {
                (icons::CHECK_CIRCLE_OUTLINE, theme::SUCCESS, theme::text())
            }
            TaskState::Running if now.is_some() => {
                (icons::PLAY_ARROW, theme::WARNING, theme::text())
            }
            // The program ended in it.
            TaskState::Running => (icons::ERROR_OUTLINE, theme::ERROR, theme::text()),
            TaskState::Finished | TaskState::Waiting => {
                (icons::RADIO_BUTTON_UNCHECKED, theme::weak(), theme::weak())
            }
        };
        ui.horizontal(|ui| {
            ui.add_space(16.0 * depth as f32);
            ui.label(RichText::new(icon).color(color));
            ui.label(RichText::new(&step.name).color(text));
            if step.state == TaskState::Running && step.total > 0 {
                let count = format!("{} of {}", step.done.min(step.total), step.total);
                ui.label(RichText::new(count).color(theme::weak()));
            }
            if let Some(seconds) = seconds(step, now) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(duration(seconds)).color(theme::weak()));
                });
            }
        });
        if step.state != TaskState::Waiting {
            rows(ui, &step.steps, depth + 1, now);
        }
    }
}

/// How long a task took, or has been running.
fn seconds(task: &Task, now: Option<f64>) -> Option<f64> {
    let ended = match task.state {
        TaskState::Finished => task.finished,
        _ => now,
    };
    Some((ended? - task.started?).max(0.0))
}

fn duration(seconds: f64) -> String {
    let whole = seconds as u64;
    match whole {
        0..60 => format!("{seconds:.1} s"),
        60..3600 => format!("{} min {:02} s", whole / 60, whole % 60),
        _ => format!("{} h {:02} min", whole / 3600, whole % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_cover_their_range() {
        assert_eq!(range(0, 40, 100), (0, 40));
        assert_eq!(range(2, 40, 100), (80, 20));
        assert_eq!(items(2, 40, 100).unwrap(), "80 to 99");
        assert_eq!(items(2, 4, 9).unwrap(), "8");
        assert_eq!(items(2, 1, 9), None);
    }

    #[test]
    fn a_nodes_progress_is_that_of_its_chunks() {
        use Status::{Running, Submitted, Success};
        assert_eq!(whole(&[Running], |_| None), None);
        assert_eq!(whole(&[Running], |_| Some(0.4)), Some(0.4));
        let chunks = [Success, Success, Running, Submitted];
        assert_eq!(whole(&chunks, |_| None), Some(0.5));
        assert_eq!(whole(&chunks, |_| Some(0.5)), Some(0.625));
    }

    #[test]
    fn durations_are_short() {
        assert_eq!(duration(3.21), "3.2 s");
        assert_eq!(duration(125.0), "2 min 05 s");
        assert_eq!(duration(3720.0), "1 h 02 min");
    }
}
