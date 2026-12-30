//! `aliceVision_tracksBuilding`: joins the matches of image pairs into tracks.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_core::IndexT;
use av_features::{DescriberType, read_features};
use av_matching::regions::folder_with;
use av_matching::{matches, tracks};
use av_system::progress::Progress;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use rayon::prelude::*;

fn command() -> Command {
    let count = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("integer")
            .value_parser(value_parser!(u32))
            .default_value(default)
    };
    let list = |name: &'static str| {
        Arg::new(name)
            .long(name)
            .num_args(1..)
            .action(ArgAction::Append)
    };

    Command::new("aliceVision_tracksBuilding")
        .about("AliceVision tracksBuilding")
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
                .help("Path of the tracks file."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            list("featuresFolders")
                .short('f')
                .help("Folders with the features."),
        )
        .arg(
            list("matchesFolders")
                .short('m')
                .help("Folders with the matches."),
        )
        .arg(
            Arg::new("describerTypes")
                .long("describerTypes")
                .short('d')
                .default_value("sift")
                .help("Comma separated describer types."),
        )
        .arg(
            count("maxNumberOfMatches", "0")
                .help("Most matches to use of a pair, for each describer type. 0: all."),
        )
        .arg(
            count("minNumberOfMatches", "0")
                .help("Pairs with fewer matches of a describer type are not used. 0: no limit."),
        )
        .arg(count("minInputTrackLength", "2").help("Tracks seen in fewer images are dropped."))
        .arg(
            av_cli::boolean("useOnlyMatchesFromInputFolder", false)
                .help("Ignore the matches folders the SfMData file names."),
        )
        .arg(av_cli::boolean("filterTrackForks", true).help(
            "Drop tracks with two features in one image. Without this, the one with the \
             most matches is kept. Meshroom passes False.",
        ))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(build_tracks(&matches))
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("is present").clone()
}

pub(super) fn paths(matches: &ArgMatches, name: &str) -> Vec<PathBuf> {
    matches
        .get_many::<String>(name)
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect()
}

pub(super) fn describer_types(names: &str) -> anyhow::Result<Vec<DescriberType>> {
    let kinds: BTreeSet<DescriberType> = names
        .split(',')
        .filter(|n| !n.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    ensure!(!kinds.is_empty(), "--describerTypes is empty");
    Ok(kinds.into_iter().collect())
}

/// The positions and scales of every view's features.
pub(super) fn load_features(
    views: &BTreeSet<IndexT>,
    folders: &[PathBuf],
    kinds: &[DescriberType],
    progress: &Progress,
) -> anyhow::Result<tracks::Features> {
    let folders: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
    let wanted: Vec<(IndexT, DescriberType)> = views
        .iter()
        .flat_map(|&view| kinds.iter().map(move |&kind| (view, kind)))
        .collect();
    progress.start().set_total(wanted.len() as u64);
    wanted
        .into_par_iter()
        .map(|(view, kind)| {
            let file = folder_with(&folders, view, kind, &["feat"])
                .with_context(|| format!("no {kind} features for view {view}"))?
                .join(format!("{view}.{kind}.feat"));
            let features = read_features(&file)
                .with_context(|| format!("cannot read '{}'", file.display()))?;
            progress.add(1);
            Ok(((view, kind), features))
        })
        .collect()
}

fn build_tracks(arguments: &ArgMatches) -> anyhow::Result<()> {
    let output: String = get(arguments, "output");
    let kinds = describer_types(&get::<String>(arguments, "describerTypes"))?;
    let fewest = get::<u32>(arguments, "minNumberOfMatches") as usize;
    let most = get::<u32>(arguments, "maxNumberOfMatches") as usize;
    ensure!(
        most == 0 || fewest <= most,
        "--minNumberOfMatches is larger than --maxNumberOfMatches"
    );

    let [reading, loading, building, writing] = av_cli::progress().steps([
        ("Read the features", 4.0),
        ("Read the matches", 1.0),
        ("Build the tracks", 2.0),
        ("Write the tracks", 3.0),
    ]);
    reading.start();
    let input: String = get(arguments, "input");
    let sfm = av_sfmdata::load(Path::new(&input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    let views: BTreeSet<IndexT> = sfm.views.keys().copied().collect();
    ensure!(!views.is_empty(), "the scene has no views");

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let mut folders = sfm.features_folders.clone();
    folders.extend(paths(arguments, "featuresFolders"));
    let features = load_features(&views, &folders, &kinds, &reading)?;
    reading.then(&loading);

    let mut folders = if get::<bool>(arguments, "useOnlyMatchesFromInputFolder") {
        Vec::new()
    } else {
        sfm.matches_folders.clone()
    };
    folders.extend(paths(arguments, "matchesFolders"));
    let folders: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
    let mut pairwise = matches::load(&folders)?;
    matches::select(&mut pairwise, &views, &kinds, fewest, most);
    tracing::info!(
        "{} image pairs with {} matches",
        pairwise.len(),
        pairwise.values().map(matches::count).sum::<usize>()
    );

    loading.then(&building);
    let found = tracks::build(
        &pairwise,
        get(arguments, "filterTrackForks"),
        get::<u32>(arguments, "minInputTrackLength") as usize,
    );
    drop(pairwise);
    building.then(&writing);
    tracks::save(&found.tracks, &features, Path::new(&output))
        .with_context(|| format!("cannot write the tracks file '{output}'"))?;

    tracing::info!(
        "{} tracks, {} filtered out",
        found.tracks.len(),
        found.dropped
    );
    let mut lengths = [0usize; 26];
    for track in &found.tracks {
        lengths[track.features.len().min(25)] += 1;
    }
    for (length, count) in lengths.iter().enumerate().filter(|&(_, &n)| n > 0) {
        tracing::info!("  seen in {length} images: {count}");
    }
    Ok(())
}
