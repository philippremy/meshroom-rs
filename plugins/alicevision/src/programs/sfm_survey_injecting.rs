//! `aliceVision_sfmSurveyInjecting`: adds surveyed points, marked in images in 3DEqualizer.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_sfmdata::{Parts, SfmData, SurveyPoint};
use clap::{Arg, ArgMatches, Command, value_parser};
use nalgebra::{Vector2, Vector3};
use serde::Deserialize;

fn command() -> Command {
    Command::new("aliceVision_sfmSurveyInjecting")
        .about("AliceVision SfM Survey injecting")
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
                .help("SfMData output file with the survey."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("surveyFilename")
                .long("surveyFilename")
                .short('p')
                .default_value("")
                .help("Survey, a JSON file. Empty: the scene is copied."),
        )
        .arg(
            Arg::new("offset")
                .long("offset")
                .value_parser(value_parser!(i64))
                .default_value("-1")
                .help("Number of the view's frame that is the survey's first. -1: the lowest there is."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(inject(&matches))
}

#[derive(Deserialize)]
struct Survey {
    points: Vec<Point>,
}

#[derive(Deserialize)]
struct Point {
    /// In a world whose y is up.
    survey_3d: Position,
    image_points: Vec<Marked>,
}

#[derive(Deserialize)]
struct Position {
    x: f64,
    y: f64,
    z: f64,
}

/// Where a point is marked in an image: parts of its size, from the bottom left corner.
#[derive(Deserialize)]
struct Marked {
    /// Counted from 1.
    frame: i64,
    x: f64,
    y: f64,
}

fn inject(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is present");
    let [reading, writing] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Write the scene", 1.0)]);
    reading.start();
    let input = text("input");
    let mut sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    let file = text("surveyFilename");
    if file.is_empty() {
        tracing::info!("no survey is given");
    } else {
        let read =
            || -> anyhow::Result<Survey> { Ok(serde_json::from_slice(&std::fs::read(file)?)?) };
        let survey = read().with_context(|| format!("cannot read the survey '{file}'"))?;
        ensure!(
            !survey.points.is_empty(),
            "the survey '{file}' has no points"
        );
        let offset = *arguments.get_one::<i64>("offset").expect("has a default");
        let added = add(&mut sfm, &survey, u32::try_from(offset).ok());
        tracing::info!("{added} marked points of {} added", survey.points.len());
        if added == 0 {
            tracing::warn!("no view with a camera has a marked point");
        }
    }
    reading.then(&writing);
    let output = text("output");
    av_sfmdata::save(&sfm, Path::new(output), Parts::ALL)
        .with_context(|| format!("cannot write '{output}'"))
}

/// Gives the views that have a camera the points marked in them, with how far those are from where
/// the camera sees them: it is taken to come from the survey too.
fn add(sfm: &mut SfmData, survey: &Survey, first: Option<u32>) -> usize {
    let lowest = sfm.views.values().filter_map(|view| view.frame).min();
    let Some(first) = first.or(lowest) else {
        return 0;
    };
    let mut added = 0;
    let mut found = Vec::new();
    for (&id, view) in &sfm.views {
        let (Some(frame), Some((camera, pose))) = (view.frame, sfm.camera(view)) else {
            continue;
        };
        let mut points = Vec::new();
        for point in &survey.points {
            let p = &point.survey_3d;
            let position = Vector3::new(p.x, -p.y, -p.z);
            for marked in &point.image_points {
                if marked.frame - 1 + i64::from(first) != i64::from(frame) {
                    continue;
                }
                let observed = Vector2::new(
                    marked.x * f64::from(camera.width),
                    (1.0 - marked.y) * f64::from(camera.height),
                );
                let residual = observed - camera.project(pose.to_camera(position));
                tracing::info!(
                    "frame {frame}: a point {:.2} by {:.2} pixels from where it is marked",
                    residual.x.abs(),
                    residual.y.abs()
                );
                points.push(SurveyPoint {
                    position,
                    observed,
                    residual,
                });
            }
        }
        added += points.len();
        if !points.is_empty() {
            found.push((id, points));
        }
    }
    sfm.survey_points.extend(found);
    added
}
