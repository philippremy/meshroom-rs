//! `aliceVision_panoramaEstimation`: the orientation of the images of a panorama, from their
//! matches.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_core::IndexT;
use av_image::ColorConfig;
use av_matching::matches;
use av_sfm::align;
use av_sfm::colorize::colorize;
use av_sfm::panorama::{self, Options, RelativeRotation};
use av_sfm::rotation_averaging::Method;
use av_sfmdata::Parts;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use nalgebra::{Rotation3, Vector3};

use super::tracks_building::{describer_types, load_features, paths};

fn command() -> Command {
    let file = |name: &'static str| Arg::new(name).long(name).value_name("path");
    let folders = |name: &'static str| {
        file(name)
            .num_args(1..)
            .action(ArgAction::Append)
            .required(true)
    };
    let number = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("number")
            .value_parser(value_parser!(f64))
            .default_value(default)
    };
    Command::new("aliceVision_panoramaEstimation")
        .about(
            "Estimates the orientation of a camera around a nodal point for the creation of a \
             360° panorama.\nAliceVision panoramaEstimation",
        )
        .next_help_heading("Required parameters")
        .arg(
            file("input")
                .short('i')
                .required(true)
                .help("SfMData file."),
        )
        .arg(
            file("output")
                .short('o')
                .required(true)
                .help("SfMData file to write."),
        )
        .arg(
            folders("featuresFolders")
                .short('f')
                .help("Folders with the features."),
        )
        .arg(
            folders("matchesFolders")
                .short('m')
                .help("Folders with the matches."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("describerTypes")
                .long("describerTypes")
                .short('d')
                .default_value("sift")
                .help("Comma separated describer types."),
        )
        .arg(
            Arg::new("rotationAveraging")
                .long("rotationAveraging")
                .value_parser(["L1_minimization", "L2_minimization"])
                .ignore_case(true)
                .default_value("L2_minimization")
                .help("How the rotations of all views are found from those between them."),
        )
        .arg(
            Arg::new("relativeRotation")
                .long("relativeRotation")
                .value_parser(["essential_matrix", "homography_matrix", "rotation_matrix"])
                .ignore_case(true)
                .default_value("essential_matrix")
                .help("How the rotation between two views is found from their matches."),
        )
        .arg(
            av_cli::boolean("rotationAveragingWeighting", true)
                .help("Weight each pair of views by its matches."),
        )
        .arg(number("offsetLongitude", "0").help("Turns the panorama sideways, in degrees."))
        .arg(number("offsetLatitude", "0").help("Turns the panorama up or down, in degrees."))
        .arg(
            av_cli::boolean("filterMatches", false)
                .help("Leave out views that a single pair connects to the others."),
        )
        .arg(av_cli::boolean("refine", true).help("Refine the cameras by bundle adjustment."))
        .arg(
            av_cli::boolean("lockAllIntrinsics", false)
                .help("Refine the rotations only, not the cameras' parameters."),
        )
        .arg(
            number("maxAngleToPrior", "5")
                .help("Most degrees between two views' rotation and the one given."),
        )
        .arg(
            number("maxAngleToPriorRefined", "2")
                .help("The same for each match, after refinement."),
        )
        .arg(number("maxAngularError", "100").help("Has no effect, as in upstream."))
        .arg(
            av_cli::boolean("intermediateRefineWithFocal", false)
                .help("Refine the focal length first, before the other parameters."),
        )
        .arg(
            av_cli::boolean("intermediateRefineWithFocalDist", false)
                .help("Refine the focal length and distortion before the principal point."),
        )
        .arg(
            file("outputViewsAndPoses")
                .default_value("")
                .help("SfMData file to write only the views, poses and intrinsics to."),
        )
        .arg(super::hdr::seed_argument())
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match estimate(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("has a value").clone()
}

fn options(arguments: &ArgMatches) -> Options {
    let is = |name: &str, value: &str| get::<String>(arguments, name).eq_ignore_ascii_case(value);
    Options {
        averaging: if is("rotationAveraging", "L1_minimization") {
            Method::L1
        } else {
            Method::L2
        },
        relative: if is("relativeRotation", "essential_matrix") {
            RelativeRotation::Essential
        } else if is("relativeRotation", "homography_matrix") {
            RelativeRotation::Homography
        } else {
            RelativeRotation::Rotation
        },
        weighted: get(arguments, "rotationAveragingWeighting"),
        lock_intrinsics: get(arguments, "lockAllIntrinsics"),
        max_angle_to_prior: get(arguments, "maxAngleToPrior"),
        max_angle_to_prior_refined: get(arguments, "maxAngleToPriorRefined"),
        refine_with_focal: get(arguments, "intermediateRefineWithFocal"),
        refine_with_focal_and_distortion: get(arguments, "intermediateRefineWithFocalDist"),
        seed: super::hdr::seed(arguments),
    }
}

fn estimate(arguments: &ArgMatches) -> anyhow::Result<()> {
    let input: String = get(arguments, "input");
    let mut sfm = av_sfmdata::load(Path::new(&input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;
    ensure!(
        sfm.landmarks.is_empty(),
        "the scene is partly reconstructed already, which is not supported"
    );
    let options = options(arguments);
    let kinds = describer_types(&get::<String>(arguments, "describerTypes"))?;
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let [reading, orienting, refining, coloring] = av_cli::progress().steps([
        ("Read the matches", 1.0),
        ("Find the rotations", 2.0),
        ("Refine the cameras", 4.0),
        ("Color the points", 2.0),
    ]);
    reading.start();
    let feature_folders = paths(arguments, "featuresFolders");
    let match_folders = paths(arguments, "matchesFolders");
    let views: BTreeSet<IndexT> = sfm.views.keys().copied().collect();
    let all = |own: &[PathBuf], given: &[PathBuf]| -> Vec<PathBuf> {
        own.iter().chain(given).cloned().collect()
    };
    let features = load_features(
        &views,
        &all(&sfm.features_folders, &feature_folders),
        &kinds,
    )?;
    let folders = all(&sfm.matches_folders, &match_folders);
    let folders: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
    let mut pairwise = matches::load(&folders)?;
    matches::select(&mut pairwise, &views, &kinds, 0, 0);
    if get(arguments, "filterMatches") {
        panorama::filter_matches(&mut pairwise);
    }
    tracing::info!("{} pairs of views are matched", pairwise.len());
    reading.finish();

    orienting.start();
    let priors = sfm.poses.clone();
    panorama::orient(&mut sfm, &features, &pairwise, &options)?;
    orienting.finish();
    refining.start();
    if get(arguments, "refine") {
        panorama::adjust(&mut sfm, &priors, &features, &pairwise, &options)?;
    }
    refining.finish();

    // To where the given rotations have the first view, or else upright.
    let known = sfm
        .poses
        .iter()
        .find_map(|(id, found)| Some((found.pose.rotation, priors.get(id)?.pose.rotation)));
    let turn = match known {
        Some((found, prior)) => found.transpose() * prior,
        None => align::from_cameras_x_axis(&sfm).rotation.transpose(),
    };
    let about = |axis: Vector3<f64>, name: &str| {
        Rotation3::new(axis * get::<f64>(arguments, name).to_radians()).into_inner()
    };
    let turn =
        turn * about(Vector3::y(), "offsetLongitude") * about(Vector3::x(), "offsetLatitude");
    panorama::turn(&mut sfm, &turn);

    coloring.start();
    panorama::build_landmarks(&mut sfm);
    colorize(&mut sfm, &ColorConfig::from_environment()?)?;
    coloring.finish();

    for folder in feature_folders {
        if !sfm.features_folders.contains(&folder) {
            sfm.features_folders.push(folder);
        }
    }
    for folder in match_folders {
        if !sfm.matches_folders.contains(&folder) {
            sfm.matches_folders.push(folder);
        }
    }
    tracing::info!(
        "{} of {} images have an orientation; {} landmarks",
        sfm.poses.len(),
        sfm.views.len(),
        sfm.landmarks.len()
    );

    let output: String = get(arguments, "output");
    let output = Path::new(&output);
    let save = |path: &Path, parts: Parts| {
        av_sfmdata::save(&sfm, path, parts)
            .with_context(|| format!("cannot write '{}'", path.display()))
    };
    save(output, Parts::ALL)?;
    save(&output.with_file_name("cloud_and_poses.ply"), Parts::ALL)?;
    let cameras: String = get(arguments, "outputViewsAndPoses");
    if !cameras.is_empty() {
        let parts = Parts {
            structure: false,
            observations: false,
            surveys: false,
            constraints: false,
            ancestors: false,
            ..Parts::ALL
        };
        save(Path::new(&cameras), parts)?;
    }
    Ok(())
}
