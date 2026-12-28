//! `aliceVision_tracksMerging`: joins tracks files into one.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_matching::tracks::{self, Merger};
use clap::{Arg, ArgAction, ArgMatches, Command};

use super::tracks_building::paths;

fn command() -> Command {
    Command::new("aliceVision_tracksMerging")
        .about("AliceVision tracksMerging")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("inputs")
                .long("inputs")
                .short('i')
                .num_args(1..)
                .action(ArgAction::Append)
                .help("Tracks files to merge."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Path of the merged tracks file."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(merge(&matches))
}

fn merge(arguments: &ArgMatches) -> anyhow::Result<()> {
    let inputs = paths(arguments, "inputs");
    ensure!(!inputs.is_empty(), "at least one tracks file is needed");
    let [reading, merging, writing] = av_cli::progress().steps([
        ("Read the tracks", 4.0),
        ("Merge the tracks", 1.0),
        ("Write the tracks", 2.0),
    ]);
    reading.start().set_total(inputs.len() as u64);
    let mut merger = Merger::default();
    for path in &inputs {
        let tracks = tracks::load(path)
            .with_context(|| format!("cannot read the tracks file '{}'", path.display()))?;
        tracing::info!("'{}' has {} tracks", path.display(), tracks.len());
        merger.add(tracks);
        reading.add(1);
    }
    reading.then(&merging);
    let merged = merger.finish();
    tracing::info!("{} tracks after merging", merged.len());
    merging.then(&writing);
    let output = arguments.get_one::<String>("output").expect("is required");
    tracks::save_stored(&merged, Path::new(output))
        .with_context(|| format!("cannot write the tracks file '{output}'"))
}
