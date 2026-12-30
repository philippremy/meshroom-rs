//! All AliceVision programs, for the executable `alicevision` and, as a library that Meshroom's
//! worker loads, for its plugin of that name: `plugin.json`, which `tools/bundler` packages.

mod programs;

use std::ffi::OsString;
use std::process::ExitCode;

struct Program {
    name: &'static str,
    /// Of its command line, as upstream numbers it.
    version: &'static str,
    run: fn(Vec<OsString>) -> ExitCode,
}

// `PROGRAMS`, made by build.rs from programs.list.
include!(concat!(env!("OUT_DIR"), "/programs.rs"));

/// The programs' names, without `aliceVision_`.
pub fn names() -> impl Iterator<Item = &'static str> {
    PROGRAMS.iter().map(|program| program.name)
}

/// The program that an executable of this name is upstream's, if it is one's.
pub fn program_of(executable: &str) -> Option<&str> {
    let name = executable.strip_prefix("aliceVision_")?;
    // Upstream also installs versioned names, such as `aliceVision_cameraInit-13_1`.
    Some(name.split_once('-').map_or(name, |(name, _version)| name))
}

/// Runs the program of this name, if there is one.
pub fn run(name: &str, arguments: Vec<OsString>) -> Option<ExitCode> {
    let program = PROGRAMS.iter().find(|program| program.name == name)?;
    av_cli::set_version(format!(
        "{} (AliceVision {})",
        program.version,
        env!("CARGO_PKG_VERSION")
    ));
    let code = (program.run)(arguments);
    // The statistics file's last sample, and what is left to send.
    av_telemetry::finish();
    Some(code)
}

meshroom_plugin::export!(|program, arguments| run(program_of(program)?, arguments));

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
