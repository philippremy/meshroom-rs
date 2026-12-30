//! Command line parsing and logging setup.
//!
//! Ports the upstream modules: cmdline.
//!
//! Upstream parses with Boost.ProgramOptions, and Meshroom relies on what that accepts. A
//! program describes its own options as a [`clap::Command`]; [`parse`] adds those that every
//! program has, and starts logging and reporting (`av-telemetry`): [`progress`] is where a
//! program reports how far it has come.

mod resources;

use std::ffi::OsString;
use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::OnceLock;

use clap::error::ErrorKind;
use clap::{Arg, ArgAction, ArgMatches, Command};
use tracing::Level;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

pub use resources::{memory_budget, threads};

static VERSION: OnceLock<String> = OnceLock::new();

/// What `--version` prints after the program's name, and the log starts with. To be set before
/// [`parse`]; without it there is no such option.
pub fn set_version(version: String) {
    // Failing means it is set: there is one program in a process.
    let _ = VERSION.set(version);
}

/// The program's progress, which whoever runs it is shown: split it into steps and count.
pub fn progress() -> &'static av_system::progress::Progress {
    av_system::progress::root()
}

/// How a program ends: its progress complete, or the error logged.
pub fn finish<E: std::fmt::Display>(result: Result<(), E>) -> ExitCode {
    match result {
        Ok(()) => {
            progress().finish();
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

/// A boolean option that takes a value, in any spelling Boost accepts. Meshroom passes `True`
/// and `False`.
pub fn boolean(name: &'static str, default: bool) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name("bool")
        .value_parser(parse_bool)
        .default_value(if default { "true" } else { "false" })
}

fn parse_bool(text: &str) -> Result<bool, String> {
    match text.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err("not a boolean".to_owned()),
    }
}

fn parse_level(text: &str) -> Result<Level, String> {
    match text.to_ascii_lowercase().as_str() {
        "fatal" | "error" => Ok(Level::ERROR),
        "warning" => Ok(Level::WARN),
        "info" => Ok(Level::INFO),
        "debug" => Ok(Level::DEBUG),
        "trace" => Ok(Level::TRACE),
        _ => Err("expected fatal, error, warning, info, debug or trace".to_owned()),
    }
}

/// Adds the behaviour and options common to all programs.
fn complete(command: Command) -> Command {
    let command = match VERSION.get() {
        Some(version) => command
            .version(version.as_str())
            .disable_version_flag(true)
            .arg(
                Arg::new("version")
                    .long("version")
                    .action(ArgAction::Version)
                    .help("Print the program's version."),
            ),
        None => command,
    };
    command
        .infer_long_args(true)
        .allow_negative_numbers(true)
        .disable_help_flag(true)
        .arg(
            Arg::new("help")
                .long("help")
                .action(ArgAction::Help)
                .help("Print this help."),
        )
        .arg(
            Arg::new("verboseLevel")
                .long("verboseLevel")
                .short('v')
                .value_name("level")
                .value_parser(parse_level)
                .default_value("info")
                .help_heading("Log parameters")
                .help("Verbosity level (fatal, error, warning, info, debug, trace)."),
        )
        .arg(
            Arg::new("maxMemoryAvailable")
                .long("maxMemoryAvailable")
                .value_name("bytes")
                .value_parser(clap::value_parser!(u64))
                .help_heading("Hardware parameters")
                .help("Memory the program may use."),
        )
        .arg(
            Arg::new("maxCoresAvailable")
                .long("maxCoresAvailable")
                .value_name("count")
                .value_parser(clap::value_parser!(u32))
                .help_heading("Hardware parameters")
                .help("Number of cores the program may use."),
        )
}

/// clap takes a leading `-` for an option unless a plain number follows, so write negative
/// numbers with an exponent (as Python prints small values) without one.
fn without_exponent(arg: OsString) -> OsString {
    let number = arg
        .to_str()
        .filter(|a| a.starts_with('-') && a.contains(['e', 'E']))
        .and_then(|a| a.parse::<f64>().ok())
        .filter(|n| n.is_finite());
    match number {
        Some(number) => number.to_string().into(),
        None => arg,
    }
}

fn matches(command: Command, args: Vec<OsString>) -> Result<ArgMatches, clap::Error> {
    let name = OsString::from(command.get_name());
    complete(command)
        .try_get_matches_from(std::iter::once(name).chain(args.into_iter().map(without_exponent)))
}

/// Parses the arguments of a program and starts logging. On `Err`, the program should exit
/// with the given code; everything has been reported.
pub fn parse(command: Command, args: Vec<OsString>) -> Result<ArgMatches, ExitCode> {
    // Like upstream, running without arguments prints the help and fails.
    if args.is_empty() {
        let _ = complete(command).print_help();
        return Err(ExitCode::FAILURE);
    }
    let name = command.get_name().to_owned();
    let matches = match matches(command, args) {
        Ok(matches) => matches,
        Err(error) => {
            let _ = error.print();
            return Err(
                if matches!(
                    error.kind(),
                    ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
                ) {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                },
            );
        }
    };

    let level = matches.get_one::<Level>("verboseLevel");
    // Reports to whoever runs the program, if they asked for it; the main function
    // finishes it.
    let telemetry = av_telemetry::start(&name);
    let output = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_target(false)
        // Meshroom collects the output in log files.
        .with_ansi(std::io::stderr().is_terminal());
    // Failing means logging is already set up.
    let _ = tracing_subscriber::registry()
        .with(LevelFilter::from_level(
            level.copied().unwrap_or(Level::INFO),
        ))
        .with(output)
        .with(telemetry)
        .try_init();

    let parameters: String = matches
        .ids()
        .filter_map(|id| {
            let values: Vec<_> = matches.get_raw(id.as_str())?.collect();
            Some(format!("\n  {id} = {values:?}"))
        })
        .collect();
    if let Some(version) = VERSION.get() {
        tracing::info!("{name} {version}");
    }
    tracing::info!("Program called with the following parameters:{parameters}");
    Ok(matches)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command() -> Command {
        Command::new("test")
            .arg(Arg::new("input").long("input").short('i'))
            .arg(Arg::new("offsets").long("offsets").num_args(1..))
            .arg(boolean("flag", true))
    }

    fn parsed(args: &[&str]) -> Result<ArgMatches, clap::Error> {
        matches(command(), args.iter().map(OsString::from).collect())
    }

    #[test]
    fn meshroom_booleans() {
        for (text, value) in [("True", true), ("False", false), ("1", true), ("0", false)] {
            let matches = parsed(&["--flag", text]).unwrap();
            assert_eq!(matches.get_one::<bool>("flag"), Some(&value));
        }
    }

    #[test]
    fn negative_numbers_in_lists() {
        let matches = parsed(&["--offsets", "-1e-05", "-2.5", "--flag", "0"]).unwrap();
        let offsets: Vec<&String> = matches.get_many("offsets").unwrap().collect();
        assert_eq!(offsets, ["-0.00001", "-2.5"]);
    }

    #[test]
    fn abbreviations_and_empty_values() {
        let matches = parsed(&["--inp=", "--maxCoresAvail", "4"]).unwrap();
        assert_eq!(matches.get_one::<String>("input"), Some(&String::new()));
        assert_eq!(matches.get_one::<u32>("maxCoresAvailable"), Some(&4));
    }

    #[test]
    fn repeating_an_option_is_an_error() {
        assert!(parsed(&["-i", "a", "-i", "b"]).is_err());
    }
}
