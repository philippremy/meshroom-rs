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
#[path = "../tests/unit/lib.rs"]
mod tests;
