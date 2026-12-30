//! What a program and its watcher say to each other over the channel: one JSON object per
//! line, with a `type`. The program sends [`Report`]s, the watcher [`Command`]s.
//!
//! The first line is the program's [`Report::Hello`], carrying the token it was given and
//! the [`PROTOCOL`] it speaks; a watcher closes a connection that starts otherwise. Fields
//! are added, never changed in meaning: a change that old readers would misread takes a new
//! protocol number.

use std::time::Duration;

use av_system::progress::{Snapshot, State};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The version of this protocol.
pub const PROTOCOL: u32 = 1;

/// What a program sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Report {
    /// The first line.
    Hello {
        protocol: u32,
        token: String,
        program: String,
        pid: u32,
        machine: Machine,
    },
    /// A log record, as the program also writes it to its output.
    Log {
        time: f64,
        level: Level,
        message: String,
    },
    /// The program's progress, whenever it changed (a few times a second at most).
    Progress { task: Task },
    /// Resource use, at each sampling interval.
    Sample { sample: Sample },
}

/// What a watcher sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    /// How often to sample resource use from now on.
    Interval { interval: Interval },
}

/// How often resource use is sampled.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Interval {
    /// As upstream's Meshroom: every second at first, twice as long each time the samples
    /// would pass a hundred, so that a long run keeps about a hundred.
    #[default]
    Auto,
    /// At a fixed interval. The statistics file still keeps about a hundred samples.
    Every(Duration),
}

impl Interval {
    /// The shortest interval: CPU use is measured between two readings, which need about
    /// this much time between them to mean anything.
    pub const SHORTEST: Duration = Duration::from_millis(200);

    /// `auto`, or a number of seconds.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.eq_ignore_ascii_case("auto") {
            return Some(Self::Auto);
        }
        let seconds: f64 = text.parse().ok()?;
        Self::seconds(seconds)
    }

    fn seconds(seconds: f64) -> Option<Self> {
        (seconds.is_finite() && seconds > 0.0)
            .then(|| Self::Every(Duration::from_secs_f64(seconds).max(Self::SHORTEST)))
    }
}

impl std::fmt::Display for Interval {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auto => f.write_str("auto"),
            Self::Every(duration) => write!(f, "{}", duration.as_secs_f64()),
        }
    }
}

impl Serialize for Interval {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Auto => serializer.serialize_str("auto"),
            Self::Every(duration) => serializer.serialize_f64(duration.as_secs_f64()),
        }
    }
}

impl<'de> Deserialize<'de> for Interval {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Seconds(f64),
            Name(String),
        }
        let interval = match Written::deserialize(deserializer)? {
            Written::Seconds(seconds) => Self::seconds(seconds),
            Written::Name(name) => Self::parse(&name),
        };
        interval.ok_or_else(|| serde::de::Error::custom("expected \"auto\" or seconds"))
    }
}

/// The machine a program runs on, which does not change while it runs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    /// Logical cores.
    pub cores: usize,
    /// The highest frequency of a core, in MHz; 0 if unknown.
    pub cpu_frequency: u64,
    /// Installed memory and swap, in bytes.
    pub memory: u64,
    pub swap: u64,
}

/// Resource use at one moment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    /// Seconds since the Unix epoch.
    pub time: f64,
    /// The use of each logical core, in percent.
    pub cpu: Vec<f32>,
    /// Memory and swap in use on the machine, in bytes.
    pub memory: u64,
    pub swap: u64,
    /// The program itself.
    pub process: ProcessSample,
    /// The GPUs the program computes on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gpus: Vec<GpuSample>,
}

/// One process's resource use.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessSample {
    /// CPU use, in percent of one core: 400 is four cores busy.
    pub cpu: f32,
    /// Resident memory, in bytes.
    pub memory: u64,
    /// Virtual memory, in bytes.
    pub virtual_memory: u64,
}

/// A GPU's use. What the platform cannot tell is left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuSample {
    pub name: String,
    /// How busy the whole device is, in percent, whoever keeps it busy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy: Option<f32>,
    /// Bytes this program's own allocations take on the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allocated: Option<u64>,
    /// Bytes the program holds on the device: its allocations and the room kept for more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserved: Option<u64>,
    /// The device's memory, in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<u64>,
}

