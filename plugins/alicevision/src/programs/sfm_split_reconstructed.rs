//! `aliceVision_sfmSplitReconstructed`: parts a scene into the views with a camera and the others.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::Context;
use av_sfmdata::{Parts, SfmData};
use clap::{Arg, ArgMatches, Command};

fn command() -> Command {
    let file = |name: &'static str| Arg::new(name).long(name).required(true);
    Command::new("aliceVision_sfmSplitReconstructed")
        .about("AliceVision sfmSplitReconstructed")
        .next_help_heading("Required parameters")
        .arg(file("input").short('i').help("SfMData scene to split."))
        .arg(file("reconstructedOutput").help("SfMData file for the views with a camera."))
        .arg(file("notReconstructedOutput").help("SfMData file for the other views."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(split(&matches))
}

/// The scene with only the views that have a camera, or only the others.
fn half(sfm: &SfmData, reconstructed: bool) -> SfmData {
    let mut half = sfm.clone();
    half.views
        .retain(|_, view| sfm.is_pose_and_intrinsic_defined(view) == reconstructed);
    let views = &half.views;
    half.survey_points
        .retain(|view, _| views.contains_key(view));
    if !reconstructed {
        half.constraints_2d.clear();
        half.rotation_priors.clear();
        half.landmarks.clear();
    }
    half
}

fn split(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    let [reading, writing] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Write the scenes", 2.0)]);
    reading.start();
    let input = text("input");
    let sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    reading.then(&writing);
    for (name, reconstructed) in [
        ("reconstructedOutput", true),
        ("notReconstructedOutput", false),
    ] {
        let half = half(&sfm, reconstructed);
        let with = if reconstructed { "with" } else { "without" };
        tracing::info!("{} views {with} a camera", half.views.len());
        let output = text(name);
        av_sfmdata::save(&half, Path::new(output), Parts::ALL)
            .with_context(|| format!("cannot write '{output}'"))?;
    }
    Ok(())
}
