//! Upstream's `StatViewer`: the CPU, memory and GPU use of the selected node's
//! chunk over time, from the `<chunk>.statistics` file written while it was
//! computed. Read again when the file changes. The interval the programs sample at is
//! chosen here.

use std::{
    path::PathBuf,
    time::{Duration, SystemTime},
};

use av_telemetry::Interval;
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use meshroom_core::{Status, chunk_file};
use serde_json::Value;

use crate::{model::Document, theme};

/// Upstream's colours for the cores, the last for their average.
const COLORS: [u32; 32] = [
    0xf44336, 0xe91e63, 0x9c27b0, 0x673ab7, 0x3f51b5, 0x2196f3, 0x03a9f4, 0x00bcd4, 0x009688,
    0x4caf50, 0x8bc34a, 0xcddc39, 0xffeb3b, 0xffc107, 0xff9800, 0xff5722, 0xb71c1c, 0x880E4F,
    0x4A148C, 0x311B92, 0x1A237E, 0x0D47A1, 0x01579B, 0x006064, 0x004D40, 0x1B5E20, 0x33691E,
    0x827717, 0xF57F17, 0xFF6F00, 0xE65100, 0xBF360C,
];

fn color(i: usize) -> Color32 {
    let [_, r, g, b] = COLORS[i % COLORS.len()].to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// What a statistics file holds, as upstream reads it.
#[derive(Debug, Default, PartialEq)]
pub struct Stats {
    pub version: f64,
    /// Minutes between two readings.
    pub minutes: f64,
    /// When each reading was taken, in minutes from the first: readings are as far apart
    /// as the interval only while it does not change.
    pub times: Vec<f64>,
    pub cpu_frequency: f64,
    /// By core.
    pub cpus: Vec<Vec<f64>>,
    /// Percent of the memory.
    pub ram: Vec<f64>,
    /// In GB; 0 if unknown.
    pub ram_total: f64,
    pub gpu_name: String,
    /// In MB.
    pub gpu_memory_total: f64,
    pub gpu_used: Vec<f64>,
    pub gpu_memory_used: Vec<f64>,
    pub gpu_temperature: Vec<f64>,
}

impl Stats {
    pub fn parse(text: &str) -> Result<Self, String> {
        let json: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let number = |v: Option<&Value>, default: f64| v.and_then(as_number).unwrap_or(default);
        let computer = &json["computer"];
        let curves = &computer["curves"];
        let curve = |name: &str| -> Vec<f64> {
            curves[name]
                .as_array()
                .map(|values| values.iter().map(|v| as_number(v).unwrap_or(0.0)).collect())
                .unwrap_or_default()
        };
        let cpus = (0..)
            .map(|i| {
                curves
                    .get(format!("cpuUsage.{i}"))
                    .map(|_| curve(&format!("cpuUsage.{i}")))
            })
            .take_while(Option::is_some)
            .flatten()
            .collect();
        let times: Vec<f64> = json["times"]
            .as_array()
            .map(|t| t.iter().filter_map(as_number).collect())
            .unwrap_or_default();
        let first = times.first().copied().unwrap_or(0.0);
        Ok(Self {
            times: times.iter().map(|t| (t - first) / 60.0).collect(),
            version: number(json.get("fileVersion"), 0.0),
            minutes: number(json.get("interval"), 30.0) / 60.0,
            cpu_frequency: number(computer.get("cpuFreq"), -1.0),
            cpus,
            ram: curve("ramUsage"),
            ram_total: number(computer.get("ramTotal"), -1.0),
            gpu_name: computer["gpuName"].as_str().unwrap_or_default().to_owned(),
            gpu_memory_total: number(computer.get("gpuMemoryTotal"), 0.0),
            gpu_used: curve("gpuUsed"),
            gpu_memory_used: curve("gpuMemoryUsed"),
            gpu_temperature: curve("gpuTemperature"),
        })
    }

    /// When reading `i` was taken, in minutes: from the file's times where it has them
    /// all, or else as upstream draws it, one interval after the other.
    fn minute(&self, i: usize, count: usize) -> f64 {
        match self.times.get(i) {
            Some(&time) if self.times.len() == count => time,
            _ => i as f64 * self.minutes,
        }
    }

    /// The readings of a curve against minutes; one reading is drawn as a
    /// segment one interval long, as upstream.
    fn points(&self, values: &[f64], scale: f64) -> Vec<[f64; 2]> {
        match values {
            [] => Vec::new(),
            [one] => vec![[0.0, one * scale], [self.minutes, one * scale]],
            _ => values
                .iter()
                .enumerate()
                .map(|(i, v)| [self.minute(i, values.len()), v * scale])
                .collect(),
        }
    }

    /// The cores' mean at each reading, over the cores that have it.
    fn average(&self) -> Vec<f64> {
        let longest = self.cpus.iter().map(Vec::len).max().unwrap_or(0);
        (0..longest)
            .map(|i| {
                let values: Vec<f64> = self.cpus.iter().filter_map(|c| c.get(i).copied()).collect();
                values.iter().sum::<f64>() / values.len() as f64
            })
            .collect()
    }
}

/// A number, or a number written as text, as upstream's GPU readings are (`nvidia-smi`
/// prints them).
fn as_number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

/// The intervals offered, besides upstream's.
const INTERVALS: [f64; 6] = [0.5, 1.0, 2.0, 5.0, 10.0, 30.0];

/// Chooses how often the programs sample; says whether it changed.
fn sampling(ui: &mut egui::Ui, interval: &mut Interval) -> bool {
    let name = |interval: &Interval| match interval {
        Interval::Auto => "Auto".to_owned(),
        Interval::Every(every) => format!("{} s", every.as_secs_f64()),
    };
    let before = *interval;
    egui::ComboBox::from_id_salt("statistics sampling")
        .selected_text(name(interval))
        .show_ui(ui, |ui| {
            ui.selectable_value(interval, Interval::Auto, "Auto")
                .on_hover_text("As upstream: every second, less often as the run gets longer");
            for seconds in INTERVALS {
                let every = Interval::Every(Duration::from_secs_f64(seconds));
                ui.selectable_value(interval, every, name(&every));
            }
        })
        .response
        .on_hover_text(
            "How often the programs sample their resource use, running ones included. \
             The statistics file keeps about a hundred samples whatever the interval.",
        );
    *interval != before
}

#[derive(Default)]
pub struct Statistics {
    chunk: usize,
    /// What was read: the file, when it was changed, and what it holds.
    read: Option<(PathBuf, Option<SystemTime>, Result<Stats, String>)>,
}

impl Statistics {
    /// Shows a chunk's statistics; the Task Manager picks one too.
    pub fn select_chunk(&mut self, chunk: usize) {
        self.chunk = chunk;
    }

    /// Shows the statistics of the selected node's chunk, and the sampling interval;
    /// says whether that changed.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        selected: Option<usize>,
        interval: &mut Interval,
    ) -> bool {
        let node = selected.and_then(|i| document.nodes.get(i));
        let mut changed = false;
        let Some((node, folder)) = node.and_then(|n| Some((n, n.folder.as_ref()?))) else {
            ui.horizontal(|ui| {
                ui.label("Sampling");
                changed = sampling(ui, interval);
            });
            hint(ui, "Select a computed node to see its statistics");
            return changed;
        };
        let chunks = node.status.chunks.len().max(1);
        self.chunk = self.chunk.min(chunks - 1);
        ui.horizontal(|ui| {
            ui.label(&node.label);
            if chunks > 1 {
                ui.label("chunk");
                ui.add(egui::DragValue::new(&mut self.chunk).range(0..=chunks - 1));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                changed = sampling(ui, interval);
                ui.label("Sampling");
            });
        });
        let Some(file) = chunk_file(folder, self.chunk, "statistics") else {
            self.read = None;
            hint(ui, "No statistics for this chunk yet");
            return changed;
        };
        let modified = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        let fresh = self
            .read
            .as_ref()
            .is_some_and(|(read, when, _)| *read == file && *when == modified);
        if !fresh {
            let stats = std::fs::read_to_string(&file)
                .map_err(|e| e.to_string())
                .and_then(|text| Stats::parse(&text))
                .map_err(|e| format!("{}: {e}", file.display()));
            self.read = Some((file, modified, stats));
        }
        let Some((_, _, stats)) = &self.read else {
            return changed;
        };
        let stats = match stats {
            Ok(stats) => stats,
            Err(error) => {
                ui.colored_label(theme::ERROR, error);
                return changed;
            }
        };
        // Upstream reads the file again every interval while it is written.
        let running = node.status.chunks.get(self.chunk) == Some(&Status::Running)
            || node.status.status == Status::Running;
        if running {
            let every = Duration::from_secs_f64((stats.minutes * 60.0).clamp(1.0, 60.0));
            ui.ctx().request_repaint_after(every);
        }
        if stats.version <= 0.0 {
            hint(ui, "No statistics in this file");
            return changed;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| charts(ui, stats));
        changed
    }
}

