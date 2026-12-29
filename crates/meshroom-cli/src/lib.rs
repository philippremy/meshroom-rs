//! Upstream's `meshroom_batch` and `meshroom_compute`: projects made and computed without a window.
//! What there is to do goes to stdout as upstream prints it, the log to stderr.

pub mod batch;
pub mod compute;
mod execute;

use std::{
    ffi::OsString,
    io::IsTerminal,
    process::ExitCode,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::Duration,
};

use clap::{Arg, ArgAction, ArgMatches, Command, builder::PossibleValuesParser};
use meshroom_core::{Context, Project, downloads, plugins, registry};
use tracing::Level;

/// Reads the arguments, sets up the log and runs the program.
pub fn main(command: Command, run: fn(&ArgMatches) -> Result<(), String>) -> ExitCode {
    let environment = meshroom_core::bundle::set_environment();
    let arguments = command.get_matches_from(std::env::args_os().map(long));
    tracing_subscriber::fmt()
        .with_max_level(level(&arguments))
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .init();
    for (name, value) in environment {
        tracing::debug!("set for this package: {name}={}", value.display());
    }
    plugins::report();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Upstream's `-gi`, which clap would take for `-g -i`.
fn long(argument: OsString) -> OsString {
    if argument == "-gi" {
        "--graphInput".into()
    } else {
        argument
    }
}

fn level(arguments: &ArgMatches) -> Level {
    match arguments.get_one::<String>("verbose").map(String::as_str) {
        Some("fatal" | "error") => Level::ERROR,
        Some("info") => Level::INFO,
        Some("debug") => Level::DEBUG,
        Some("trace") => Level::TRACE,
        _ => Level::WARN,
    }
}

fn verbose(default: &'static str) -> Arg {
    const LEVELS: [&str; 6] = ["fatal", "error", "warning", "info", "debug", "trace"];
    // One that is not a level is not worth failing for.
    let set = std::env::var("MESHROOM_VERBOSE").ok();
    let default = LEVELS
        .into_iter()
        .find(|l| Some(*l) == set.as_deref())
        .unwrap_or(default);
    Arg::new("verbose")
        .long("verbose")
        .short('v')
        .help("How much to log (MESHROOM_VERBOSE)")
        .value_name("LEVEL")
        .value_parser(PossibleValuesParser::new(LEVELS))
        .default_value(default)
}

fn flag(name: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .help(help)
        .action(ArgAction::SetTrue)
}

/// The arguments about what nodes need that is not there yet.
fn download_arguments() -> [Arg; 2] {
    [
        flag(
            "download",
            "Download what the nodes need and is not there yet, such as the vocabulary tree",
        ),
        flag(
            "acceptLicenses",
            "With --download: agree to the licenses of what is downloaded",
        ),
    ]
}

/// Sees to it that what the commands of `nodes` need is there. Returns whether something was
/// downloaded: then the context has to be made anew.
fn download(
    arguments: &ArgMatches,
    project: &Project,
    context: &Context,
    nodes: &[String],
) -> Result<bool, String> {
    let commands: Vec<(String, String)> =
        meshroom_core::evaluate::evaluate(project, registry(), context)
            .into_iter()
            .filter(|(name, _)| nodes.contains(name))
            .filter_map(|(name, node)| Some((name, node.ok()?.command.ok()?)))
            .collect();
    let needed = plugins::needed_downloads(&commands);
    if needed.is_empty() {
        return Ok(false);
    }
    let list: Vec<String> = needed
        .iter()
        .map(|(d, users)| {
            let license = d
                .license
                .as_ref()
                .map_or(String::new(), |l| format!(", under the {}", l.name));
            format!(
                "  {} ({:.0} MB{license}), for {}",
                d.name,
                d.size() as f64 / 1e6,
                users.join(", ")
            )
        })
        .collect();
    if !arguments.get_flag("download") {
        return Err(format!(
            "These nodes need something that has to be downloaded first:\n{}\n\
             Add --download, or get it in the Downloads window of Meshroom.",
            list.join("\n")
        ));
    }
    if !arguments.get_flag("acceptLicenses") {
        for (download, _) in &needed {
            if let Some(license) = &download.license {
                return Err(format!(
                    "{} is under the {}:\n\n{}\n\nAdd --acceptLicenses if you agree to it.",
                    download.name, license.name, license.text
                ));
            }
        }
    }
    let folder = downloads::folder().ok_or("no folder for downloads: set MESHROOM_DOWNLOADS")?;
    for (download, _) in &needed {
        println!(
            "Downloading {} ({:.0} MB)",
            download.name,
            download.size() as f64 / 1e6
        );
        let (received, stop) = (AtomicU64::new(0), AtomicBool::new(false));
        thread::scope(|scope| {
            let job = scope.spawn(|| download.fetch(&folder, &received, &stop));
            let mut shown = 0;
            while !job.is_finished() {
                thread::sleep(Duration::from_millis(100));
                let tenth = received.load(Ordering::Relaxed) * 10 / download.size().max(1);
                if tenth > shown {
                    shown = tenth;
                    println!("  {}0 %", tenth.min(10));
                }
            }
            job.join()
                .map_err(|_| "the download broke off".to_owned())?
        })
        .map_err(|error| format!("{}: {error}", download.name))?;
    }
    Ok(true)
}

/// What computing takes, for a project with this cache folder.
fn context(cache: &std::path::Path) -> Context {
    Context {
        cache_dir: cache.display().to_string(),
        environment: meshroom_core::bundle::environment(),
        ..Context::default()
    }
}
