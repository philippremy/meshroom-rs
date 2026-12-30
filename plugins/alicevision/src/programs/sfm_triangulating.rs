//! `aliceVision_sfmTriangulating`: makes the points of a scene anew from tracks and its cameras.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_core::IndexT;
use av_matching::tracks;
use av_numeric::random::Mt19937;
use av_sfm::triangulation::{Options, cameras, triangulate_tracks};
use av_sfmdata::Parts;
use clap::{Arg, ArgMatches, Command, value_parser};

use super::seed;

fn command() -> Command {
    let file =
        |name: &'static str, short: char| Arg::new(name).long(name).short(short).required(true);
    let number = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("number")
            .value_parser(value_parser!(f64))
            .default_value(default)
    };
    Command::new("aliceVision_sfmTriangulating")
        .about("AliceVision SfM Triangulation")
        .next_help_heading("Required parameters")
        .arg(file("input", 'i').help("SfMData file with the cameras."))
        .arg(file("output", 'o').help("SfMData file to write."))
        .arg(file("tracksFilename", 't').help("Tracks file."))
        .next_help_heading("Optional parameters")
        .arg(
            number("maxTriangulationError", "8")
                .help("Largest error of an observation of a point, in pixels."),
        )
        .arg(number("minAngleForTriangulation", "1").help("Smallest angle of a point, in degrees."))
        .arg(
            Arg::new("minNumberOfObservationsForTriangulation")
                .long("minNumberOfObservationsForTriangulation")
                .value_name("integer")
                .value_parser(value_parser!(u32))
                .default_value("0")
                .help("Fewest observations of a point; it always needs two."),
        )
        .arg(
            Arg::new("randomSeed")
                .long("randomSeed")
                .value_name("integer")
                .value_parser(value_parser!(i64))
                .default_value("5489")
                .help("Seed of the random numbers. -1: a random one."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(triangulate(&matches))
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("is present").clone()
}

fn triangulate(arguments: &ArgMatches) -> anyhow::Result<()> {
    let [reading, triangulating, writing] = av_cli::progress().steps([
        ("Read the tracks", 3.0),
        ("Triangulate the points", 3.0),
        ("Write the scene", 2.0),
    ]);
    reading.start();
    let input: String = get(arguments, "input");
    let mut sfm = av_sfmdata::load(Path::new(&input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    let file: String = get(arguments, "tracksFilename");
    let tracks = tracks::load(Path::new(&file))
        .with_context(|| format!("cannot read the tracks file '{file}'"))?;

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let least = get::<u32>(arguments, "minNumberOfObservationsForTriangulation") as usize;
    let max_error = get(arguments, "maxTriangulationError");
    let options = Options {
        min_observations: least.max(2),
        max_error,
        max_pair_error: max_error,
        min_angle: get(arguments, "minAngleForTriangulation"),
    };
    let cameras = cameras(&sfm);
    ensure!(!cameras.is_empty(), "no view of the scene has a camera");
    let numbers: Vec<usize> = tracks.keys().copied().collect();
    let mut generator = Mt19937::new(seed(arguments));
    reading.then(&triangulating);
    let made = triangulate_tracks(
        &options,
        &cameras,
        &tracks,
        &numbers,
        &mut generator,
        &triangulating,
    );
    tracing::info!(
        "{} of {} tracks are seen by enough of the {} cameras",
        made.len(),
        tracks.len(),
        cameras.len()
    );
    drop(cameras);
    let before = sfm.landmarks.len();
    sfm.landmarks = (made.into_iter())
        .filter_map(|made| Some((made.number as IndexT, made.landmark?)))
        .collect();
    tracing::info!("{} landmarks, {before} before", sfm.landmarks.len());

    triangulating.then(&writing);
    let output: String = get(arguments, "output");
    av_sfmdata::save(&sfm, Path::new(&output), Parts::ALL)
        .with_context(|| format!("cannot write '{output}'"))
}