/// Where a task is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskState {
    Waiting,
    Running,
    Finished,
}

/// A task and its steps, see [`av_system::progress`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub name: String,
    pub weight: f64,
    pub state: TaskState,
    /// Items counted, and how many there are; both left out for a task that does not count.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub done: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub total: u64,
    /// When it was started and finished, in seconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<f64>,
    /// From 0 to 1.
    pub fraction: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Task>,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

impl Task {
    /// The innermost running steps, from the outermost down: what the program is doing now.
    pub fn running(&self) -> Vec<&Task> {
        let mut path = Vec::new();
        let mut task = self;
        while let Some(step) = task.steps.iter().find(|s| s.state == TaskState::Running) {
            path.push(step);
            task = step;
        }
        path
    }
}

impl From<&Snapshot> for Task {
    fn from(snapshot: &Snapshot) -> Self {
        Self {
            name: snapshot.name.clone(),
            weight: snapshot.weight,
            state: match snapshot.state {
                State::Waiting => TaskState::Waiting,
                State::Running => TaskState::Running,
                State::Finished => TaskState::Finished,
            },
            done: snapshot.done,
            total: snapshot.total,
            started: snapshot.started,
            finished: snapshot.finished,
            fraction: snapshot.fraction,
            steps: snapshot.steps.iter().map(Task::from).collect(),
        }
    }
}

/// The level of a log record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Error,
    Warning,
    Info,
    Debug,
    Trace,
}

impl From<tracing::Level> for Level {
    fn from(level: tracing::Level) -> Self {
        match level {
            tracing::Level::ERROR => Self::Error,
            tracing::Level::WARN => Self::Warning,
            tracing::Level::INFO => Self::Info,
            tracing::Level::DEBUG => Self::Debug,
            tracing::Level::TRACE => Self::Trace,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip<T: Serialize + for<'de> Deserialize<'de>>(value: &T) -> (String, T) {
        let text = serde_json::to_string(value).unwrap();
        let back = serde_json::from_str(&text).unwrap();
        (text, back)
    }

    #[test]
    fn reports_are_tagged_lines() {
        let report = Report::Log {
            time: 1.5,
            level: Level::Warning,
            message: "careful".into(),
        };
        let (text, back) = round_trip(&report);
        assert_eq!(
            text,
            r#"{"type":"log","time":1.5,"level":"warning","message":"careful"}"#
        );
        assert_eq!(back, report);
    }

    #[test]
    fn intervals_are_auto_or_seconds() {
        let (text, back) = round_trip(&Command::Interval {
            interval: Interval::Auto,
        });
        assert_eq!(text, r#"{"type":"interval","interval":"auto"}"#);
        assert_eq!(
            back,
            Command::Interval {
                interval: Interval::Auto
            }
        );
        let every = Interval::Every(Duration::from_secs(2));
        assert_eq!(round_trip(&every).0, "2.0");
        assert_eq!(Interval::parse(" 2 "), Some(every));
        assert_eq!(Interval::parse("AUTO"), Some(Interval::Auto));
        assert_eq!(
            Interval::parse("0.01"),
            Some(Interval::Every(Interval::SHORTEST))
        );
        assert_eq!(Interval::parse("-1"), None);
        assert_eq!(Interval::parse("often"), None);
        assert!(serde_json::from_str::<Interval>("0").is_err());
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let text = r#"{"type":"sample","sample":{"time":1,"cpu":[1],"memory":2,"swap":0,
            "process":{"cpu":1,"memory":3,"virtualMemory":4},"future":true}}"#;
        let report: Report = serde_json::from_str(text).unwrap();
        let Report::Sample { sample } = report else {
            panic!("a sample")
        };
        assert_eq!(sample.process.memory, 3);
        assert!(sample.gpus.is_empty());
    }

    #[test]
    fn the_running_steps_are_found() {
        let progress = av_system::progress::Progress::new("p");
        let [a, b] = progress.steps([("a", 1.0), ("b", 1.0)]);
        a.finish();
        b.start();
        let [_x, y] = b.steps([("x", 1.0), ("y", 1.0)]);
        y.start();
        let task = Task::from(&progress.snapshot());
        let names: Vec<_> = task.running().iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["b", "y"]);
        assert_eq!(round_trip(&task).1, task);
    }
}