fn charts(ui: &mut egui::Ui, stats: &Stats) {
    let height = (ui.available_width() / 2.0).max(120.0);
    let count = stats.cpus.first().map_or(0, Vec::len);
    let span = match count {
        0 | 1 => stats.minutes,
        _ => stats.minute(count - 1, count),
    };
    let plot = |id: &str, y: &str| {
        Plot::new(id.to_owned())
            .height(height)
            .x_axis_label("Minutes")
            .y_axis_label(y.to_owned())
            .include_x(0.0)
            .include_x(span)
            .include_y(0.0)
            .include_y(100.0)
            .allow_scroll(false)
            .legend(
                Legend::default()
                    .text_style(egui::TextStyle::Small)
                    .follow_insertion_order(true),
            )
    };

    title(
        ui,
        &format!(
            "CPU: {} cores, {}MHz",
            stats.cpus.len(),
            stats.cpu_frequency
        ),
    );
    plot("statistics cpu", "%").show(ui, |plot| {
        for (i, core) in stats.cpus.iter().enumerate() {
            let line = Line::new(format!("CPU{i}"), PlotPoints::from(stats.points(core, 1.0)));
            plot.line(line.color(color(i)));
        }
        let average = stats.points(&stats.average(), 1.0);
        plot.line(
            Line::new("AVERAGE", PlotPoints::from(average))
                .color(color(COLORS.len() - 1))
                .width(2.0),
        );
    });

    // Without the total, upstream names the highest reading, a percentage, in GB.
    let ram_title = if stats.ram_total > 0.0 {
        format!("RAM: {}GB", stats.ram_total)
    } else {
        let peak = stats.ram.iter().copied().fold(0.0, f64::max);
        format!("RAM Max Peak: {peak}%")
    };
    title(ui, &ram_title);
    plot("statistics ram", "%").show(ui, |plot| {
        let line = Line::new(
            ram_title.clone(),
            PlotPoints::from(stats.points(&stats.ram, 1.0)),
        );
        plot.line(line.color(color(10)));
    });

    // Upstream collected no GPU information before version 2.
    if stats.version >= 2.0 {
        let gpu_title = if stats.gpu_name.is_empty() && stats.gpu_memory_total == 0.0 {
            "No GPU".to_owned()
        } else {
            format!("GPU: {}, {}MB", stats.gpu_name, stats.gpu_memory_total)
        };
        title(ui, &gpu_title);
        let ratio = if stats.gpu_memory_total > 0.0 {
            100.0 / stats.gpu_memory_total
        } else {
            1.0
        };
        plot("statistics gpu", "%, °C").show(ui, |plot| {
            plot.line(Line::new(
                "GPU",
                PlotPoints::from(stats.points(&stats.gpu_used, 1.0)),
            ));
            let memory = stats.points(&stats.gpu_memory_used, ratio);
            plot.line(Line::new("Memory", PlotPoints::from(memory)));
            let temperature = stats.points(&stats.gpu_temperature, 1.0);
            plot.line(Line::new("Temperature", PlotPoints::from(temperature)));
        });
    }
}

