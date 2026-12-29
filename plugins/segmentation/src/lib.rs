//! Meshroom's segmentation plugin: masks from text with SAM 3, for
//! single images and for videos, run by `burn` on the GPU.

// For the generated models.
#![recursion_limit = "512"]

use std::ffi::OsString;
use std::process::ExitCode;

pub mod masks;
pub mod picture;
pub mod program;
pub mod sam3;
pub mod video;
pub mod video_program;
pub mod weights;

/// Runs one of the plugin's programs, if it has it.
pub fn run(program: &str, arguments: Vec<OsString>) -> Option<ExitCode> {
    match program {
        "imageSegmentationSam3" => Some(program::run(arguments)),
        "videoSegmentationSam3" => Some(video_program::run(arguments)),
        _ => None,
    }
}

meshroom_plugin::export!(|program, arguments| { run(program, arguments) });

#[cfg(test)]
mod tests {
    #[test]
    fn the_plugin_has_the_version_of_its_crate() {
        let version = concat!("\"version\": \"", env!("CARGO_PKG_VERSION"), "\"");
        assert!(include_str!("../plugin.json").contains(version));
    }
}
