//! All AliceVision programs in one executable.
//!
//! The program to run is taken from the name the executable was started by, so that links named
//! like upstream's executables (`aliceVision_cameraInit`) work as drop-in replacements. It can
//! also be given as the first argument: `alicevision cameraInit ...`.

mod programs;

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

struct Program {
    name: &'static str,
    run: fn(Vec<OsString>) -> ExitCode,
}

// `PROGRAMS`, made by build.rs from programs.list.
include!(concat!(env!("OUT_DIR"), "/programs.rs"));

/// Splits a command line into the requested program and that program's arguments.
fn split_invocation(mut args: Vec<OsString>) -> Option<(String, Vec<OsString>)> {
    if args.is_empty() {
        return None;
    }
    let invoked_as = args.remove(0);
    let stem = Path::new(&invoked_as).file_stem()?.to_str()?;
    if let Some(name) = stem.strip_prefix("aliceVision_") {
        // Upstream also installs versioned names, such as `aliceVision_cameraInit-13_1`.
        let name = name.split_once('-').map_or(name, |(name, _version)| name);
        return Some((name.to_owned(), args));
    }
    if args.is_empty() {
        return None;
    }
    let name = args.remove(0).into_string().ok()?;
    Some((name, args))
}

fn main() -> ExitCode {
    let Some((name, args)) = split_invocation(env::args_os().collect()) else {
        eprintln!("usage: alicevision <program> [arguments...]");
        let names: Vec<_> = PROGRAMS.iter().map(|program| program.name).collect();
        eprintln!("programs: {}", names.join(", "));
        return ExitCode::FAILURE;
    };
    match PROGRAMS.iter().find(|program| program.name == name) {
        Some(program) => {
            let code = (program.run)(args);
            // The statistics file's last sample, and what is left to send.
            av_telemetry::finish();
            code
        }
        None => {
            eprintln!("alicevision: program '{name}' is not ported yet");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(line: &[&str]) -> Option<(String, Vec<OsString>)> {
        split_invocation(line.iter().map(OsString::from).collect())
    }

    fn expected(name: &str, args: &[&str]) -> Option<(String, Vec<OsString>)> {
        Some((name.to_owned(), args.iter().map(OsString::from).collect()))
    }

    #[test]
    fn program_from_link_name() {
        assert_eq!(
            split(&["/opt/av/bin/aliceVision_cameraInit", "-i", "x"]),
            expected("cameraInit", &["-i", "x"])
        );
    }

    #[test]
    fn version_suffix_is_ignored() {
        // macOS and Linux separate the version parts differently.
        assert_eq!(
            split(&["aliceVision_cameraInit-13_1"]),
            expected("cameraInit", &[])
        );
        assert_eq!(
            split(&["aliceVision_cameraInit-13.1"]),
            expected("cameraInit", &[])
        );
    }

    #[test]
    fn program_from_first_argument() {
        assert_eq!(
            split(&["alicevision", "meshing", "--help"]),
            expected("meshing", &["--help"])
        );
    }

    #[test]
    fn every_program_is_listed_once() {
        let mut names: Vec<_> = PROGRAMS.iter().map(|program| program.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PROGRAMS.len());
    }

    #[test]
    fn nothing_requested() {
        assert_eq!(split(&["alicevision"]), None);
        assert_eq!(split(&[]), None);
    }
}
