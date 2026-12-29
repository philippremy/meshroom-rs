use std::process::ExitCode;

fn main() -> ExitCode {
    meshroom_cli::main(meshroom_cli::batch::command(), meshroom_cli::batch::run)
}
