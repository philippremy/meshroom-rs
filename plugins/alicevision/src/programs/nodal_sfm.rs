//! `aliceVision_nodalSfM`: structure from motion for a camera that only turns.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_matching::tracks;
use av_sfm::bootstrap::Tracks;
use av_sfm::nodal::{self, Options};
use av_sfmdata::Parts;
use clap::{Arg, ArgMatches, Command, value_parser};

use super::sfm_bootstrapping::read_pairs;

fn command() -> Command {
    let required =
        |name: &'static str, short: char| Arg::new(name).long(name).short(short).required(true);
    let integer = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("integer")
            .value_parser(value_parser!(i64))
            .default_value(default)
    };
    let number = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("number")
            .value_parser(value_parser!(f64))
            .default_value(default)
    };

    Command::new("aliceVision_nodalSfM")
        .about("AliceVision nodalSfM")
        .next_help_heading("Required parameters")
        .arg(required("input", 'i').help("SfMData file."))
        .arg(required("output", 'o').help("SfMData file to write."))
        .arg(required("tracksFilename", 't').help("Tracks file."))
        .arg(
            required("pairs", 'p')
                .help("Folder of the pairs files. Unused if views have poses already."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            number("maxReprojectionError", "4")
                .help("How far apart, in pixels, two views may see a new landmark."),
        )
        .arg(integer("minInliers", "35").help("Fewest landmarks that must fit a view."))
        .arg(integer("maxRansacIterations", "1024").help("Iterations of the robust estimation."))
        .arg(number("outlierThreshold", "2").help(
            "Largest error of an observation after the bundle adjustment, in pixels at the \
             scale of its feature.",
        ))
        .arg(integer("minObservations", "2").help("Fewest observations of a landmark."))
        .arg(
            Arg::new("outputViewsAndPoses")
                .long("outputViewsAndPoses")
                .default_value("")
                .help("Also write the views, cameras and poses alone."),
        )
        .arg(integer("randomSeed", "5489").help("Seed of the random numbers. -1: a random one."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(reconstruct(&matches))
}

fn get<'a>(matches: &'a ArgMatches, name: &str) -> &'a str {
    matches.get_one::<String>(name).expect("is present")
}

fn options(arguments: &ArgMatches) -> Options {
    let number = |name: &str| *arguments.get_one::<f64>(name).expect("has a default");
    let count = |name: &str| {
        let value = *arguments.get_one::<i64>(name).expect("has a default");
        usize::try_from(value).unwrap_or(0)
    };
    Options {
        max_reprojection_error: number("maxReprojectionError"),
        min_inliers: count("minInliers"),
        iterations: count("maxRansacIterations"),
        outlier_threshold: number("outlierThreshold"),
        min_observations: count("minObservations"),
        seed: super::seed(arguments),
    }
}

fn reconstruct(arguments: &ArgMatches) -> anyhow::Result<()> {
    let [reading, placing, refining, writing] = av_cli::progress().steps([
        ("Read the tracks", 2.0),
        ("Find the rotations", 5.0),
        ("Refine the rotations", 10.0),
        ("Write the scene", 1.0),
    ]);
    reading.start();
    let input = get(arguments, "input");
    let mut sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    let file = get(arguments, "tracksFilename");
    let all = tracks::load(Path::new(file))
        .with_context(|| format!("cannot read the tracks file '{file}'"))?;
    let per_view = tracks::per_view(&all);
    let tracks = Tracks {
        all: &all,
        per_view: &per_view,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let options = options(arguments);
    let placed = |sfm: &av_sfmdata::SfmData| {
        let views = sfm.views.values();
        views.filter(|view| sfm.camera(view).is_some()).count()
    };
    if placed(&sfm) == 0 {
        // The best pair, the first of several.
        let pairs = read_pairs(Path::new(get(arguments, "pairs")))?;
        let best = pairs
            .iter()
            .rev()
            .max_by(|a, b| a.score.total_cmp(&b.score));
        let Some(pair) = best else {
            bail!("there is no pair to start from: the pairs files are missing or empty");
        };
        sfm.landmarks.clear();
        nodal::start(&mut sfm, &tracks, pair, options.max_reprojection_error)?;
        tracing::info!("starting from the pair with score {}:", pair.score);
        for view in [pair.reference, pair.next] {
            tracing::info!(" - {}", sfm.views[&view].image.path);
        }
    } else {
        tracing::info!("{} views have poses already", placed(&sfm));
        nodal::rebuild(&mut sfm, &tracks, options.max_reprojection_error);
    }

    reading.then(&placing);
    nodal::expand(&mut sfm, &tracks, &options, &placing)?;
    let (count, views) = (placed(&sfm), sfm.views.len());
    if count < views {
        tracing::warn!("only {count} of {views} views could be placed");
    } else {
        tracing::info!("all {views} views are placed");
    }

    placing.then(&refining);
    nodal::refine(&mut sfm, &options, &refining)?;
    tracing::info!("{} landmarks", sfm.landmarks.len());

    refining.then(&writing);
    let output = get(arguments, "output");
    av_sfmdata::save(&sfm, Path::new(output), Parts::ALL)
        .with_context(|| format!("cannot write '{output}'"))?;
    let cameras = get(arguments, "outputViewsAndPoses");
    if !cameras.is_empty() {
        let parts = Parts {
            views: true,
            intrinsics: true,
            extrinsics: true,
            ancestors: false,
            structure: false,
            observations: false,
            surveys: false,
            constraints: false,
        };
        av_sfmdata::save(&sfm, Path::new(cameras), parts)
            .with_context(|| format!("cannot write '{cameras}'"))?;
    }
    Ok(())
}
