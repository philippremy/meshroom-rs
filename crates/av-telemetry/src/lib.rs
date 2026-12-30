//! What a running program tells whoever runs it: how far it has come, the resources it uses
//! and its log, while it runs.
//!
//! Every program reports the same way, through `av-cli` (which starts reporting) and the
//! `alicevision` binary's `main` (which finishes it):
//!
//! - **Progress** is the tree of [`av_system::progress`]: the program's whole, split into
//!   weighted steps that count items, so that a watcher shows both how far the whole is and
//!   what the program is doing now.
//! - **Resource use** is sampled on a thread of its own ([`sample`]): the machine's CPU cores,
//!   memory and swap, the program's CPU and memory, and each GPU it computes on, through a
//!   [`GpuProbe`] that the crate driving the GPU registers.
//! - **The statistics file** of upstream's Meshroom ([`statistics`]) is written from those
//!   samples when [`STATISTICS_VARIABLE`] names it, so that upstream's Meshroom, and ours
//!   for programs that do not report, read the same thing.
//! - **The channel** ([`protocol`]) carries all of it, and the log, to a watcher that set
//!   [`TELEMETRY_VARIABLE`]: JSON lines over a loopback TCP connection, which also carries
//!   the watcher's commands back, such as a new sampling interval.
//!
//! Without these variables nothing runs, and a program behaves as upstream's. A watcher
//! (Meshroom) uses [`Listener`] to receive, and [`Watch`] to sample, as upstream does, a
//! program that never says hello.

pub mod listener;
pub mod program;
pub mod protocol;
pub mod sample;
pub mod statistics;
pub mod watch;

pub use listener::{Listener, Live, LogRecord, SharedInterval};
pub use program::{Endpoint, LogLayer, finish, start};
pub use protocol::{GpuSample, Interval, Level, Machine, Sample, Task, TaskState};
pub use sample::{GpuProbe, watch_gpu};
pub use watch::Watch;

/// The watcher to report to: `address/token`, the address on the loopback interface.
pub const TELEMETRY_VARIABLE: &str = "ALICEVISION_TELEMETRY";
/// The statistics file to write, in upstream's format.
pub const STATISTICS_VARIABLE: &str = "ALICEVISION_STATISTICS";
/// The sampling interval to start with: `auto` (upstream's, the default) or seconds.
pub const INTERVAL_VARIABLE: &str = "ALICEVISION_STATISTICS_INTERVAL";

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::program::{Settings, start_with};

    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(10), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A program reports to a listener in this same process: hello, logs, progress,
    /// samples, an interval change, and the statistics file at the end.
    #[test]
    fn a_program_reports_to_its_listener() {
        let notified = Arc::new(AtomicUsize::new(0));
        let counter = notified.clone();
        let listener = Listener::start(Interval::Auto, move || {
            counter.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
        let endpoint = listener.expect("token-1");
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/tests/av-telemetry")
            .join(format!("report-{}", std::process::id()));
        let statistics = folder.join("0.statistics");
        let layer = start_with(
            "test",
            Settings {
                endpoint: Some(endpoint),
                statistics: Some(statistics.clone()),
                interval: Interval::Every(Duration::from_millis(200)),
            },
        )
        .expect("a layer for the logs");
        use tracing_subscriber::layer::SubscriberExt;
        let subscriber = tracing_subscriber::registry().with(layer);
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(views = 3, "careful");
        });
        let [load, work] = av_system::progress::root().steps([("Load", 1.0), ("Work", 3.0)]);
        load.start().finish();
        work.start().set_total(4);
        work.add(2);

        wait_for("hello", || listener.greeted("token-1"));
        wait_for("progress and samples", || {
            listener
                .with("token-1", |live| {
                    live.samples.len() >= 2
                        && live
                            .progress
                            .as_ref()
                            .is_some_and(|p| (p.fraction - 0.625).abs() < 1e-9)
                })
                .unwrap()
        });
        listener.set_interval(Interval::Every(Duration::from_secs(5)));
        // The command goes over the socket, then through the program's thread.
        std::thread::sleep(Duration::from_millis(300));
        finish();
        wait_for("closed", || listener.with("token-1", |l| l.closed).unwrap());
        listener
            .with("token-1", |live| {
                assert_eq!(live.program, "test");
                assert_eq!(live.pid, std::process::id());
                assert!(live.machine.cores >= 1);
                assert_eq!((live.logs.len(), live.logged), (1, 1));
                assert_eq!(live.logs[0].message, "careful views=3");
                let progress = live.progress.as_ref().unwrap();
                assert_eq!(progress.running()[0].name, "Work");
            })
            .unwrap();
        assert!(notified.load(Ordering::Relaxed) > 0);
        let file: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&statistics).unwrap()).unwrap();
        assert_eq!(file["fileVersion"], 2.0);
        assert_eq!(
            file["interval"], 5.0,
            "the listener's interval reached the program"
        );
        let steps = &file["progress"]["steps"];
        assert!(steps[0]["finished"].as_f64() >= steps[0]["started"].as_f64());
        assert_eq!(steps[1]["state"], "running");
        assert!(file["process"]["duration"].as_f64().unwrap() > 0.0);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_stranger_is_turned_away() {
        let listener = Listener::start(Interval::Auto, || {}).unwrap();
        let endpoint = listener.expect("known");
        let mut stream = std::net::TcpStream::connect(endpoint.address).unwrap();
        use std::io::{Read, Write};
        let hello = r#"{"type":"hello","protocol":1,"token":"unknown","program":"x","pid":1,"machine":{"cores":1,"cpuFrequency":0,"memory":0,"swap":0}}"#;
        stream.write_all(hello.as_bytes()).unwrap();
        stream.write_all(b"\n").unwrap();
        let mut rest = Vec::new();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        // Closed without a word.
        assert_eq!(stream.read_to_end(&mut rest).unwrap(), 0);
        assert!(!listener.greeted("known"));
    }

    #[test]
    fn a_held_watch_writes_only_when_finished() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/tests/av-telemetry")
            .join(format!("held-{}", std::process::id()));
        let interval = || Arc::new(std::sync::Mutex::new(Interval::Every(Interval::SHORTEST)));
        let (kept, dropped) = (folder.join("0.statistics"), folder.join("1.statistics"));
        let watch = Watch::held(std::process::id(), kept.clone(), interval());
        let cancelled = Watch::held(std::process::id(), dropped.clone(), interval());
        std::thread::sleep(Duration::from_millis(400));
        assert!(!kept.exists(), "held: nothing written yet");
        // A short process that never reported: its file at the end.
        watch.finish();
        assert!(kept.exists());
        // A process that reported: it writes its own.
        cancelled.cancel();
        assert!(!dropped.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_process_is_watched_from_outside() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/tests/av-telemetry")
            .join(format!("watch-{}", std::process::id()));
        let path = folder.join("0.statistics");
        let interval = Arc::new(std::sync::Mutex::new(Interval::Every(Interval::SHORTEST)));
        let watch = Watch::start(std::process::id(), path.clone(), interval);
        std::thread::sleep(Duration::from_millis(700));
        watch.finish();
        let file: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        // The file keeps one a second.
        assert!(!file["times"].as_array().unwrap().is_empty());
        assert!(file["computer"]["curves"].get("gpuUsed").is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
