//! Filters the matches of a file, so that the geometric filtering can be compared with
//! upstream's on the same input (see `baseline/compare_matching.py`).
//!
//! `filter_matches <scene> <features folder> <matches.txt> <filter> <output folder>`

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};

use av_core::IndexT;
use av_features::{DescriberType, Regions};
use av_matching::geometry::{self, Estimator, FilterKind, Options};
use av_matching::matches::{self, IndMatch, MatchesPerDesc, PairwiseMatches};
use av_matching::regions::AllRegions;
use av_numeric::random::Mt19937;

fn read(path: &Path) -> Result<PairwiseMatches, Box<dyn Error>> {
    let text = std::fs::read_to_string(path)?;
    let mut words = text.split_ascii_whitespace();
    let mut matches = PairwiseMatches::new();
    while let Some(first) = words.next() {
        let second = words.next().ok_or("truncated")?.parse()?;
        let kinds: usize = words.next().ok_or("truncated")?.parse()?;
        let mut per_desc = MatchesPerDesc::new();
        for _ in 0..kinds {
            let kind: DescriberType = words.next().ok_or("truncated")?.parse()?;
            let count: usize = words.next().ok_or("truncated")?.parse()?;
            let mut list = Vec::with_capacity(count);
            for _ in 0..count {
                let i = words.next().ok_or("truncated")?.parse()?;
                let j = words.next().ok_or("truncated")?.parse()?;
                list.push(IndMatch { i, j, ratio: 0.0 });
            }
            per_desc.insert(kind, list);
        }
        matches.insert((first.parse()?, second), per_desc);
    }
    Ok(matches)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [scene, features, input, filter, output] = args.as_slice() else {
        return Err(
            "expected a scene, a features folder, a matches file, a filter, a folder".into(),
        );
    };
    let sfm = av_sfmdata::load(Path::new(scene))?;
    let putative = read(Path::new(input))?;
    let mut regions = AllRegions::new();
    for (&(a, b), per_desc) in &putative {
        for &kind in per_desc.keys() {
            let views: &mut BTreeMap<IndexT, Regions> = regions.entry(kind).or_default();
            for view in [a, b] {
                if let std::collections::btree_map::Entry::Vacant(entry) = views.entry(view) {
                    let file = |extension: &str| {
                        PathBuf::from(features).join(format!("{view}.{kind}.{extension}"))
                    };
                    let floats = kind == DescriberType::SiftFloat;
                    entry.insert(Regions::load(&file("feat"), &file("desc"), floats)?);
                }
            }
        }
    }
    let kind: FilterKind = filter.parse()?;
    let options = Options {
        kind,
        estimator: Estimator::AcRansac,
        max_error: f64::INFINITY,
        iterations: 50000,
        guided: std::env::var_os("GUIDED").is_some(),
    };
    let base_seed = Mt19937::new(Mt19937::DEFAULT_SEED).next_u32();
    let found = geometry::filter(
        &options,
        &sfm,
        &regions,
        &putative,
        base_seed,
        &av_system::progress::Progress::new(""),
    )?;
    matches::save(&found, Path::new(output), false, "0.")?;
    Ok(())
}
