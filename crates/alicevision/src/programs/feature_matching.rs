//! `aliceVision_featureMatching`: matches the features of pairs of images.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;

use anyhow::{Context, ensure};
use av_core::IndexT;
use av_features::{DescriberType, Regions};
use av_matching::geometry::{self, Estimator, FilterKind};
use av_matching::image_matching::exhaustive;
use av_matching::matches::{self, PairwiseMatches};
use av_matching::pairs::{self, Pairs};
use av_matching::photometric::{self, Method};
use av_matching::regions::AllRegions;
use av_matching::{filtering, known_poses};
use av_robust::random::Mt19937;
use av_sfmdata::SfmData;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use rayon::prelude::*;

fn command() -> Command {
    let text = |name: &'static str, default: &'static str| {
        Arg::new(name).long(name).default_value(default)
    };
    let number = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("number")
            .value_parser(value_parser!(f64))
            .default_value(default)
    };
    let integer = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("integer")
            .value_parser(value_parser!(i64))
            .default_value(default)
    };
    let list = |name: &'static str| {
        Arg::new(name)
            .long(name)
            .num_args(1..)
            .action(ArgAction::Append)
    };

    Command::new("aliceVision_featureMatching")
        .about("AliceVision featureMatching")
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
                .help("Folder to write the matches to. It must exist."),
        )
        .arg(
            list("featuresFolders")
                .short('f')
                .required(true)
                .help("Folders with the features."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            text("geometricFilterType", "fundamental_matrix")
                .short('g')
                .value_parser(FilterKind::from_str)
                .help(
                    "no_filtering, fundamental_matrix, fundamental_with_distortion, \
                     essential_matrix, homography_matrix or homography_growing.",
                ),
        )
        .arg(
            text("describerTypes", "sift")
                .short('d')
                .help("Comma separated describer types."),
        )
        .arg(
            list("imagePairsList")
                .short('l')
                .help("Lists of the pairs to match. Every pair if none is given."),
        )
        .arg(
            text("photometricMatchingMethod", "ANN_L2")
                .short('p')
                .value_parser(Method::from_str)
                .help(
                    "ANN_L2 (k-d trees), BRUTE_FORCE_L2 (exact), CASCADE_HASHING_L2 or \
                     FAST_CASCADE_HASHING_L2.",
                ),
        )
        .arg(
            text("geometricEstimator", "acransac")
                .value_parser(Estimator::from_str)
                .help("acransac, or loransac for the fundamental matrix."),
        )
        .arg(number("geometricError", "0").help(
            "Largest error of an inlier, in pixels. 0: chosen by acransac, or 20 for loransac.",
        ))
        .arg(
            av_cli::boolean("matchFromKnownCameraPoses", false)
                .help("Match along epipolar lines where both cameras and poses are known."),
        )
        .arg(
            number("knownPosesGeometricErrorMax", "4")
                .help("With known poses, the largest distance to the epipolar line, in pixels."),
        )
        .arg(
            av_cli::boolean("savePutativeMatches", false)
                .help("Also write the matches from before the geometric filtering."),
        )
        .arg(
            av_cli::boolean("guidedMatching", false)
                .help("Match again using the relation found between the images."),
        )
        .arg(
            av_cli::boolean("crossMatching", false)
                .help("Keep only matches found from both images."),
        )
        .arg(
            av_cli::boolean("matchFilePerImage", false)
                .help("Write one file for each first image of the pairs."),
        )
        .arg(
            number("distanceRatio", "0.8")
                .help("How much closer than the second nearest a match must be."),
        )
        .arg(integer("maxIteration", "50000").help("Most iterations of the robust estimation."))
        .arg(
            av_cli::boolean("useGridSort", true)
                .help("Order matches so that they spread over the images."),
        )
        .arg(
            number("minRequired2DMotion", "-1").help(
                "Drop matches whose points are closer than this (times 2^scale). -1: keep all.",
            ),
        )
        .arg(
            av_cli::boolean("exportDebugFiles", false)
                .help("Write a picture of which images matched."),
        )
        .arg(integer("maxMatches", "0").help("Most matches to keep for a pair. 0: all."))
        .arg(integer("rangeIteration", "0").help("Which part of the pairs to match."))
        .arg(integer("rangeBlocksCount", "1").help("Into how many parts the pairs are split."))
        .arg(integer("randomSeed", "5489").help("Seed of the random numbers. -1: a random one."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match match_features(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("has a default").clone()
}

fn paths(matches: &ArgMatches, name: &str) -> Vec<PathBuf> {
    matches
        .get_many::<String>(name)
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// The pairs of the range this process is to match, as upstream splits them.
fn range(pairs: &Pairs, iteration: i64, blocks: i64) -> Pairs {
    let iteration = iteration.max(0) as usize;
    let blocks = blocks.max(1) as usize;
    let count = pairs.len();
    let (start, length) = if count <= blocks {
        (iteration, 1)
    } else {
        let (size, rest) = (count / blocks, count % blocks);
        (
            iteration.saturating_mul(size) + iteration.min(rest),
            size + usize::from(iteration < rest),
        )
    };
    pairs.iter().skip(start).take(length).copied().collect()
}

fn describer_types(names: &str) -> anyhow::Result<Vec<DescriberType>> {
    use DescriberType::{DspSift, Sift, SiftFloat, SiftUpright};
    let mut kinds = Vec::new();
    for name in names.split(',').filter(|n| !n.is_empty()) {
        let kind: DescriberType = name.parse()?;
        ensure!(
            matches!(kind, Sift | SiftFloat | SiftUpright | DspSift),
            "the describer type '{kind}' is not ported yet"
        );
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    ensure!(!kinds.is_empty(), "--describerTypes is empty");
    Ok(kinds)
}

/// Loads the features of the views in `pairs`. Where several folders hold a view's files,
/// the last one counts.
fn load_regions(
    sfm: &SfmData,
    folders: &[PathBuf],
    kinds: &[DescriberType],
    pairs: &Pairs,
) -> anyhow::Result<AllRegions> {
    let views: BTreeSet<IndexT> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
    for view in &views {
        ensure!(
            sfm.views.contains_key(view),
            "view {view} is not in the scene"
        );
    }
    let folders: Vec<&Path> = sfm
        .features_folders
        .iter()
        .chain(folders)
        .map(PathBuf::as_path)
        .collect();
    let mut all = AllRegions::new();
    for &kind in kinds {
        let loaded: BTreeMap<IndexT, Regions> = views
            .par_iter()
            .map(|&view| {
                let files = folders
                    .iter()
                    .rev()
                    .map(|folder| {
                        let file = |extension| folder.join(format!("{view}.{kind}.{extension}"));
                        (file("feat"), file("desc"))
                    })
                    .find(|(feat, desc)| feat.is_file() && desc.is_file())
                    .with_context(|| format!("no {kind} features for view {view}"))?;
                let floats = kind == DescriberType::SiftFloat;
                let regions = Regions::load(&files.0, &files.1, floats)
                    .with_context(|| format!("cannot read '{}'", files.0.display()))?;
                Ok((view, regions))
            })
            .collect::<anyhow::Result<_>>()?;
        all.insert(kind, loaded);
    }
    Ok(all)
}

fn total(matches: &PairwiseMatches) -> usize {
    matches.values().map(matches::count).sum()
}

fn report(matches: &PairwiseMatches, what: &str) {
    tracing::info!(
        "{} image pairs with {} {what} matches",
        matches.len(),
        total(matches)
    );
    for (pair, per_desc) in matches {
        tracing::debug!(
            "image pair ({}, {}): {} {what} matches",
            pair.0,
            pair.1,
            matches::count(per_desc)
        );
    }
}

/// The matrix of which images matched, one blue square for each pair.
fn adjacency_svg(sfm: &SfmData, matches: &PairwiseMatches) -> String {
    const CELL: usize = 5;
    let views: Vec<IndexT> = sfm.views.keys().copied().collect();
    let n = views.len();
    let size = (n + 3) * CELL;
    let mut svg = format!(
        "<?xml version=\"1.0\" standalone=\"yes\"?>\n<svg xmlns='http://www.w3.org/2000/svg' \
         width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {size} {size}\" version=\"1.1\">\n"
    );
    // By position in the scene: upstream looks up positions as view ids, and finds nothing.
    let position: BTreeMap<IndexT, usize> = views.iter().copied().zip(0..).collect();
    for (&(a, b), per_desc) in matches {
        if let (Some(&row), Some(&column)) = (position.get(&a), position.get(&b))
            && !per_desc.is_empty()
        {
            let _ = writeln!(
                svg,
                "<rect x=\"{}\" y=\"{}\" width=\"2.5\" height=\"2.5\" fill=\"blue\">\
                 <title>({column},{row} {})</title></rect>",
                column * CELL,
                row * CELL,
                matches::count(per_desc)
            );
        }
    }
    let (end, last, far) = (
        (n + 1) * CELL,
        n.saturating_sub(1) * CELL,
        n.saturating_sub(2) * CELL,
    );
    let _ = write!(
        svg,
        "<text x=\"{end}\" y=\"5\" font-size=\"5\" fill=\"black\">0</text>\n\
         <text x=\"{end}\" y=\"{last}\" font-size=\"5\" fill=\"black\">{n}</text>\n\
         <line x1=\"{end}\" y1=\"10\" x2=\"{end}\" y2=\"{far}\" stroke=\"black\"/>\n\
         <text x=\"5\" y=\"{end}\" font-size=\"5\" fill=\"black\">0</text>\n\
         <text x=\"{last}\" y=\"{end}\" font-size=\"5\" fill=\"black\">{n}</text>\n\
         <line x1=\"10\" y1=\"{end}\" x2=\"{far}\" y2=\"{end}\" stroke=\"black\"/>\n</svg>\n"
    );
    svg
}

fn match_features(arguments: &ArgMatches) -> anyhow::Result<()> {
    let output: String = get(arguments, "output");
    let output = Path::new(&output);
    let filter: FilterKind = get(arguments, "geometricFilterType");
    let method: Method = get(arguments, "photometricMatchingMethod");
    let estimator: Estimator = get(arguments, "geometricEstimator");
    let max_error = match get::<f64>(arguments, "geometricError") {
        0.0 if estimator == Estimator::AcRansac => f64::INFINITY,
        0.0 => 20.0,
        error => error,
    };
    let seed = u32::try_from(get::<i64>(arguments, "randomSeed"))
        .unwrap_or_else(|_| RandomState::new().hash_one(0u8) as u32);
    ensure!(
        output.is_dir(),
        "the output folder '{}' does not exist",
        output.display()
    );
    let kinds = describer_types(&get::<String>(arguments, "describerTypes"))?;
    let range_blocks: i64 = get(arguments, "rangeBlocksCount");
    let range_iteration: i64 = get(arguments, "rangeIteration");

    let input: String = get(arguments, "input");
    let sfm = av_sfmdata::load(Path::new(&input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;

    let mut all_pairs = Pairs::new();
    let lists = paths(arguments, "imagePairsList");
    if lists.is_empty() {
        exhaustive(&sfm, &mut all_pairs);
    } else {
        for list in &lists {
            pairs::read(list, &mut all_pairs)
                .with_context(|| format!("cannot read the pair list '{}'", list.display()))?;
        }
    }
    // With the pairs split among processes, some may have nothing to do.
    let nothing = |what: &str| {
        if range_blocks > 1 {
            tracing::info!("{what}");
            Ok(())
        } else {
            Err(anyhow::anyhow!("{what}"))
        }
    };
    if all_pairs.is_empty() {
        return nothing("no image pair to match");
    }
    let chunk = range(&all_pairs, range_iteration, range_blocks);
    if chunk.is_empty() {
        tracing::info!("nothing to compute in this part");
        return Ok(());
    }

    let threads = av_cli::threads(arguments, 0);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()
        .context("cannot start the threads")?;

    tracing::info!(
        "matching {} of {} image pairs",
        chunk.len(),
        all_pairs.len()
    );
    let regions = load_regions(&sfm, &paths(arguments, "featuresFolders"), &kinds, &chunk)?;

    let start = std::time::Instant::now();
    let (posed, unposed): (Pairs, Pairs) = if get::<bool>(arguments, "matchFromKnownCameraPoses") {
        chunk
            .iter()
            .partition(|&&(a, b)| known_poses::is_posed(&sfm, a) && known_poses::is_posed(&sfm, b))
    } else {
        (Pairs::new(), chunk)
    };
    let mut putative = PairwiseMatches::new();
    if !posed.is_empty() {
        tracing::info!("matching {} image pairs from known poses", posed.len());
        let error = get::<f64>(arguments, "knownPosesGeometricErrorMax");
        putative = known_poses::match_pairs(&sfm, &posed, &regions, error)?;
    }
    if !unposed.is_empty() {
        let options = photometric::Options {
            method,
            distance_ratio: get::<f64>(arguments, "distanceRatio") as f32,
            cross_check: get(arguments, "crossMatching"),
            seed,
        };
        for &kind in &kinds {
            tracing::info!("matching {kind} descriptors with {method}");
            photometric::match_pairs(&options, kind, &regions[&kind], &unposed, &mut putative)?;
        }
    }
    let min_motion: f64 = get(arguments, "minRequired2DMotion");
    if min_motion >= 0.0 {
        filtering::drop_still_matches(&mut putative, &regions, min_motion);
    }
    if putative.is_empty() {
        return nothing("no putative matches");
    }
    report(&putative, "putative");

    let per_view: bool = get(arguments, "matchFilePerImage");
    let prefix = format!("{range_iteration}.");
    let save = |matches: &PairwiseMatches, folder: &Path| {
        matches::save(matches, folder, per_view, &prefix)
            .with_context(|| format!("cannot write matches into '{}'", folder.display()))
    };
    if get(arguments, "savePutativeMatches") {
        let folder = output.join("putativeMatches");
        fs::create_dir_all(&folder)
            .with_context(|| format!("cannot create '{}'", folder.display()))?;
        save(&putative, &folder)?;
    }
    tracing::info!(
        "descriptors matched in {:.1} s",
        start.elapsed().as_secs_f64()
    );

    let start = std::time::Instant::now();
    tracing::info!("filtering with {filter}");
    let options = geometry::Options {
        kind: filter,
        estimator,
        max_error,
        iterations: usize::try_from(get::<i64>(arguments, "maxIteration")).unwrap_or(0),
        guided: get(arguments, "guidedMatching"),
    };
    // As upstream draws it, when matching draws no numbers before.
    let base_seed = Mt19937::new(seed).next_u32();
    let mut found = geometry::filter(&options, &sfm, &regions, &putative, base_seed)?;
    report(&found, "geometric");

    let sizes: BTreeMap<IndexT, (u64, u64)> = sfm
        .views
        .iter()
        .map(|(&id, view)| (id, (view.image.width, view.image.height)))
        .collect();
    let most = usize::try_from(get::<i64>(arguments, "maxMatches")).unwrap_or(0);
    filtering::order(
        &mut found,
        &regions,
        &sizes,
        get(arguments, "useGridSort"),
        most,
    );
    save(&found, output)?;
    tracing::info!(
        "geometry filtered in {:.1} s",
        start.elapsed().as_secs_f64()
    );

    if get(arguments, "exportDebugFiles") && !found.is_empty() {
        let path = output.join("GeometricAdjacencyMatrix.svg");
        fs::write(&path, adjacency_svg(&sfm, &found))
            .with_context(|| format!("cannot write '{}'", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_cover_every_pair_once() {
        let pairs: Pairs = (0..23).map(|i| (i, i + 1)).collect();
        for blocks in [1, 4, 5, 23, 40] {
            let parts: Vec<Pairs> = (0..blocks).map(|i| range(&pairs, i, blocks)).collect();
            assert_eq!(parts.iter().map(Pairs::len).sum::<usize>(), 23, "{blocks}");
            let all: Pairs = parts.into_iter().flatten().collect();
            assert_eq!(all, pairs);
        }
        // The first parts take the remainder.
        assert_eq!(range(&pairs, 0, 5).len(), 5);
        assert_eq!(range(&pairs, 4, 5).len(), 4);
    }

    #[test]
    fn options_parse_as_upstream_takes_them() {
        let line = "-i a.sfm -o out -f a b -p FAST_CASCADE_HASHING_L2 -g essential_matrix \
                    --guidedMatching True --geometricError 0.0 -l x y --rangeIteration 0";
        let matches = command()
            .try_get_matches_from(std::iter::once("x").chain(line.split_ascii_whitespace()))
            .unwrap();
        assert_eq!(paths(&matches, "featuresFolders").len(), 2);
        assert_eq!(paths(&matches, "imagePairsList").len(), 2);
    }
}
