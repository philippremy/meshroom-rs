//! The log of the selected node, read when it is selected.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use eframe::egui::{self, RichText};
use meshroom_core::chunk_file;

use crate::{icons, model::Document, theme};

/// The most of a log that is read: its end.
const BYTES: u64 = 16 << 20;

#[derive(Default)]
pub struct Log {
    chunk: usize,
    /// What `lines` were read from.
    read: Option<(PathBuf, usize)>,
    lines: Vec<String>,
}

impl Log {
    /// Shows a chunk's log; the Task Manager picks one too.
    pub fn select_chunk(&mut self, chunk: usize) {
        self.chunk = chunk;
    }

    /// Reads the log again when next shown.
    pub fn forget(&mut self) {
        self.read = None;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, document: &Document, selected: Option<usize>) {
        let node = selected.and_then(|i| document.nodes.get(i));
        let Some((node, folder)) = node.and_then(|n| Some((n, n.folder.as_ref()?))) else {
            hint(ui, "Select a computed node to see its log");
            return;
        };
        let chunks = node.status.chunks.len().max(1);
        self.chunk = self.chunk.min(chunks - 1);
        ui.horizontal(|ui| {
            ui.label(&node.label);
            if chunks > 1 {
                ui.label("chunk");
                ui.add(egui::DragValue::new(&mut self.chunk).range(0..=chunks - 1));
            }
            if ui
                .button(icons::with(icons::REFRESH, "Read again"))
                .clicked()
            {
                self.forget();
            }
        });
        let key = (folder.clone(), self.chunk);
        if self.read.as_ref() != Some(&key) {
            self.lines = chunk_file(folder, self.chunk, "log")
                .and_then(|file| tail(&file).ok())
                .unwrap_or_default();
            self.read = Some(key);
        }
        if self.lines.is_empty() {
            hint(ui, "No log yet");
            return;
        }
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        let height = ui.text_style_height(&egui::TextStyle::Monospace);
        egui::ScrollArea::both()
            .id_salt((folder, self.chunk))
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show_rows(ui, height, self.lines.len(), |ui, rows| {
                for line in &self.lines[rows] {
                    let color = if line.contains("[error]") || line.contains("[fatal]") {
                        theme::ERROR
                    } else if line.contains("[warning]") {
                        theme::WARNING
                    } else {
                        theme::text()
                    };
                    // One label a row: `show_rows` is told that a row is one
                    // line of text high.
                    ui.label(RichText::new(line).monospace().color(color));
                }
            });
    }
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.centered_and_justified(|ui| {
        ui.label(RichText::new(text).color(theme::weak()));
    });
}

fn tail(path: &Path) -> std::io::Result<Vec<String>> {
    let mut file = File::open(path)?;
    let skipped = file.metadata()?.len().saturating_sub(BYTES);
    file.seek(SeekFrom::Start(skipped))?;
    let mut bytes = Vec::new();
    file.take(BYTES).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    // The first line may be cut through.
    let lines = text.lines().skip(usize::from(skipped > 0));
    Ok(lines.map(str::to_owned).collect())
}
