//! `aliceVision_sfmBootstrapping`: starts a reconstruction from a pair of images.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_core::IndexT;
use av_matching::tracks;
use av_sfm::bootstrap::{self, Angles, Tracks};
use av_sfm::relative_pose::{self, RelativePose};
use av_sfmdata::{Parts, SfmData};
use av_system::progress::Progress;
use clap::{Arg, ArgMatches, Command, value_parser};

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name).default_value("");
    let angle = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("degrees")
            .value_parser(value_parser!(f64))
            .default_value(default)
    };

    Command::new("aliceVision_sfmBootstrapping")
        .about("AliceVision sfmBootstrapping")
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
            Arg::new("method")
                .long("method")
                .required(true)
                .value_parser(["classic", "mesh", "mesh_single", "depth"])
                .ignore_case(true)
                .help("How to start: classic, from the pairs' relative poses, or depth, from the depths in the tracks, mesh, from what a view with a pose sees on a mesh and a second one, or mesh_single, from the former alone."),
        )
        .arg(
            Arg::new("tracksFilename")
                .long("tracksFilename")
                .short('t')
                .required(true)
                .help("Tracks file."),
        )
        .next_help_heading("Optional parameters")
        .arg(text("pairs").help("Folder of the pairs files."))
        .arg(text("outputViewsAndPoses").help("Also write the views, cameras and poses alone."))
        .arg(
            angle("minAngleSoftInitialPair", "5")
                .help("Below this angle a pair is only taken if there is no other."),
        )
        .arg(angle("minAngleHardInitialPair", "1").help("Smallest angle of a usable pair."))
        .arg(angle("maxAngleInitialPair", "40").help("Largest angle of a usable pair."))
        .arg(
            text("meshFilename")
                .short('m')
                .help("Mesh, for the methods mesh and mesh_single."),
        )
        .arg(text("initialPairA").help("Id, path or file name of an image to start from."))
        .arg(text("initialPairB").help("The other image to start from."))
        .arg(
            Arg::new("randomSeed")
                .long("randomSeed")
                .value_name("integer")
                .value_parser(value_parser!(i64))
                .default_value("5489")
                .help("Seed of the random numbers. -1: a random one. Unused by classic."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(bootstrap_scene(&matches))
}

fn get<'a>(matches: &'a ArgMatches, name: &str) -> &'a str {
    matches.get_one::<String>(name).expect("is present")
}

/// The views a pair must hold one of, and the view it must hold besides.
struct Filters {
    any_of: Vec<IndexT>,
    and: Option<IndexT>,
}

impl Filters {
    fn new(sfm: &SfmData, first: &str, second: &str) -> anyhow::Result<Self> {
        if !first.is_empty() && first == second {
            bail!("the two images of the initial pair must differ");
        }
        let find = |name: &str| -> anyhow::Result<Option<IndexT>> {
            if name.is_empty() {
                return Ok(None);
            }
            sfm.find_view(name)
                .map(Some)
                .with_context(|| format!("there is no view '{name}' for the initial pair"))
        };
        let mut any_of: Vec<IndexT> = find(first)?.into_iter().collect();
        let and = find(second)?;
        // With no image asked for, the pair is to hold one whose pose is known, if any is.
        if any_of.is_empty() {
            any_of = posed(sfm);
        }
        Ok(Self { any_of, and })
    }

    fn pass(&self, pair: &RelativePose) -> bool {
        let holds = |view: IndexT| pair.reference == view || pair.next == view;
        (self.any_of.is_empty() || self.any_of.iter().any(|&v| holds(v)))
            && self.and.is_none_or(holds)
    }
}

/// The views with a camera and a pose.
fn posed(sfm: &SfmData) -> Vec<IndexT> {
    sfm.views
        .iter()
        .filter(|(_, view)| sfm.camera(view).is_some())
        .map(|(&id, _)| id)
        .collect()
}

