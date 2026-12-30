//! `aliceVision_convertDistortion`: replaces the distortion of cameras by an undistortion.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::Context;
use av_calibration::undistortion::replace_distortion;
use av_core::IndexT;
use av_sfmdata::Parts;
use clap::{Arg, ArgMatches, Command};

fn command() -> Command {
    let text =
        |name: &'static str, short: char| Arg::new(name).long(name).short(short).required(true);
    Command::new("aliceVision_convertDistortion")
        .about("AliceVision convertDistortion")
        .next_help_heading("Required parameters")
        .arg(text("input", 'i').help("SfMData file."))
        .arg(text("output", 'o').help("SfMData file to write."))
        .arg(
            text("from", 'f')
                .value_parser(["distortion"])
                .help("What to convert."),
        )
        .arg(
            text("to", 't')
                .value_parser(["undistortion"])
                .help("What to convert to."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(convert(&matches))
}

fn convert(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    let [reading, converting, writing] = av_cli::progress().steps([
        ("Read the scene", 2.0),
        ("Convert the distortions", 3.0),
        ("Write the scene", 2.0),
    ]);
    reading.start();
    let input = text("input");
    let mut sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let ids: Vec<IndexT> = (sfm.intrinsics.iter())
        .filter(|(_, intrinsic)| intrinsic.distortion.is_some())
        .map(|(&id, _)| id)
        .collect();
    reading.then(&converting);
    converting.set_total(ids.len() as u64);
    if ids.is_empty() {
        tracing::warn!("no camera of the scene has a distortion");
    }
    for id in ids {
        tracing::info!("intrinsic {id}");
        replace_distortion(&mut sfm, id)
            .with_context(|| format!("cannot convert the distortion of intrinsic {id}"))?;
        converting.add(1);
    }

    converting.then(&writing);
    let output = text("output");
    av_sfmdata::save(&sfm, Path::new(output), Parts::ALL)
        .with_context(|| format!("cannot write '{output}'"))
}