fn title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.vertical_centered(|ui| ui.label(RichText::new(text).strong()));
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
    fn reads_upstream_statistics() {
        let text = r#"{"fileVersion": 2.0, "interval": 30,
            "computer": {"cpuFreq": 4, "ramTotal": 24.0, "gpuName": "", "gpuMemoryTotal": 0,
              "curves": {"cpuUsage.0": [50.0, 30.0], "cpuUsage.1": [40.0, 10.0],
                         "ramUsage": [67.7, 70.0], "gpuUsed": [1, 2]}}}"#;
        let stats = Stats::parse(text).unwrap();
        assert_eq!(stats.cpus, [vec![50.0, 30.0], vec![40.0, 10.0]]);
        assert_eq!(stats.minutes, 0.5);
        assert_eq!(stats.average(), [45.0, 20.0]);
        assert_eq!(stats.points(&stats.ram, 1.0), [[0.0, 67.7], [0.5, 70.0]]);
        assert!(stats.gpu_temperature.is_empty());
        // One reading: a segment one interval long.
        assert_eq!(stats.points(&[3.0], 2.0), [[0.0, 6.0], [0.5, 6.0]]);
        assert!(Stats::parse("not json").is_err());
    }

    #[test]
    fn readings_are_placed_by_their_times() {
        // Sampled every 30 s, then every 2 minutes.
        let text = r#"{"fileVersion": 2.0, "interval": 120, "times": [100, 130, 250],
            "computer": {"gpuMemoryTotal": "8192", "curves": {"ramUsage": [1, 2, 3],
              "gpuMemoryUsed": ["1024", "2048", "x"]}}}"#;
        let stats = Stats::parse(text).unwrap();
        assert_eq!(
            stats.points(&stats.ram, 1.0),
            [[0.0, 1.0], [0.5, 2.0], [2.5, 3.0]]
        );
        // As upstream's GPU readings are written.
        assert_eq!(stats.gpu_memory_total, 8192.0);
        assert_eq!(stats.gpu_memory_used, [1024.0, 2048.0, 0.0]);
    }
}
