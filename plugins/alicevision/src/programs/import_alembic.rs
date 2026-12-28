//! `aliceVision_importAlembic`: the cameras of an Alembic file made elsewhere as a scene.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use av_sfmdata::Parts;
use clap::{Arg, ArgMatches, Command, value_parser};

fn command() -> Command {
    Command::new("aliceVision_importAlembic")
        .about("AliceVision Alembic importer")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("The external Alembic file to import."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help(
                    "SfMData file populated with the camera poses from the external Alembic file.",
                ),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("imageWidth")
                .long("imageWidth")
                .value_parser(value_parser!(u32))
                .default_value("640")
                .help(
                    "Alembic does not export the camera resolutions. Setup the image width for \
                     all images, the height will depend on the sensor size ratio.",
                ),
        )
        .arg(
            Arg::new("framerate")
                .long("framerate")
                .value_parser(value_parser!(f64))
                .default_value("24")
                .help("Alembic frame rate to compute frame id from time."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(import(&matches))
}

fn import(matches: &ArgMatches) -> anyhow::Result<()> {
    let input = matches.get_one::<PathBuf>("input").expect("required");
    let output = matches.get_one::<PathBuf>("output").expect("required");
    let width = *matches.get_one::<u32>("imageWidth").expect("has a default");
    let frame_rate = *matches.get_one::<f64>("framerate").expect("has a default");

    let [reading, writing] =
        av_cli::progress().steps([("Read the Alembic file", 1.0), ("Write the scene", 1.0)]);
    reading.start();
    let data = av_sfmdata::load_external_alembic(input, frame_rate, width)
        .with_context(|| format!("Failed to import Alembic file '{}'.", input.display()))?;
    reading.then(&writing);
    av_sfmdata::save(&data, output, Parts::ALL).with_context(|| {
        format!(
            "The output SfMData file '{}' cannot be write.",
            output.display()
        )
    })
}
