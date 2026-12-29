//! `aliceVision_sfmExpanding`: adds the other images to a started reconstruction.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_matching::tracks;
use av_sfm::bootstrap::Tracks;
use av_sfm::bundle::BundleOptions;
use av_sfm::expand::{self, Depths, expand_on};
use av_sfm::{resection, smoothness, triangulation};
use av_sfmdata::{Parts, SfmData};
use clap::{Arg, ArgMatches, Command, value_parser};

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name).default_value("");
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
    let flag = av_cli::boolean;

    let command = Command::new("aliceVision_sfmExpanding")
        .about("AliceVision SfM Expanding")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("SfMData file."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("SfMData file to write."),
        )
        .arg(
            Arg::new("tracksFilename")
                .long("tracksFilename")
                .short('t')
                .required(true)
                .help("Tracks file."),
        )
        .next_help_heading("Optional parameters")
        .arg(text("outputViewsAndPoses").help("Also write the views, cameras and poses alone."))
        .arg(
            integer("localizerEstimatorMaxIterations", "50000")
                .help("Most iterations of the robust estimation of a pose."),
        )
        .arg(
            number("localizerEstimatorError", "0")
                .help("Largest error of an inlier of a pose, in pixels. 0: estimated."),
        )
        .arg(flag("enableDepthPrior", true).help("Use the depths in the tracks, if any."))
        .arg(
            flag("ignoreMultiviewOnPrior", false)
                .help("Prefer a point from a depth to one from several views."),
        )
        .arg(
            flag("lockScenePreviouslyReconstructed", false)
                .help("Keep the poses and cameras of the input as they are."),
        )
        .arg(
            flag("useLocalBA", true)
                .short('l')
                .help("Past 100 poses, only adjust what is near the new views."),
        )
        .arg(flag("useTemporalConstraint", false).help(
            "Hold the cameras of image sequences to a smooth path, and give frames without a \
             pose one on it.",
        ));
    let weights = [
        (
            "tscPositionWeight",
            "10",
            "How much smooth positions count.",
        ),
        (
            "tscOrientationWeight",
            "10",
            "How much smooth orientations count.",
        ),
        (
            "tscC0positionWeight",
            "0",
            "Of that, for small changes of position.",
        ),
        ("tscC1positionWeight", "1", "Of that, for an even speed."),
        (
            "tscC2positionWeight",
            "1",
            "Of that, for an even acceleration.",
        ),
        ("tscC0orientationWeight", "0", "Of that, for small turns."),
        (
            "tscC1orientationWeight",
            "1",
            "Of that, for an even speed of turning.",
        ),
        (
            "tscC2orientationWeight",
            "1",
            "Of that, for an even acceleration of turning.",
        ),
        ("tscLand2ViewsRegWeight", "0", "Not ported."),
        ("tscTrajLengthRegWeight", "0", "Not ported."),
    ];
    weights
        .into_iter()
        .fold(command, |command, (name, default, help)| {
            command.arg(number(name, default).help(help))
        })
        .arg(
            integer("localBAGraphDistance", "1")
                .help("How many steps from the new views the local adjustment refines."),
        )
        .arg(
            integer("nbFirstUnstableCameras", "30")
                .help("Up to this many views, the scene is adjusted after each one."),
        )
        .arg(
            integer("maxImagesPerGroup", "30")
                .help("Most views added between two adjustments. 0: no limit."),
        )
        .arg(
            integer("bundleAdjustmentMaxOutliers", "50")
                .help("Adjust again while more outliers than this are left. Negative: never."),
        )
        .arg(integer("weakResectionSize", "100").help(
            "A view whose pose has fewer inliers waits, if another view of its group has more.",
        ))
        .arg(
            integer("minNumberOfObservationsForTriangulation", "2")
                .help("Fewest observations of a point."),
        )
        .arg(
            number("minAngleForTriangulation", "3")
                .help("Smallest angle of a new point, in degrees."),
        )
        .arg(
            number("minAngleForLandmark", "2")
                .help("Smallest angle of a point after adjustment, in degrees."),
        )
        .arg(
            number("maxTriangulationError", "8")
                .help("Largest error of an observation of a new point, in pixels."),
        )
        .arg(
            number("maxReprojectionError", "4")
                .help("Largest error of an observation after adjustment, in feature scales."),
        )
        .arg(integer("maxIterationCount", "50").help("Most iterations of an adjustment."))
        .arg(flag("lockAllIntrinsics", false).help("Keep every camera's parameters as they are."))
        .arg(flag("enableStructureRefinement", true).help("Move the points when adjusting."))
        .arg(
            integer("minNbCamerasToRefinePrincipalPoint", "3").help(
                "Refine the principal point of a camera with this many views. 0 or less: never.",
            ),
        )
        .arg(flag("useRigConstraint", true).help("Rigs are not ported."))
        .arg(integer("rigMinNbCamerasForCalibration", "20").hide(true))
        .arg(flag("enableObservationsWeighting", false).help("Not ported."))
        .arg(number("lossParameter", "16").help("Width of the Huber loss, in feature scales."))
        .arg(
            text("meshFilename")
                .short('m')
                .help("Mesh of the place, in whose frame the poses are: points are put on it."),
        )
        .arg(integer("randomSeed", "5489").help("Seed of the random numbers. -1: a random one."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(expand_scene(&matches))
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("is present").clone()
}

/// A count given as an integer; negative ones are read as upstream's unsigned parameters
/// take them, as more than anything.
fn count(matches: &ArgMatches, name: &str) -> usize {
    usize::try_from(get::<i64>(matches, name)).unwrap_or(usize::MAX)
}

fn options(arguments: &ArgMatches) -> expand::Options {
    let number = |name| get::<f64>(arguments, name);
    let flag = |name| get::<bool>(arguments, name);
    let error = number("localizerEstimatorError");
    let seed = super::seed(arguments);
    expand::Options {
        resection: resection::Options {
            iterations: count(arguments, "localizerEstimatorMaxIterations"),
            precision: if error > 0.0 { error } else { f64::INFINITY },
        },
        triangulation: triangulation::Options {
            min_observations: count(arguments, "minNumberOfObservationsForTriangulation"),
            max_error: number("maxTriangulationError"),
            max_pair_error: number("maxTriangulationError"),
            min_angle: number("minAngleForTriangulation"),
        },
        depths: match (flag("enableDepthPrior"), flag("ignoreMultiviewOnPrior")) {
            (false, _) => Depths::Ignored,
            (true, false) => Depths::Added,
            (true, true) => Depths::Preferred,
        },
        bundle: BundleOptions {
            max_iterations: count(arguments, "maxIterationCount"),
            huber: number("lossParameter"),
            min_views_for_center: usize::try_from(get::<i64>(
                arguments,
                "minNbCamerasToRefinePrincipalPoint",
            ))
            .unwrap_or(0),
            refine_structure: flag("enableStructureRefinement"),
            smoothness: flag("useTemporalConstraint").then(|| smoothness::Weights {
                positions: number("tscPositionWeight"),
                orientations: number("tscOrientationWeight"),
                position_orders: [
                    number("tscC0positionWeight"),
                    number("tscC1positionWeight"),
                    number("tscC2positionWeight"),
                ],
                orientation_orders: [
                    number("tscC0orientationWeight"),
                    number("tscC1orientationWeight"),
                    number("tscC2orientationWeight"),
                ],
            }),
            ..BundleOptions::default()
        },
        weak_resection: count(arguments, "weakResectionSize"),
        group_size: count(arguments, "maxImagesPerGroup"),
        single_until: count(arguments, "nbFirstUnstableCameras"),
        max_reprojection_error: number("maxReprojectionError"),
        min_landmark_angle: number("minAngleForLandmark"),
        max_outliers: count(arguments, "bundleAdjustmentMaxOutliers"),
        local_distance: flag("useLocalBA").then(|| count(arguments, "localBAGraphDistance")),
        seed,
    }
}

/// Fails on what the scene or the arguments ask for that is not ported.
fn check(arguments: &ArgMatches, sfm: &SfmData) -> anyhow::Result<()> {
    if get(arguments, "useTemporalConstraint") {
        for name in ["tscLand2ViewsRegWeight", "tscTrajLengthRegWeight"] {
            if get::<f64>(arguments, name) != 0.0 {
                bail!("--{name} is not ported yet");
            }
        }
    }
    if get(arguments, "enableObservationsWeighting") {
        bail!("weighting observations is not ported yet (--enableObservationsWeighting)");
    }
    if !sfm.rigs.is_empty() {
        bail!("camera rigs are not ported yet");
    }
    Ok(())
}

/// Locks the reconstruction of the input, and keeps the cleanup from erasing it.
fn lock_reconstructed(sfm: &mut SfmData) {
    let used: Vec<_> = sfm
        .views
        .values()
        .filter(|view| sfm.camera(view).is_some())
        .filter_map(|view| view.intrinsic)
        .collect();
    for camera in sfm.poses.values_mut() {
        camera.locked = true;
        camera.removable = false;
    }
    for id in used {
        if let Some(intrinsic) = sfm.intrinsics.get_mut(&id) {
            intrinsic.locked = true;
        }
    }
}

/// Says how far the surveyed points are from where they were marked, and were in the survey.
fn report_surveys(sfm: &SfmData) {
    for (id, points) in &sfm.survey_points {
        let Some((camera, pose)) = sfm.views.get(id).and_then(|view| sfm.camera(view)) else {
            continue;
        };
        for point in points {
            let seen = camera.project(pose.to_camera(point.position));
            tracing::info!(
                "view {id}: a surveyed point is {:.2} pixels off, {:.2} in the survey",
                (seen - point.observed).norm(),
                point.residual.norm()
            );
        }
    }
}

fn save(sfm: &SfmData, path: &str, parts: Parts) -> anyhow::Result<()> {
    av_sfmdata::save(sfm, Path::new(path), parts).with_context(|| format!("cannot write '{path}'"))
}

fn expand_scene(arguments: &ArgMatches) -> anyhow::Result<()> {
    let [reading, expanding, writing] = av_cli::progress().steps([
        ("Read the tracks", 1.0),
        ("Place the cameras", 20.0),
        ("Write the scene", 1.0),
    ]);
    reading.start();
    let input: String = get(arguments, "input");
    let mut sfm = av_sfmdata::load(Path::new(&input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    if sfm.views.values().all(|view| sfm.camera(view).is_none()) {
        tracing::info!("no view has a pose yet: there is nothing to expand");
        return Ok(());
    }
    if get(arguments, "lockScenePreviouslyReconstructed") {
        lock_reconstructed(&mut sfm);
    }
    if get(arguments, "lockAllIntrinsics") {
        for intrinsic in sfm.intrinsics.values_mut() {
            intrinsic.locked = true;
        }
    }

    let file: String = get(arguments, "tracksFilename");
    let all = tracks::load(Path::new(&file))
        .with_context(|| format!("cannot read the tracks file '{file}'"))?;
    check(arguments, &sfm)?;
    let mesh: String = get(arguments, "meshFilename");
    let mesh = match mesh.as_str() {
        "" => None,
        file => Some(super::ray_mesh(file)?),
    };
    if mesh.is_some() && !get::<bool>(arguments, "enableDepthPrior") {
        tracing::warn!("the mesh is not used without --enableDepthPrior");
    }
    let per_view = tracks::per_view(&all);
    let tracks = Tracks {
        all: &all,
        per_view: &per_view,
    };

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 100))
        .build_global()
        .context("cannot start the threads")?;

    let output: String = get(arguments, "output");
    reading.then(&expanding);
    let grown = expand_on(
        mesh.as_ref(),
        &mut sfm,
        &tracks,
        &options(arguments),
        &expanding,
    );
    if let Err(error) = grown {
        // What has been done so far is kept: it can be resumed from.
        tracing::error!("saving the partial scene to '{output}'");
        save(&sfm, &output, Parts::ALL)?;
        return Err(error.into());
    }
    report_surveys(&sfm);
    expanding.then(&writing);
    save(&sfm, &output, Parts::ALL)?;

    let cameras: String = get(arguments, "outputViewsAndPoses");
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
        save(&sfm, &cameras, parts)?;
    }
    Ok(())
}
