//! `aliceVision_exportAlembic`: the cameras of a scene as animated cameras in an Alembic file.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, bail};
use clap::{Arg, ArgMatches, Command, value_parser};

use super::animation::Cameras;

fn command() -> Command {
    Command::new("aliceVision_exportAlembic")
        .about("AliceVision exportAnimatedCamera")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("SfMData file containing a complete SfM."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("Output Alembic."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("frameRate")
                .long("frameRate")
                .value_parser(value_parser!(f64))
                .default_value("24")
                .help("Define the camera's Frames per seconds."),
        )
        .arg(av_cli::boolean("exportLandmarks", false).help("Are the landmarks exported ?."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(export(&matches))
}

fn export(matches: &ArgMatches) -> anyhow::Result<()> {
    let input = matches.get_one::<PathBuf>("input").expect("required");
    let output = matches.get_one::<PathBuf>("output").expect("required");
    let frame_rate = *matches.get_one::<f64>("frameRate").expect("has a default");
    let landmarks = matches.get_one::<bool>("exportLandmarks") == Some(&true);

    let [reading, writing] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Write the Alembic file", 1.0)]);
    reading.start();
    let data = av_sfmdata::load(input).with_context(|| {
        format!(
            "The input SfMData file '{}' cannot be read.",
            input.display()
        )
    })?;
    if data.views.is_empty() {
        bail!("The input SfMData file '{}' is empty.", input.display());
    }

    reading.then(&writing);
    let cameras = Cameras::of(&data, |_| true);
    let animated = cameras.animated(&data, frame_rate, |view| view.image.path.clone());
    av_sfmdata::write_animated(&animated, landmarks.then_some(&data), output)
        .with_context(|| format!("cannot write '{}'", output.display()))
}
