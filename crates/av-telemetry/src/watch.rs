//! Sampling a program from outside, as upstream's Meshroom does, for programs that do not
//! report themselves: upstream's, other plugins' and `CommandLineNode`s.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::listener::SharedInterval;
use crate::protocol::Interval;
use crate::sample::{Sampler, now};
use crate::statistics::StatisticsFile;

/// Samples a process into a statistics file until finished.
pub struct Watch {
    stop: Arc<AtomicBool>,
    /// Whether to write the file once more when stopped.
    write: Arc<AtomicBool>,
    /// Whether to keep the samples without writing them, until released.
    held: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    /// Samples process `pid`, as often as `interval` says, into the file at `path`. Its
    /// GPUs are not known from outside.
    pub fn start(pid: u32, path: PathBuf, interval: SharedInterval) -> Self {
        Self::new(pid, path, interval, false)
    }

    /// [`start`](Self::start), but writes nothing until [released](Self::release) or
    /// [finished](Self::finish): for a process that may yet write the file itself.
    pub fn held(pid: u32, path: PathBuf, interval: SharedInterval) -> Self {
        Self::new(pid, path, interval, true)
    }

    fn new(pid: u32, path: PathBuf, interval: SharedInterval, held: bool) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let write = Arc::new(AtomicBool::new(true));
        let held = Arc::new(AtomicBool::new(held));
        let flags = (stop.clone(), write.clone(), held.clone());
        let thread = thread::Builder::new()
            .name("statistics".into())
            .spawn(move || watch(pid, path, &interval, &flags.0, &flags.1, &flags.2))
            .ok();
        Self {
            stop,
            write,
            held,
            thread,
        }
    }

    /// Writes the samples from now on.
    pub fn release(&self) {
        self.held.store(false, Ordering::Relaxed);
    }

    /// Writes the file a last time, with how long the process ran.
    pub fn finish(mut self) {
        self.end(true);
    }

    /// Stops without writing again: the process writes the file itself after all.
    pub fn cancel(mut self) {
        self.end(false);
    }

    fn end(&mut self, write: bool) {
        self.write.store(write, Ordering::Relaxed);
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.end(true);
    }
}

fn watch(
    pid: u32,
    path: PathBuf,
    interval: &SharedInterval,
    stop: &AtomicBool,
    write: &AtomicBool,
    held: &AtomicBool,
) {
    let mut sampler = Sampler::of_process(pid);
    let started = now();
    let mut file = StatisticsFile::new(path, sampler.machine(), started);
    let mut next = Instant::now() + Interval::SHORTEST;
    loop {
        if stop.load(Ordering::Relaxed) {
            if write.load(Ordering::Relaxed) {
                let _ = file.write(now());
            }
            return;
        }
        if Instant::now() >= next {
            let asked = *interval.lock().unwrap_or_else(PoisonError::into_inner);
            file.set_interval(asked);
            if file.push(&sampler.sample()) && !held.load(Ordering::Relaxed) {
                let _ = file.write(now());
            }
            next = Instant::now()
                + match asked {
                    Interval::Auto => Duration::from_secs_f64(file.interval()),
                    Interval::Every(every) => every,
                };
        }
        thread::sleep(Duration::from_millis(50));
    }
}
