//! How much of the machine a program may use: upstream's `HardwareContext`.

use std::thread;

use clap::ArgMatches;
use sysinfo::System;

/// The number of threads to compute with: all cores, limited by `--maxCoresAvailable` and
/// by the program's own `limit`, if it has one. Zero means no limit.
pub fn threads(matches: &ArgMatches, limit: usize) -> usize {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let allowed = matches
        .get_one::<u32>("maxCoresAvailable")
        .map_or(0, |&count| count as usize);
    [allowed, limit]
        .into_iter()
        .filter(|&limit| limit > 0)
        .fold(cores, usize::min)
}

/// The memory to plan with, in bytes: `--maxMemoryAvailable`, or else half of what is
/// installed. What is free at the moment says little, since systems use free memory as a
/// cache.
pub fn memory_budget(matches: &ArgMatches) -> u64 {
    if let Some(&bytes) = matches.get_one::<u64>("maxMemoryAvailable") {
        return bytes;
    }
    // Zero, so one image at a time, if the system cannot say.
    System::new().map_or(0, |mut system| {
        system.refresh_memory();
        system.total_memory() / 2
    })
}
