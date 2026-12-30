//! `aliceVision_relativePoseEstimating`: the relative pose of pairs of images, from their
//! tracks.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use av_core::IndexT;
use av_matching::pairs::{self, Pairs};
use av_matching::tracks::{self, StoredTracks};
use av_numeric::random::Mt19937;
use av_sfm::relative_pose::{self, Options, Side};
use av_sfmdata::SfmData;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use rayon::prelude::*;

fn command() -> Command {
    let integer = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("integer")
            .value_parser(value_parser!(i64))
            .default_value(default)
    };

    Command::new("aliceVision_relativePoseEstimating")
        .about("AliceVision relativePoseEstimating")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("SfMData file."),
        )
        .arg(
            Arg::new("tracksFilename")
                .long("tracksFilename")
                .short('t')
                .required(true)
                .help("Tracks file."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Folder to write the pairs file to."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            av_cli::boolean("enforcePureRotation", false)
                .short('e')
                .help("Fit a rotation alone, without translation."),
        )
        .arg(integer("countIterations", "1024").help("Iterations of the robust estimation."))
        .arg(integer("minInliers", "35").help("Fewest points that must fit a pair's model."))
        .arg(
            Arg::new("distanceThreshold")
                .long("distanceThreshold")
                .value_name("number")
                .value_parser(value_parser!(f64))
                .default_value("4")
                .help("Largest error of an inlier, in pixels. 0: chosen by the estimation."),
        )
        .arg(
            Arg::new("imagePairsList")
                .long("imagePairsList")
                .short('l')
                .num_args(1..)
                .action(ArgAction::Append)
                .help(
                    "Lists of the pairs to estimate, each in both directions. Every pair with \
                     a common track if none is given.",
                ),
        )
        .arg(integer("rangeIteration", "0").help("Which part of the pairs to estimate."))
        .arg(integer("rangeBlocksCount", "1").help("Into how many parts the pairs are split."))
        .arg(integer("randomSeed", "5489").help("Seed of the random numbers. -1: a random one."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(estimate_poses(&matches))
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("is present").clone()
}

fn count(matches: &ArgMatches, name: &str) -> usize {
    usize::try_from(get::<i64>(matches, name)).unwrap_or(0)
}

/// The pairs to estimate: those listed, both ways round, or those the tracks connect.
fn pairs_of(lists: &[PathBuf], tracks: &StoredTracks) -> anyhow::Result<Pairs> {
    if lists.is_empty() {
        return Ok(tracks::covisible_pairs(tracks));
    }
    let mut listed = Pairs::new();
    for list in lists {
        pairs::read(list, &mut listed)
            .with_context(|| format!("cannot read the pair list '{}'", list.display()))?;
    }
    let reversed: Vec<_> = listed.iter().map(|&(a, b)| (b, a)).collect();
    listed.extend(reversed);
    Ok(listed)
}

fn side<'a>(
    sfm: &'a SfmData,
    tracks: &StoredTracks,
    view: IndexT,
    common: &[usize],
) -> anyhow::Result<Side<'a>> {
    let camera = sfm
        .views
        .get(&view)
        .with_context(|| format!("view {view} is not in the scene"))?
        .intrinsic
        .and_then(|id| sfm.intrinsics.get(&id))
        .with_context(|| format!("view {view} has no camera"))?;
    let points = common
        .iter()
        .filter_map(|number| tracks[number].observation(view))
        .map(|o| o.coords.into())
        .collect();
    Ok(Side {
        view,
        camera,
        points,
    })
}

fn estimate_poses(arguments: &ArgMatches) -> anyhow::Result<()> {
    let [reading, estimating, writing] = av_cli::progress().steps([
        ("Read the tracks", 1.0),
        ("Estimate the relative poses", 10.0),
        ("Write the poses", 1.0),
    ]);
    reading.start();
    let input: String = get(arguments, "input");
    let sfm = av_sfmdata::load(Path::new(&input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    let file: String = get(arguments, "tracksFilename");
    let tracks = tracks::load(Path::new(&file))
        .with_context(|| format!("cannot read the tracks file '{file}'"))?;

    let lists: Vec<PathBuf> = arguments
        .get_many::<String>("imagePairsList")
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect();
    let all: Vec<(IndexT, IndexT)> = pairs_of(&lists, &tracks)?.into_iter().collect();
    let iteration: i64 = get(arguments, "rangeIteration");
    let part = super::part(all.len(), iteration, get(arguments, "rangeBlocksCount"));
    let chunk = &all[part];
    tracing::info!("estimating {} of {} image pairs", chunk.len(), all.len());

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let options = Options {
        min_inliers: count(arguments, "minInliers"),
        iterations: count(arguments, "countIterations"),
        distance_threshold: get(arguments, "distanceThreshold"),
        rotation_only: get(arguments, "enforcePureRotation"),
    };
    let seed = super::seed(arguments);
    let per_view: BTreeMap<IndexT, Vec<usize>> = tracks::per_view(&tracks);
    // Views of listed pairs that see no track have nothing in common.
    let seen: BTreeSet<IndexT> = per_view.keys().copied().collect();

    reading.then(&estimating);
    estimating.set_total(chunk.len() as u64);
    let poses: Vec<_> = chunk
        .par_iter()
        .inspect(|_| estimating.add(1))
        .filter(|(a, b)| seen.contains(a) && seen.contains(b))
        .map(|&(reference, next)| {
            let common = tracks::common(&per_view[&reference], &per_view[&next]);
            if common.is_empty() {
                return Ok(None);
            }
            // Seeded by the pair, so that threads and chunks change nothing.
            let mut generator = Mt19937::from_seed_sequence(&[seed, reference, next]);
            Ok(relative_pose::estimate(
                &options,
                &side(&sfm, &tracks, reference, &common)?,
                &side(&sfm, &tracks, next, &common)?,
                &mut generator,
            ))
        })
        .collect::<anyhow::Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();

    estimating.then(&writing);
    let folder: String = get(arguments, "output");
    let path = Path::new(&folder).join(format!("pairs_{iteration}.json"));
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut data = Vec::new();
    relative_pose::write(&mut data, &poses)?;
    fs::write(&temporary, data)
        .and_then(|()| fs::rename(&temporary, &path))
        .with_context(|| format!("cannot write '{}'", path.display()))?;
    tracing::info!("{} pairs have a relative pose", poses.len());
    Ok(())
}
