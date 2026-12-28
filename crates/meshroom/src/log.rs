//! The log of the selected node: while it is being computed the records its program sends,
//! otherwise its log file, both shown the same way. Above it the steps of the program.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use av_telemetry::{Level, Live, LogRecord, Task};
use eframe::egui::{self, Color32, FontId, RichText, TextFormat, text::LayoutJob};
use jiff::{Timestamp, tz::TimeZone};
use meshroom_core::{chunk_file, compute::Telemetry};

use crate::{chunks, icons, model::Document, theme};

/// The most of a log that is read: its end.
const BYTES: u64 = 16 << 20;

/// A row of text: a record's first line has its time and level.
#[derive(Clone, Debug, Default, PartialEq)]
struct Line {
    time: String,
    level: Option<Level>,
    text: String,
}

#[derive(Default)]
pub struct Log {
    chunk: usize,
    /// What `lines` were read from.
    read: Option<(PathBuf, usize)>,
    lines: Vec<Line>,
    /// The program's steps, as its statistics file has them.
    steps: Option<Task>,
    live: Records,
}

/// The records that a running program sent, as far as they were taken over.
#[derive(Default)]
struct Records {
    /// The node, its chunk and the program's process.
    of: Option<(String, usize, u32)>,
    taken: u64,
    lines: Vec<Line>,
}

impl Records {
    /// Takes over what is new. `false` if the program does not report, or not yet.
    fn update(&mut self, node: &str, chunk: usize, live: &Live, zone: &TimeZone) -> bool {
        if !live.greeted {
            return false;
        }
        let is_same = (self.of.as_ref())
            .is_some_and(|(n, c, pid)| n == node && (*c, *pid) == (chunk, live.pid));
        if !is_same {
            *self = Self {
                of: Some((node.to_owned(), chunk, live.pid)),
                ..Self::default()
            };
        }
        // The oldest records may be gone already.
        let new = usize::try_from(live.logged - self.taken).unwrap_or(usize::MAX);
        for record in &live.logs[live.logs.len().saturating_sub(new)..] {
            self.lines.extend(lines_of(record, zone));
        }
        self.taken = live.logged;
        true
    }
}

impl Log {
    /// Shows a chunk's log; the Task Manager picks one too.
    pub fn select_chunk(&mut self, chunk: usize) {
        self.chunk = chunk;
    }

    /// Reads the log file again when next shown.
    pub fn forget(&mut self) {
        self.read = None;
    }

    /// `telemetry` is that of the computation going on. Once it is over the file is read,
    /// which also has what a program printed otherwise, such as why it crashed.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        selected: Option<usize>,
        telemetry: Option<&Telemetry>,
    ) {
        let node = selected.and_then(|i| document.nodes.get(i));
        let Some((node, folder)) = node.and_then(|n| Some((n, n.folder.as_ref()?))) else {
            hint(ui, "Select a computed node to see its log");
            return;
        };
        let count = node.status.chunks.len().max(1);
        self.chunk = self.chunk.min(count - 1);
        ui.push_id("log", |ui| chunks::picker(ui, node, count, &mut self.chunk));
        let (records, chunk) = (&mut self.live, self.chunk);
        let sent = telemetry
            .and_then(|telemetry| {
                telemetry.with(&node.name, self.chunk, |live| {
                    records
                        .update(&node.name, chunk, live, &TimeZone::system())
                        .then(|| (live.progress.clone(), live.closed))
                })
            })
            .flatten();
        let is_live = sent.is_some();
        ui.horizontal(|ui| {
            ui.label(&node.label);
            if is_live {
                ui.label(RichText::new("live").color(theme::weak()))
                    .on_hover_text("As the program sends it");
            } else if ui
                .button(icons::with(icons::REFRESH, "Read again"))
                .clicked()
            {
                self.read = None;
            }
        });
        let key = (folder.clone(), self.chunk);
        if !is_live && self.read.as_ref() != Some(&key) {
            self.lines = chunk_file(folder, self.chunk, "log")
                .and_then(|file| tail(&file).ok())
                .unwrap_or_default();
            self.steps =
                chunk_file(folder, self.chunk, "statistics").and_then(|file| steps_of(&file));
            self.read = Some(key);
        }
        let (steps, now) = match &sent {
            Some((steps, closed)) => (steps.as_ref(), (!closed).then(now)),
            None => (self.steps.as_ref(), None),
        };
        if let Some(steps) = steps.filter(|task| !task.steps.is_empty()) {
            chunks::steps(ui, steps, now);
        }
        let lines = if is_live {
            &self.live.lines
        } else {
            &self.lines
        };
        if lines.is_empty() {
            hint(ui, "No log yet");
            return;
        }
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        let height = ui.text_style_height(&egui::TextStyle::Monospace);
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        egui::ScrollArea::both()
            .id_salt((folder, self.chunk))
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show_rows(ui, height, lines.len(), |ui, rows| {
                for line in &lines[rows] {
                    // One label a row: `show_rows` is told that a row is one
                    // line of text high.
                    ui.label(layout(line, &font));
                }
            });
    }
}

fn layout(line: &Line, font: &FontId) -> LayoutJob {
    let color = match line.level {
        Some(Level::Error) => theme::ERROR,
        Some(Level::Warning) => theme::WARNING,
        Some(Level::Debug | Level::Trace) => theme::weak(),
        Some(Level::Info) | None => theme::text(),
    };
    let mut job = LayoutJob::default();
    let mut append = |text: &str, color: Color32| {
        job.append(text, 0.0, TextFormat::simple(font.clone(), color));
    };
    if !line.time.is_empty() {
        append(&line.time, theme::weak());
        append("  ", color);
    }
    append(&line.text, color);
    job
}

