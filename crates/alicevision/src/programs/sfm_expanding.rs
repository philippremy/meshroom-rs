//! `aliceVision_sfmExpanding`: adds the other images to a started reconstruction.

use std::ffi::OsString;
use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_matching::tracks::{self, StoredTracks};
use av_sfm::bootstrap::Tracks;
use av_sfm::bundle::{self, BundleOptions};
use av_sfm::expand::{self, expand};
use av_sfm::{resection, triangulation};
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
        .arg(flag("useTemporalConstraint", false).help("Not ported."));
    // The weights of the temporal constraint, which is not ported.
    let weights = [
        "tscPositionWeight",
        "tscOrientationWeight",
        "tscC0positionWeight",
        "tscC1positionWeight",
        "tscC2positionWeight",
        "tscC0orientationWeight",
        "tscC1orientationWeight",
        "tscC2orientationWeight",
        "tscLand2ViewsRegWeight",
        "tscTrajLengthRegWeight",
    ];
    weights
        .into_iter()
        .fold(command, |command, name| {
            command.arg(
                Arg::new(name)
                    .long(name)
                    .value_parser(value_parser!(f64))
                    .hide(true),
            )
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
                .help("Mesh to take points from. Not ported."),
        )
        .arg(integer("randomSeed", "5489").help("Seed of the random numbers. -1: a random one."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match expand_scene(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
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
    let seed = u32::try_from(get::<i64>(arguments, "randomSeed"))
        .unwrap_or_else(|_| RandomState::new().hash_one(0u8) as u32);
    expand::Options {
        resection: resection::Options {
            iterations: count(arguments, "localizerEstimatorMaxIterations"),
            precision: if error > 0.0 { error } else { f64::INFINITY },
        },
        triangulation: triangulation::Options {
            min_observations: count(arguments, "minNumberOfObservationsForTriangulation"),
            max_error: number("maxTriangulationError"),
            min_angle: number("minAngleForTriangulation"),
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
fn check(arguments: &ArgMatches, sfm: &SfmData, tracks: &StoredTracks) -> anyhow::Result<()> {
    if !get::<String>(arguments, "meshFilename").is_empty() {
        bail!("taking points from a mesh is not ported yet (--meshFilename)");
    }
    if get(arguments, "useTemporalConstraint") {
        bail!("the temporal constraint is not ported yet (--useTemporalConstraint)");
    }
    if get(arguments, "enableObservationsWeighting") {
        bail!("weighting observations is not ported yet (--enableObservationsWeighting)");
    }
    if !sfm.rigs.is_empty() {
        bail!("camera rigs are not ported yet");
    }
    let has_depths = || {
        tracks
            .values()
            .any(|track| track.observations.iter().any(|(_, o)| o.depth >= 0.0))
    };
    if get(arguments, "enableDepthPrior") && has_depths() {
        bail!("depths in tracks are not ported yet; --enableDepthPrior 0 leaves them out");
    }
    for view in sfm.views.values() {
        if let Some(intrinsic) = view.intrinsic.and_then(|id| sfm.intrinsics.get(&id)) {
            bundle::supports(intrinsic)?;
        }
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

fn save(sfm: &SfmData, path: &str, parts: Parts) -> anyhow::Result<()> {
    av_sfmdata::save(sfm, Path::new(path), parts).with_context(|| format!("cannot write '{path}'"))
}

fn expand_scene(arguments: &ArgMatches) -> anyhow::Result<()> {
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
    check(arguments, &sfm, &all)?;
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
    if let Err(error) = expand(&mut sfm, &tracks, &options(arguments)) {
        // What has been done so far is kept: it can be resumed from.
        tracing::error!("saving the partial scene to '{output}'");
        save(&sfm, &output, Parts::ALL)?;
        return Err(error.into());
    }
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
