//! The plugin's programs as an executable: `imageSegmentationSam3`, or the one that a link to it
//! is named after. Packages have the library instead.

use std::path::Path;
use std::process::ExitCode;

av_system::check_processor!();

fn main() -> ExitCode {
    let mut arguments = std::env::args_os();
    let called = arguments.next().unwrap_or_default();
    let name = Path::new(&called).file_stem().unwrap_or_default();
    let arguments: Vec<_> = arguments.collect();
    segmentation::run(&name.to_string_lossy(), arguments.clone())
        .unwrap_or_else(|| segmentation::program::run(arguments))
}
