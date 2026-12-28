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
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::protocol::{GpuSample, ProcessSample};

    fn machine() -> Machine {
        Machine {
            cores: 2,
            cpu_frequency: 3000,
            memory: 8 << 30,
            swap: 0,
        }
    }

    fn sample(time: f64) -> Sample {
        Sample {
            time,
            cpu: vec![10.0, 30.0],
            memory: 2 << 30,
            swap: 0,
            process: ProcessSample {
                cpu: 150.0,
                memory: 1 << 30,
                virtual_memory: 4 << 30,
            },
            gpus: Vec::new(),
        }
    }

    #[test]
    fn a_hundred_samples_are_kept_as_upstream() {
        let mut file = StatisticsFile::new("x".into(), machine(), 0.0);
        for second in 0..=100 {
            assert!(file.push(&sample(second as f64)));
        }
        // The 101st halved them.
        assert_eq!(file.samples.len(), 51);
        assert_eq!(file.interval(), 2.0);
        assert_eq!(file.samples[1].time, 2.0);
        // Too early now.
        assert!(!file.push(&sample(101.0)));
        assert!(file.push(&sample(102.0)));
    }

    #[test]
    fn a_fixed_interval_is_kept_up_to_the_files() {
        let mut file = StatisticsFile::new("x".into(), machine(), 0.0);
        file.set_interval(Interval::Every(Duration::from_millis(250)));
        assert_eq!(file.interval(), 1.0);
        file.set_interval(Interval::Every(Duration::from_secs(5)));
        assert_eq!(file.interval(), 5.0);
        assert!(file.push(&sample(0.0)));
        assert!(!file.push(&sample(2.0)));
        assert!(file.push(&sample(4.9)));
    }

    #[test]
    fn the_file_has_upstreams_layout() {
        let mut file = StatisticsFile::new("x".into(), machine(), 10.0);
        let mut with_gpu = sample(11.0);
        with_gpu.gpus.push(GpuSample {
            name: "Apple M4 Pro".into(),
            busy: Some(40.0),
            allocated: Some(1 << 20),
            reserved: Some(2 << 20),
            memory: Some(1 << 30),
        });
        file.push(&with_gpu);
        let json = file.to_json(13.5);
        assert_eq!(json["fileVersion"], 2.0);
        let computer = &json["computer"];
        assert_eq!(computer["nbCores"], 2);
        assert_eq!(computer["ramTotal"], 8.0);
        assert_eq!(computer["gpuName"], "Apple M4 Pro");
        assert_eq!(computer["gpuMemoryTotal"], 1024.0);
        assert_eq!(computer["curves"]["cpuUsage.1"], json!([30.0]));
        assert_eq!(computer["curves"]["ramUsage"], json!([25.0]));
        assert_eq!(computer["curves"]["gpuUsed"], json!([40.0]));
        assert_eq!(computer["curves"]["gpuMemoryUsed"], json!([2.0]));
        assert_eq!(json["process"]["duration"], 3.5);
        assert_eq!(json["process"]["curves"]["memory_percent"], json!([12.5]));
        assert_eq!(json["times"], json!([11.0]));
        assert_eq!(json["interval"], 1.0);
        assert_eq!(json["maxPoints"], 100);
    }

    #[test]
    fn without_a_gpu_there_are_no_gpu_curves() {
        let mut file = StatisticsFile::new("x".into(), machine(), 0.0);
        file.push(&sample(0.0));
        let json = file.to_json(0.0);
        assert!(json["computer"]["curves"].get("gpuUsed").is_none());
        assert_eq!(json["computer"]["gpuName"], "");
    }

    #[test]
    fn the_file_is_replaced_whole() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/tests/av-telemetry")
            .join(format!("statistics-{}", std::process::id()));
        let path = folder.join("0.statistics");
        let mut file = StatisticsFile::new(path.clone(), machine(), 0.0);
        file.push(&sample(0.0));
        file.write(1.0).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n    \"fileVersion\": 2.0"), "{text}");
        let names: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
        assert_eq!(names.len(), 1, "no file left from writing");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
