//! `depthMapFill` as an executable of its own. Packages have the library instead.

use std::process::ExitCode;

av_system::check_processor!();

fn main() -> ExitCode {
    depth_fill::program::run(std::env::args_os().skip(1).collect())
}
