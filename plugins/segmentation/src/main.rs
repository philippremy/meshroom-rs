//! `imageSegmentationSam3` as an executable of its own. Packages have the library instead.

use std::process::ExitCode;

fn main() -> ExitCode {
    segmentation::program::run(std::env::args_os().skip(1).collect())
}
