//! `aliceVision_sfmColorizing`: gives the landmarks of a scene their colors.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::Context;
use av_image::ColorConfig;
use av_sfm::colorize::colorize;
use av_sfmdata::Parts;
use clap::{Arg, ArgMatches, Command};

fn command() -> Command {
    Command::new("aliceVision_sfmColorizing")
        .about("AliceVision SfM Colorizing")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("Input SfMData file."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("SfMData output file with the colorized point cloud."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(color_scene(&matches))
}

fn color_scene(arguments: &ArgMatches) -> anyhow::Result<()> {
    let path = |name| arguments.get_one::<String>(name).expect("is required");
    let [reading, coloring, writing] = av_cli::progress().steps([
        ("Read the scene", 1.0),
        ("Color the points", 8.0),
        ("Write the scene", 1.0),
    ]);
    reading.start();
    let input = path("input");
    let mut sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;
    let colors = ColorConfig::from_environment()?;
    reading.then(&coloring);
    colorize(&mut sfm, &colors, &coloring)?;
    coloring.then(&writing);

    let output = path("output");
    av_sfmdata::save(&sfm, Path::new(output), Parts::ALL)
        .with_context(|| format!("cannot write '{output}'"))
}
