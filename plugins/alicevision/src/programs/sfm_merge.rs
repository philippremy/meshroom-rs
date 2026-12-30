//! `aliceVision_sfmMerge`: joins reconstructions into one.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_matching::matches;
use av_numeric::random::Mt19937;
use av_sfm::merge;
use av_sfmdata::{Parts, SfmData};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};

use super::seed;
use super::tracks_building::{describer_types, paths};

const COPY: &str = "simple_copy";
const LANDMARKS: &str = "from_landmarks";

fn method(name: &str) -> Result<String, String> {
    let name = name.to_ascii_lowercase();
    if [COPY, LANDMARKS].contains(&name.as_str()) {
        Ok(name)
    } else {
        Err(format!("expected {COPY} or {LANDMARKS}"))
    }
}

fn command() -> Command {
    let list = |name: &'static str| {
        Arg::new(name)
            .long(name)
            .num_args(1..)
            .action(ArgAction::Append)
    };
    Command::new("aliceVision_sfmMerge")
        .about("AliceVision sfmMerge")
        .next_help_heading("Required parameters")
        .arg(list("inputs").short('i').help("SfMData files to merge."))
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("SfMData file to write."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("method")
                .long("method")
                .value_parser(method)
                .default_value(COPY)
                .help(format!(
                    "{COPY}: the scenes are in the same coordinate system already. {LANDMARKS}: \
                     each is moved to the next by the matches between their images."
                )),
        )
        .arg(
            list("matchesFolders")
                .short('m')
                .help(format!("For {LANDMARKS}: folders with the matches.")),
        )
        .arg(
            Arg::new("describerTypes")
                .long("describerTypes")
                .short('d')
                .default_value("sift")
                .help("Comma separated describer types of the matches."),
        )
        .arg(av_cli::boolean("ignoreDuplicates", false).help(format!(
            "For {COPY}: of views, poses, image groups and intrinsics that several scenes have, \
             keep the first instead of failing."
        )))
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
    av_cli::finish(merge_scenes(&matches))
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("is present").clone()
}

fn load(path: &Path) -> anyhow::Result<SfmData> {
    let sfm = av_sfmdata::load(path)
        .with_context(|| format!("cannot read the SfMData file '{}'", path.display()))?;
    tracing::info!(
        "'{}' has {} views, {} poses and {} landmarks",
        path.display(),
        sfm.views.len(),
        sfm.poses.len(),
        sfm.landmarks.len()
    );
    Ok(sfm)
}

fn merge_scenes(arguments: &ArgMatches) -> anyhow::Result<()> {
    let inputs = paths(arguments, "inputs");
    let (first, others) = inputs
        .split_first()
        .context("at least one SfMData file is needed")?;
    let by_landmarks = get::<String>(arguments, "method") == LANDMARKS;
    let matching = if by_landmarks { 1.0 } else { 0.0 };
    let [reading, merging, writing] = av_cli::progress().steps([
        ("Read the matches", matching),
        ("Merge the scenes", 3.0),
        ("Write the scene", 1.0),
    ]);
    reading.start();
    let mut pairwise = matches::PairwiseMatches::new();
    if by_landmarks && !others.is_empty() {
        let folders = paths(arguments, "matchesFolders");
        ensure!(!folders.is_empty(), "{LANDMARKS} needs --matchesFolders");
        let folders: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
        let kinds = describer_types(&get::<String>(arguments, "describerTypes"))?;
        pairwise = matches::load(&folders)?;
        for found in pairwise.values_mut() {
            found.retain(|kind, _| kinds.contains(kind));
        }
    }

    let mut generator = Mt19937::new(seed(arguments));
    reading.then(&merging);
    merging.set_total(inputs.len() as u64);
    let mut sfm = load(first)?;
    merging.add(1);
    for path in others {
        let other = load(path)?;
        if by_landmarks {
            merge::by_landmarks(&mut sfm, other, &pairwise, &mut generator)
                .map(|moved| tracing::info!("the scenes differ by a scale of {}", moved.scale))
        } else {
            merge::copy(&mut sfm, other, get(arguments, "ignoreDuplicates"))
        }
        .with_context(|| format!("cannot merge '{}'", path.display()))?;
        merging.add(1);
    }
    tracing::info!(
        "{} views, {} poses and {} landmarks after merging",
        sfm.views.len(),
        sfm.poses.len(),
        sfm.landmarks.len()
    );
    merging.then(&writing);
    let output: String = get(arguments, "output");
    av_sfmdata::save(&sfm, Path::new(&output), Parts::ALL)
        .with_context(|| format!("cannot write '{output}'"))
}
