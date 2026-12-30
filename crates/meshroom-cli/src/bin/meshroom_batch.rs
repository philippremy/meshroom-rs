use std::process::ExitCode;

av_system::check_processor!();

fn main() -> ExitCode {
    meshroom_cli::main(meshroom_cli::batch::command(), meshroom_cli::batch::run)
}
