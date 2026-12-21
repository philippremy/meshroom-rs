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

/// The ported programs.
const PROGRAMS: &[Program] = &[
    Program {
        name: "cameraInit",
        run: programs::camera_init::run,
    },
    Program {
        name: "featureExtraction",
        run: programs::feature_extraction::run,
    },
    Program {
        name: "featureMatching",
        run: programs::feature_matching::run,
    },
    Program {
        name: "imageMatching",
        run: programs::image_matching::run,
    },
    Program {
        name: "depthMapEstimation",
        run: programs::depth_map_estimation::run,
    },
    Program {
        name: "depthMapFiltering",
        run: programs::depth_map_filtering::run,
    },
    Program {
        name: "meshing",
        run: programs::meshing::run,
    },
    Program {
        name: "convertSfMFormat",
        run: programs::convert_sfm_format::run,
    },
    Program {
        name: "tracksBuilding",
        run: programs::tracks_building::run,
    },
    Program {
        name: "sfmBootstrapping",
        run: programs::sfm_bootstrapping::run,
    },
    Program {
        name: "sfmExpanding",
        run: programs::sfm_expanding::run,
    },
    Program {
        name: "sfmColorizing",
        run: programs::sfm_colorizing::run,
    },
    Program {
        name: "exportImages",
        run: programs::export_images::run,
    },
    Program {
        name: "texturing",
        run: programs::texturing::run,
    },
    Program {
        name: "meshFiltering",
        run: programs::mesh_filtering::run,
    },
    Program {
        name: "intrinsicsTransforming",
        run: programs::intrinsics_transforming::run,
    },
    Program {
        name: "sfmTransform",
        run: programs::sfm_transform::run,
    },
    Program {
        name: "relativePoseEstimating",
        run: programs::relative_pose_estimating::run,
    },
];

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
        return ExitCode::FAILURE;
    };
    match PROGRAMS.iter().find(|program| program.name == name) {
        Some(program) => (program.run)(args),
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
    fn nothing_requested() {
        assert_eq!(split(&["alicevision"]), None);
        assert_eq!(split(&[]), None);
    }
}