/// Whether a file name is that of a pairs file: `pairs_<number>.json`.
fn is_pairs_file(name: &str) -> bool {
    name.strip_prefix("pairs_")
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// The pairs of all pairs files in a folder, by their views.
pub(super) fn read_pairs(folder: &Path) -> anyhow::Result<Vec<RelativePose>> {
    let cannot_list = || format!("cannot list the pairs folder '{}'", folder.display());
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(folder).with_context(cannot_list)? {
        let path = entry.with_context(cannot_list)?.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(is_pairs_file)
            && path.is_file()
        {
            files.push(path);
        }
    }
    files.sort();
    let mut pairs = Vec::new();
    for file in files {
        let read = fs::read(&file).and_then(|data| relative_pose::read(&data));
        let read = read.with_context(|| format!("cannot read '{}'", file.display()))?;
        pairs.extend(read);
    }
    pairs.sort_by_key(|pair| (pair.reference, pair.next));
    Ok(pairs)
}

fn bootstrap_scene(arguments: &ArgMatches) -> anyhow::Result<()> {
    let method = get(arguments, "method").to_ascii_lowercase();
    let on_mesh = ["mesh", "mesh_single"].contains(&method.as_str());
    let [reading, choosing, starting, writing] = av_cli::progress().steps([
        ("Read the tracks", 2.0),
        ("Choose the pair to start from", 3.0),
        ("Place the first points", 1.0),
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

    let filters = Filters::new(
        &sfm,
        get(arguments, "initialPairA"),
        get(arguments, "initialPairB"),
    )?;
    let folder = get(arguments, "pairs");
    let mut pairs = Vec::new();
    // Meshroom's templates give no folder where none is needed.
    if method != "mesh_single" {
        if folder.is_empty() {
            bail!("no pairs folder is given (--pairs)");
        }
        pairs = read_pairs(Path::new(folder))?;
        pairs.retain(|pair| filters.pass(pair));
        tracing::info!("{} pairs to choose from", pairs.len());
    }
    if !on_mesh && posed(&sfm).len() >= 2 {
        bail!("the scene is started already: two of its views have poses");
    }

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    if on_mesh {
        let known = posed(&sfm);
        let views: Vec<IndexT> = (filters.any_of.iter().copied())
            .filter(|view| known.contains(view))
            .collect();
        if views.is_empty() {
            bail!(
                "no view to start from has a pose in the mesh's frame (sfmPoseInjecting gives it one)"
            );
        }
        let file = get(arguments, "meshFilename");
        if file.is_empty() {
            bail!("no mesh is given (--meshFilename)");
        }
        bootstrap::start_on(&super::ray_mesh(file)?, &mut sfm, &tracks, &views);
        tracing::info!("{} landmarks on the mesh", sfm.landmarks.len());
        if sfm.landmarks.is_empty() {
            bail!("the views with a pose see none of the tracks on the mesh");
        }
        if method == "mesh_single" {
            reading.then(&choosing);
            choosing.then(&starting);
            return write(arguments, sfm, &starting, &writing);
        }
        pairs.retain(|pair| known.contains(&pair.reference) != known.contains(&pair.next));
    }

    if method == "depth" {
        reading.then(&choosing);
        start_from_depths(&mut sfm, &tracks, &pairs, super::seed(arguments), &choosing)?;
        choosing.then(&starting);
        return write(arguments, sfm, &starting, &writing);
    }

    let angle = |name: &str| *arguments.get_one::<f64>(name).expect("has a default");
    let angles = Angles {
        hard_minimum: angle("minAngleHardInitialPair"),
        soft_minimum: angle("minAngleSoftInitialPair"),
        maximum: angle("maxAngleInitialPair"),
    };
    reading.then(&choosing);
    let choice = bootstrap::best_pair(&sfm, &tracks, &pairs, angles, &choosing)?
        .context("no pair is usable to start from")?;
    choosing.then(&starting);
    if !on_mesh {
        bootstrap::start(&mut sfm, &tracks, choice.pair)?;
    } else if !bootstrap::add_second(&mut sfm, &tracks, choice.pair, super::seed(arguments))? {
        bail!("the second image of the best pair cannot be placed");
    }

    tracing::info!("starting from the pair with score {}:", choice.score);
    for view in [choice.pair.reference, choice.pair.next] {
        tracing::info!(" - {}", sfm.views[&view].image.path);
    }
    tracing::info!(
        "{} landmarks, seen under a median angle of {:.2} degrees",
        sfm.landmarks.len(),
        choice.angle
    );

    write(arguments, sfm, &starting, &writing)
}

/// Starts from the depths that the tracks hold.
fn start_from_depths(
    sfm: &mut SfmData,
    tracks: &Tracks,
    pairs: &[RelativePose],
    seed: u32,
    choosing: &Progress,
) -> anyhow::Result<()> {
    let has_depths =
        (tracks.all.values()).any(|track| track.observations.iter().any(|(_, o)| o.depth > 0.0));
    if !has_depths {
        bail!("the tracks have no depths: depthmapTracksInjecting adds them");
    }
    let pair = bootstrap::best_depth_pair(sfm, tracks, pairs, seed, choosing)?
        .context("no pair is usable to start from")?;
    if !bootstrap::start_from_depths(sfm, tracks, pair, seed)? {
        bail!("the second image of the best pair cannot be placed");
    }
    tracing::info!("starting from the depths of the first image of:");
    for view in [pair.reference, pair.next] {
        tracing::info!(" - {}", sfm.views[&view].image.path);
    }
    tracing::info!("{} landmarks", sfm.landmarks.len());
    Ok(())
}

fn write(
    arguments: &ArgMatches,
    mut sfm: SfmData,
    starting: &Progress,
    writing: &Progress,
) -> anyhow::Result<()> {
    for view in posed(&sfm) {
        sfm.views.get_mut(&view).expect("was just listed").resection = Some(0);
    }

    starting.then(writing);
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
