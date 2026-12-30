use std::process::ExitCode;

av_system::check_processor!();

fn main() -> ExitCode {
    meshroom_cli::main(meshroom_cli::compute::command(), meshroom_cli::compute::run)
}
