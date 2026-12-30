//! Upstream Meshroom's `<chunk>.statistics` file (`meshroom/core/stats.py`, file version 2):
//! samples taken while a chunk computes, about a hundred of them however long it runs.
//!
//! Upstream samples every second and, when the samples pass a hundred, drops every other one
//! and samples half as often. [`StatisticsFile`] keeps that rule whatever the sampling
//! interval: a sample comes in only once the file's interval has passed since the last one.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::protocol::{Interval, Machine, Sample, Task};

const FILE_VERSION: f64 = 2.0;
const MAX_POINTS: usize = 100;
const GB: f64 = 1024.0 * 1024.0 * 1024.0;
const MB: f64 = 1024.0 * 1024.0;

/// The samples of one chunk, as upstream writes them.
pub struct StatisticsFile {
    path: PathBuf,
    machine: Machine,
    started: f64,
    /// Seconds between two samples of the file.
    interval: f64,
    samples: Vec<Sample>,
    progress: Option<Task>,
}

impl StatisticsFile {
    pub fn new(path: PathBuf, machine: Machine, started: f64) -> Self {
        Self {
            path,
            machine,
            started,
            interval: 1.0,
            samples: Vec::new(),
            progress: None,
        }
    }

    /// The program's steps, written with the samples as `progress`, which upstream's files
    /// have not: to be seen after the program ended.
    pub fn set_progress(&mut self, progress: Task) {
        self.progress = Some(progress);
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Seconds between two samples of the file; how long to wait when sampling is
    /// [`Interval::Auto`].
    pub fn interval(&self) -> f64 {
        self.interval
    }

    /// Follows a change of the sampling interval: the file never samples more often.
    pub fn set_interval(&mut self, interval: Interval) {
        if let Interval::Every(every) = interval {
            self.interval = self.interval.max(every.as_secs_f64());
        }
    }

    /// Takes a sample if the file's interval has passed since the last one; says whether it
    /// did.
    pub fn push(&mut self, sample: &Sample) -> bool {
        // Sampling is not exact: a quarter of the interval early still counts.
        if let Some(last) = self.samples.last()
            && sample.time - last.time < 0.75 * self.interval
        {
            return false;
        }
        self.samples.push(sample.clone());
        if self.samples.len() > MAX_POINTS {
            let kept = self.samples.iter().step_by(2).cloned().collect();
            self.samples = kept;
            self.interval *= 2.0;
        }
        true
    }

    /// What upstream's `Statistics.toDict` gives.
    pub fn to_json(&self, ended: f64) -> Value {
        let percent = |part: u64, whole: u64| {
            if whole == 0 {
                0.0
            } else {
                100.0 * part as f64 / whole as f64
            }
        };
        let mut computer = Map::new();
        let curve = |values: Vec<Value>| Value::Array(values);
        let cores = self.samples.iter().map(|s| s.cpu.len()).max().unwrap_or(0);
        for core in 0..cores {
            let values = self
                .samples
                .iter()
                .map(|s| json!(s.cpu.get(core).copied().unwrap_or(0.0)))
                .collect();
            computer.insert(format!("cpuUsage.{core}"), curve(values));
        }
        let machine = &self.machine;
        let each = |f: &dyn Fn(&Sample) -> Value| curve(self.samples.iter().map(f).collect());
        computer.insert(
            "ramUsage".into(),
            each(&|s| json!(percent(s.memory, machine.memory))),
        );
        computer.insert(
            "swapUsage".into(),
            each(&|s| json!(percent(s.swap, machine.swap))),
        );
        computer.insert("vramUsage".into(), each(&|_| json!(0)));
        let gpu = self.samples.iter().find_map(|s| s.gpus.first());
        if gpu.is_some() {
            let first = |s: &Sample| s.gpus.first().cloned().unwrap_or_default();
            computer.insert(
                "gpuUsed".into(),
                each(&|s| json!(first(s).busy.unwrap_or(0.0))),
            );
            computer.insert(
                "gpuMemoryUsed".into(),
                each(&|s| json!(first(s).reserved.unwrap_or(0) as f64 / MB)),
            );
            computer.insert(
                "gpuMemoryAllocated".into(),
                each(&|s| json!(first(s).allocated.unwrap_or(0) as f64 / MB)),
            );
        }
        let process_curves = json!({
            "cpu_percent": each(&|s| json!(s.process.cpu)),
            "memory_info.rss": each(&|s| json!(s.process.memory)),
            "memory_info.vms": each(&|s| json!(s.process.virtual_memory)),
            "memory_percent": each(&|s| json!(percent(s.process.memory, machine.memory))),
        });
        let mut file = json!({
            "fileVersion": FILE_VERSION,
            "computer": {
                "nbCores": machine.cores,
                "cpuFreq": machine.cpu_frequency,
                "ramTotal": machine.memory as f64 / GB,
                "ramAvailable": 0,
                "vramAvailable": 0,
                "swapAvailable": 0,
                "gpuMemoryTotal": gpu.and_then(|g| g.memory).map_or(0.0, |m| m as f64 / MB),
                "gpuName": gpu.map_or("", |g| g.name.as_str()),
                "curves": computer,
            },
            "process": {
                "duration": (ended - self.started).max(0.0),
                "curves": process_curves,
                "openFiles": {},
            },
            "times": self.samples.iter().map(|s| s.time).collect::<Vec<_>>(),
            "interval": self.interval,
            "maxPoints": MAX_POINTS,
        });
        if let Some(progress) = &self.progress {
            file["progress"] = json!(progress);
        }
        file
    }

    /// Writes the file whole, through a file of its own that is renamed, so that a reader
    /// never sees half of it.
    pub fn write(&self, ended: f64) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut text = Vec::new();
        let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
        let mut serializer = serde_json::Serializer::with_formatter(&mut text, formatter);
        self.to_json(ended).serialize(&mut serializer)?;
        let mut writing = self.path.clone().into_os_string();
        writing.push(format!(".writing.{}", std::process::id()));
        std::fs::write(&writing, text)?;
        std::fs::rename(&writing, &self.path)
    }
}

#[cfg(test)]
#[path = "../tests/unit/statistics.rs"]
mod tests;
