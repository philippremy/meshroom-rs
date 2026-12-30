//! All AliceVision programs in one executable.
//!
//! The program to run is taken from the name the executable was started by, so that links named
//! like upstream's executables (`aliceVision_cameraInit`) work as drop-in replacements. It can
//! also be given as the first argument: `alicevision cameraInit ...`.

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

av_system::check_processor!();

/// Splits a command line into the requested program and that program's arguments.
fn split_invocation(mut args: Vec<OsString>) -> Option<(String, Vec<OsString>)> {
    if args.is_empty() {
        return None;
    }
    let invoked_as = args.remove(0);
    let stem = Path::new(&invoked_as).file_stem()?.to_str()?;
    if let Some(name) = alicevision::program_of(stem) {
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
        let names: Vec<_> = alicevision::names().collect();
        eprintln!("programs: {}", names.join(", "));
        return ExitCode::FAILURE;
    };
    alicevision::run(&name, args).unwrap_or_else(|| {
        eprintln!("alicevision: program '{name}' is not ported yet");
        ExitCode::FAILURE
    })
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
    fn nothing_requested() {
        assert_eq!(split(&["alicevision"]), None);
        assert_eq!(split(&[]), None);
    }
}
