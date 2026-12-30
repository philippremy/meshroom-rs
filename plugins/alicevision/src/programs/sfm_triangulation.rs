//! `aliceVision_sfmTriangulation`: makes the points of a scene from matches and its cameras.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, bail, ensure};
use av_core::IndexT;
use av_image::ColorConfig;
use av_matching::tracks::{self, Features, Observation, StoredTrack, StoredTracks, Track};
use av_matching::{matches, matches::PairwiseMatches};
use av_numeric::random::Mt19937;
use av_sfm::colorize::colorize;
use av_sfm::triangulation::{Options, cameras, triangulate_tracks};
use av_sfmdata::Parts;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};

use super::seed;
use super::tracks_building::{describer_types, load_features, paths};

/// The largest error of a point that only two views see, in pixels, and of others.
const MAX_PAIR_ERROR: f64 = 4.0;
const MAX_ERROR: f64 = 8.0;

fn command() -> Command {
    let file =
        |name: &'static str, short: char| Arg::new(name).long(name).short(short).required(true);
    let folders = |name: &'static str, short: char| {
        Arg::new(name)
            .long(name)
            .short(short)
            .num_args(1..)
            .action(ArgAction::Append)
    };
    let count = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("integer")
            .value_parser(value_parser!(u32))
            .default_value(default)
    };
    let number = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("number")
            .value_parser(value_parser!(f64))
            .default_value(default)
    };
    Command::new("aliceVision_sfmTriangulation")
        .about("AliceVision SfM Triangulation")
        .next_help_heading("Required parameters")
        .arg(file("input", 'i').help("SfMData file with the cameras."))
        .arg(file("output", 'o').help("SfMData file to write."))
        .arg(folders("featuresFolders", 'f').help("Folders with the features."))
        .arg(folders("matchesFolders", 'm').help("Folders with the matches."))
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("extraInfoFolder")
                .long("extraInfoFolder")
                .default_value("")
                .help("Folder for the point cloud with the cameras. Empty: next to the output."),
        )
        .arg(
            Arg::new("describerTypes")
                .long("describerTypes")
                .short('d')
                .default_value("sift")
                .help("Comma separated describer types."),
        )
        .arg(
            Arg::new("interFileExtension")
                .long("interFileExtension")
                .default_value(".ply")
                .help("Extension of the point cloud with the cameras."),
        )
        .arg(
            count("maxNumberOfMatches", "0")
                .help("Most matches to use of a pair, for each describer type. 0: all."),
        )
        .arg(
            count("minNumberOfMatches", "0")
                .help("Pairs with fewer matches of a describer type are not used. 0: no limit."),
        )
        .arg(number("minAngleForTriangulation", "3").help("Smallest angle of a point, in degrees."))
        .arg(number("minAngleForLandmark", "2").help("Without effect, as upstream."))
        .arg(
            count("minNumberOfObservationsForTriangulation", "2")
                .help("Fewest observations of a point; it always needs two."),
        )
        .arg(av_cli::boolean("useRigConstraint", true).help("Without effect, as upstream."))
        .arg(count("rigMinNbCamerasForCalibration", "20").help("Without effect, as upstream."))
        .arg(
            Arg::new("observationConstraint")
                .long("observationConstraint")
                .value_parser(["basic", "scale"])
                .default_value("basic")
                .help("Whether the observations of the points keep the scales of the features."),
        )
        .arg(
            av_cli::boolean("computeStructureColor", true)
                .help("Give the points the colors of the images."),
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

/// The tracks with where their features are; by number, in their order.
fn with_features(tracks: Vec<Track>, features: &Features, scales: bool) -> Option<StoredTracks> {
    let observation = |track: &Track, &(view, feature): &(IndexT, u32)| {
        let point = (features.get(&(view, track.describer))?).get(feature as usize)?;
        let observation = Observation {
            feature,
            coords: [f64::from(point.x), f64::from(point.y)],
            scale: if scales { f64::from(point.scale) } else { 0.0 },
            depth: -1.0,
        };
        Some((view, observation))
    };
    (tracks.into_iter().enumerate())
        .map(|(number, track)| {
            let observations = (track.features.iter())
                .map(|seen| observation(&track, seen))
                .collect::<Option<Vec<_>>>()?;
            let stored = StoredTrack {
                describer: track.describer,
                observations,
            };
            Some((number, stored))
        })
        .collect()
}

/// Adds the folders that are not there yet.
fn add_folders(to: &mut Vec<PathBuf>, folders: Vec<PathBuf>) {
    for folder in folders {
        let folder = std::path::absolute(&folder).unwrap_or(folder);
        if !to.contains(&folder) {
            to.push(folder);
        }
    }
}

fn triangulate(arguments: &ArgMatches) -> anyhow::Result<()> {
    let [reading, loading, triangulating, coloring, writing] = av_cli::progress().steps([
        ("Read the features", 4.0),
        ("Read the matches", 1.0),
        ("Triangulate the points", 3.0),
        ("Color the points", 4.0),
        ("Write the scene", 2.0),
    ]);
    reading.start();
    let kinds = describer_types(&get::<String>(arguments, "describerTypes"))?;
    let fewest = get::<u32>(arguments, "minNumberOfMatches") as usize;
    let most = get::<u32>(arguments, "maxNumberOfMatches") as usize;
    ensure!(
        most == 0 || fewest <= most,
        "--minNumberOfMatches is larger than --maxNumberOfMatches"
    );
    let input: String = get(arguments, "input");
    let mut sfm = av_sfmdata::load(Path::new(&input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    // All but the views and cameras is made anew.
    sfm.landmarks.clear();
    sfm.constraints_2d.clear();
    sfm.constraint_points.clear();
    sfm.rotation_priors.clear();
    sfm.survey_points.clear();
    let posed = cameras(&sfm).len();
    ensure!(posed > 0, "no view of the scene has a camera");
    // Matches of the others still join tracks.
    let views: BTreeSet<IndexT> = sfm.views.keys().copied().collect();

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    add_folders(
        &mut sfm.features_folders,
        paths(arguments, "featuresFolders"),
    );
    add_folders(&mut sfm.matches_folders, paths(arguments, "matchesFolders"));
    let features = load_features(&views, &sfm.features_folders, &kinds, &reading)?;
    reading.then(&loading);
    let folders: Vec<&Path> = sfm.matches_folders.iter().map(PathBuf::as_path).collect();
    let mut pairwise: PairwiseMatches = matches::load(&folders)?;
    matches::select(&mut pairwise, &views, &kinds, fewest, most);
    ensure!(
        !pairwise.is_empty(),
        "there are no matches between the views"
    );
    let found = tracks::build(&pairwise, true, 2);
    drop(pairwise);
    let scales = get::<String>(arguments, "observationConstraint") == "scale";
    let Some(tracks) = with_features(found.tracks, &features, scales) else {
        bail!("the matches do not belong to the features: they name some that do not exist");
    };
    drop(features);

    loading.then(&triangulating);
    let least = get::<u32>(arguments, "minNumberOfObservationsForTriangulation") as usize;
    let options = Options {
        min_observations: least.max(2),
        max_error: MAX_ERROR,
        max_pair_error: MAX_PAIR_ERROR,
        min_angle: get(arguments, "minAngleForTriangulation"),
    };
    let numbers: Vec<usize> = tracks.keys().copied().collect();
    let mut generator = Mt19937::new(seed(arguments));
    let made = triangulate_tracks(
        &options,
        &cameras(&sfm),
        &tracks,
        &numbers,
        &mut generator,
        &triangulating,
    );
    sfm.landmarks = (made.into_iter())
        .filter_map(|made| Some((made.number as IndexT, made.landmark?)))
        .collect();
    tracing::info!(
        "{} landmarks of {} tracks, from {posed} views with a camera",
        sfm.landmarks.len(),
        tracks.len()
    );

    triangulating.then(&coloring);
    if get(arguments, "computeStructureColor") {
        colorize(&mut sfm, &ColorConfig::from_environment()?, &coloring)?;
    }
    coloring.then(&writing);
    let output = PathBuf::from(get::<String>(arguments, "output"));
    let mut folder = PathBuf::from(get::<String>(arguments, "extraInfoFolder"));
    if folder.as_os_str().is_empty() {
        folder = output.parent().unwrap_or(Path::new("")).to_owned();
    } else {
        std::fs::create_dir_all(&folder)
            .with_context(|| format!("cannot make the folder '{}'", folder.display()))?;
    }
    let extension: String = get(arguments, "interFileExtension");
    let extension = extension.trim_start_matches('.');
    let cloud = folder.join(format!("cloud_and_poses.{extension}"));
    let parts = Parts {
        ancestors: false,
        observations: false,
        surveys: false,
        constraints: false,
        ..Parts::ALL
    };
    av_sfmdata::save(&sfm, &cloud, parts)
        .with_context(|| format!("cannot write '{}'", cloud.display()))?;
    av_sfmdata::save(&sfm, &output, Parts::ALL)
        .with_context(|| format!("cannot write '{}'", output.display()))
}

#[cfg(test)]
mod tests {
    use av_features::{DescriberType, PointFeature};

    use super::*;

    #[test]
    fn tracks_get_the_places_of_their_features() {
        let sift = DescriberType::Sift;
        let point = |x: f32| PointFeature {
            x,
            y: 2.0 * x,
            scale: 3.0,
            orientation: 0.0,
        };
        let features: Features = [
            ((1, sift), vec![point(1.0), point(2.0)]),
            ((4, sift), vec![point(5.0)]),
        ]
        .into();
        let track = |features: &[(IndexT, u32)]| Track {
            describer: sift,
            features: features.to_vec(),
        };
        let tracks = with_features(vec![track(&[(1, 1), (4, 0)])], &features, false).unwrap();
        let coords: Vec<_> = (tracks[&0].observations.iter())
            .map(|(view, o)| (*view, o.feature, o.coords, o.scale))
            .collect();
        assert_eq!(coords, [(1, 1, [2.0, 4.0], 0.0), (4, 0, [5.0, 10.0], 0.0)]);
        assert!(with_features(vec![track(&[(1, 2)])], &features, false).is_none());
    }
}
