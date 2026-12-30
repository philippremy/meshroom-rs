//! `aliceVision_applyCalibration`: gives a scene's cameras a calibration made beforehand.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::Context;
use av_calibration::apply::{apply, apply_lens, parse_lens};
use av_sfmdata::Parts;
use clap::{Arg, ArgMatches, Command};

fn command() -> Command {
    Command::new("aliceVision_applyCalibration")
        .about("AliceVision applyCalibration")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("SfMData scene to apply the calibration to."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output SfMData scene."),
        )
        .arg(
            av_cli::boolean("useJson", true)
                .help("The calibration is a lens file from 3DEqualizer, not an SfMData file."),
        )
        .arg(
            Arg::new("calibration")
                .long("calibration")
                .short('c')
                .required(true)
                .help("Calibration, an SfMData or lens file. Empty: the scene is copied."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(calibrate(&matches))
}

fn calibrate(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    let [reading, applying, writing] = av_cli::progress().steps([
        ("Read the scene", 3.0),
        ("Apply the calibration", 1.0),
        ("Write the scene", 3.0),
    ]);
    reading.start();
    let input = text("input");
    let mut sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;

    reading.then(&applying);
    let calibration = text("calibration");
    if calibration.is_empty() {
        tracing::info!("no calibration is given");
    } else if arguments.get_one::<bool>("useJson") == Some(&true) {
        let content = std::fs::read_to_string(calibration)
            .with_context(|| format!("cannot read the lens file '{calibration}'"))?;
        let lens =
            parse_lens(&content).with_context(|| format!("'{calibration}' is not a lens file"))?;
        apply_lens(&mut sfm, &lens)?;
    } else {
        let calibrated = av_sfmdata::load(Path::new(calibration))
            .with_context(|| format!("cannot read the SfMData file '{calibration}'"))?;
        apply(&mut sfm, &calibrated)?;
    }

    applying.then(&writing);
    let output = text("output");
    av_sfmdata::save(&sfm, Path::new(output), Parts::ALL)
        .with_context(|| format!("cannot write '{output}'"))
}
