use std::process::ExitCode;

fn main() -> ExitCode {
    meshroom_cli::main(meshroom_cli::compute::command(), meshroom_cli::compute::run)
}