/// The time of day, as short as it is useful.
fn time_text(time: Timestamp, zone: &TimeZone) -> String {
    let time = time.to_zoned_datetime(zone.clone());
    time.strftime("%H:%M:%S.%3f").to_string()
}

/// A row for each line of a record's message.
fn lines_of(record: &LogRecord, zone: &TimeZone) -> impl Iterator<Item = Line> {
    let time = Timestamp::from_microsecond((record.time * 1e6) as i64)
        .map(|time| time_text(time, zone))
        .unwrap_or_default();
    let mut time = Some(time);
    record.message.lines().map(move |text| Line {
        time: time.take().unwrap_or_default(),
        level: Some(record.level),
        text: text.to_owned(),
    })
}

/// The rows of a log file, by the port's programs (`2026-12-27T20:41:02.126991Z  INFO text`) or
/// upstream's (`[20:41:02.126991][info] text`, left as they are). The other rows belong to
/// the record before them.
fn parse(text: &str, zone: &TimeZone) -> Vec<Line> {
    let mut level = None;
    text.lines()
        .map(|line| {
            if let Some((time, record, text)) = ours(line) {
                level = Some(record);
                return Line {
                    time: time_text(time, zone),
                    level,
                    text: text.to_owned(),
                };
            }
            if let Some(found) = upstreams(line) {
                level = Some(found);
            }
            Line {
                time: String::new(),
                level,
                text: line.to_owned(),
            }
        })
        .collect()
}

fn ours(line: &str) -> Option<(Timestamp, Level, &str)> {
    let (time, rest) = line.split_once(' ')?;
    let time = time.parse().ok()?;
    let (level, text) = rest.trim_start().split_once(' ').unwrap_or((rest, ""));
    let level = match level {
        "ERROR" => Level::Error,
        "WARN" => Level::Warning,
        "INFO" => Level::Info,
        "DEBUG" => Level::Debug,
        "TRACE" => Level::Trace,
        _ => return None,
    };
    Some((time, level, text))
}

fn upstreams(line: &str) -> Option<Level> {
    let (_, rest) = line.strip_prefix('[')?.split_once("][")?;
    match rest.split_once(']')?.0 {
        "fatal" | "error" => Some(Level::Error),
        "warning" => Some(Level::Warning),
        "info" => Some(Level::Info),
        "debug" => Some(Level::Debug),
        "trace" => Some(Level::Trace),
        _ => None,
    }
}

fn now() -> f64 {
    Timestamp::now().as_microsecond() as f64 * 1e-6
}

/// The steps in a statistics file; upstream's have none.
fn steps_of(file: &Path) -> Option<Task> {
    let text = std::fs::read(file).ok()?;
    let mut json: serde_json::Value = serde_json::from_slice(&text).ok()?;
    serde_json::from_value(json.get_mut("progress")?.take()).ok()
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.centered_and_justified(|ui| {
        ui.label(RichText::new(text).color(theme::weak()));
    });
}

fn tail(path: &Path) -> std::io::Result<Vec<Line>> {
    let mut file = File::open(path)?;
    let skipped = file.metadata()?.len().saturating_sub(BYTES);
    file.seek(SeekFrom::Start(skipped))?;
    let mut bytes = Vec::new();
    file.take(BYTES).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    // The first line may be cut through.
    let text = match skipped {
        0 => &*text,
        _ => text.split_once('\n').map_or("", |(_, rest)| rest),
    };
    Ok(parse(text, &TimeZone::system()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(message: &str) -> LogRecord {
        LogRecord {
            // 2026-12-27T20:41:02.126991Z
            time: 1_798_404_062.126991,
            level: Level::Warning,
            message: message.into(),
        }
    }

    #[test]
    fn records_look_as_the_file_does() {
        let sent: Vec<Line> = lines_of(&record("two\n  lines"), &TimeZone::UTC).collect();
        let file = "2026-12-27T20:41:02.126991Z  WARN two\n  lines\n";
        assert_eq!(sent, parse(file, &TimeZone::UTC));
        assert_eq!(sent[0].time, "20:41:02.126");
        assert_eq!(
            (sent[1].time.as_str(), sent[1].text.as_str()),
            ("", "  lines")
        );
    }

    #[test]
    fn upstreams_levels_are_found() {
        let file = "[20:41:02.126991][error] no\nmore\n[20:41:02.126991][info] yes";
        let levels: Vec<_> = parse(file, &TimeZone::UTC)
            .iter()
            .map(|line| line.level.unwrap())
            .collect();
        assert_eq!(levels, [Level::Error, Level::Error, Level::Info]);
    }

    #[test]
    fn records_are_taken_over_once() {
        let mut live = Live::default();
        let mut records = Records::default();
        assert!(!records.update("A_1", 0, &live, &TimeZone::UTC));
        (live.greeted, live.pid) = (true, 1);
        live.logs = vec![record("a"), record("b")];
        live.logged = 2;
        for _ in 0..2 {
            assert!(records.update("A_1", 0, &live, &TimeZone::UTC));
            assert_eq!(records.lines.len(), 2);
        }
        // The listener let go of its oldest.
        live.logs = vec![record("b"), record("c")];
        live.logged = 3;
        records.update("A_1", 0, &live, &TimeZone::UTC);
        let texts: Vec<_> = records.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["a", "b", "c"]);
        // Computed again, by another process.
        live.pid = 2;
        live.logged = 2;
        records.update("A_1", 0, &live, &TimeZone::UTC);
        assert_eq!(records.lines.len(), 2);
    }
}
