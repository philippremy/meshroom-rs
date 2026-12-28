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
                .help("How to start. Only classic, from the pairs' relative poses, is ported."),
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
                .help("Mesh, for the methods that use one."),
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
fn read_pairs(folder: &Path, filters: &Filters) -> anyhow::Result<Vec<RelativePose>> {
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
        pairs.extend(read.into_iter().filter(|pair| filters.pass(pair)));
    }
    pairs.sort_by_key(|pair| (pair.reference, pair.next));
    Ok(pairs)
}

fn bootstrap_scene(arguments: &ArgMatches) -> anyhow::Result<()> {
    let method = get(arguments, "method").to_ascii_lowercase();
    if method != "classic" {
        bail!("the method '{method}' is not ported yet");
    }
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
    if folder.is_empty() {
        bail!("no pairs folder is given (--pairs)");
    }
    let pairs = read_pairs(Path::new(folder), &filters)?;
    tracing::info!("{} pairs to choose from", pairs.len());
    if posed(&sfm).len() >= 2 {
        bail!("the scene is started already: two of its views have poses");
    }

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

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
    bootstrap::start(&mut sfm, &tracks, choice.pair)?;

    tracing::info!("starting from the pair with score {}:", choice.score);
    for view in [choice.pair.reference, choice.pair.next] {
        tracing::info!(" - {}", sfm.views[&view].image.path);
    }
    tracing::info!(
        "{} landmarks, seen under a median angle of {:.2} degrees",
        sfm.landmarks.len(),
        choice.angle
    );

    for view in posed(&sfm) {
        sfm.views.get_mut(&view).expect("was just listed").resection = Some(0);
    }

    starting.then(&writing);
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
