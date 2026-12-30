//! Matching the descriptors of pairs of images.

use std::collections::{BTreeMap, BTreeSet};

use av_core::IndexT;
use av_features::{DescriberType, Descriptors, Regions};
use av_numeric::random::Mt19937;
use av_system::progress::Progress;
use rayon::prelude::*;

use crate::matches::{IndMatch, PairwiseMatches, deduplicate};
use crate::pairs::Pairs;
use crate::search::cascade::{self, Hashed, Hasher};
use crate::search::exact::Exact;
use crate::search::kdtree::KdForest;
use crate::search::{Element, Neighbours};

av_core::named_enum! {
    /// How nearest descriptors are found.
    Method as "photometric matching method" {
        AnnL2 = "ANN_L2",
        BruteForceL2 = "BRUTE_FORCE_L2",
        CascadeHashingL2 = "CASCADE_HASHING_L2",
        FastCascadeHashingL2 = "FAST_CASCADE_HASHING_L2",
        BruteForceHamming = "BRUTE_FORCE_HAMMING",
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "BRUTE_FORCE_HAMMING compares binary descriptors, and none of the describer types ported has them"
    )]
    Hamming,
    #[error("view {0} has no features loaded")]
    Missing(IndexT),
    #[error("views {0} and {1} have descriptors of different kinds")]
    Mixed(IndexT, IndexT),
}

pub struct Options {
    pub method: Method,
    /// A match is kept if its distance is below this much of the second nearest.
    pub distance_ratio: f32,
    /// Keeps only matches found from both images.
    pub cross_check: bool,
    /// Seeds the k-d trees of each image and the hashing projections.
    pub seed: u32,
}

/// The regions of each view, for one describer type.
pub type ViewRegions = BTreeMap<IndexT, Regions>;

/// Adds the matches of every pair to `out`.
pub fn match_pairs(
    options: &Options,
    kind: DescriberType,
    regions: &ViewRegions,
    pairs: &Pairs,
    out: &mut PairwiseMatches,
    progress: &Progress,
) -> Result<(), Error> {
    if options.method == Method::BruteForceHamming {
        return Err(Error::Hamming);
    }
    let mut floats = None;
    for &(first, second) in pairs {
        for view in [first, second] {
            let view_regions = regions.get(&view).ok_or(Error::Missing(view))?;
            let these = matches!(view_regions.descriptors, Descriptors::Floats(_));
            if *floats.get_or_insert(these) != these {
                return Err(Error::Mixed(first, second));
            }
        }
    }
    match floats {
        None => Ok(()),
        Some(false) => {
            let typed = typed(regions, |d| match d {
                Descriptors::Bytes(v) => Some(v.as_slice()),
                Descriptors::Floats(_) => None,
            });
            match_typed(options, kind, regions, &typed, pairs, out, progress);
            Ok(())
        }
        Some(true) => {
            let typed = typed(regions, |d| match d {
                Descriptors::Floats(v) => Some(v.as_slice()),
                Descriptors::Bytes(_) => None,
            });
            match_typed(options, kind, regions, &typed, pairs, out, progress);
            Ok(())
        }
    }
}

type Typed<'a, T> = BTreeMap<IndexT, &'a [[T; 128]]>;

fn typed<'a, T>(
    regions: &'a ViewRegions,
    values: impl Fn(&'a Descriptors) -> Option<&'a [[T; 128]]>,
) -> Typed<'a, T> {
    regions
        .iter()
        .filter_map(|(&view, r)| Some((view, values(&r.descriptors)?)))
        .collect()
}

/// The queries of `second` that pass the ratio test against `first`, as matches from the
/// database to the query.
fn ratio_test(found: &[Option<Neighbours>], ratio: f32) -> Vec<IndMatch> {
    let squared = ratio * ratio;
    found
        .iter()
        .enumerate()
        .filter_map(|(j, n)| {
            let n = (*n)?;
            (n.best < squared * n.second).then_some(IndMatch {
                i: n.index,
                j: j as u32,
                ratio: n.best / n.second,
            })
        })
        .collect()
}

/// Keeps the matches the search in the other direction also found.
fn cross_check(forward: &mut Vec<IndMatch>, backward: &[IndMatch]) {
    let found: BTreeSet<(u32, u32)> = backward.iter().map(|m| (m.j, m.i)).collect();
    forward.retain(|m| found.contains(&(m.i, m.j)));
}

fn match_typed<T: Element>(
    options: &Options,
    kind: DescriberType,
    regions: &ViewRegions,
    descriptors: &Typed<'_, T>,
    pairs: &Pairs,
    out: &mut PairwiseMatches,
    progress: &Progress,
) {
    let mut groups: BTreeMap<IndexT, Vec<IndexT>> = BTreeMap::new();
    for &(first, second) in pairs {
        groups.entry(first).or_default().push(second);
    }
    // Views without features have no matches.
    groups.retain(|first, _| !descriptors[first].is_empty());
    let left: usize = groups.values().map(Vec::len).sum();
    progress.add((pairs.len() - left) as u64);

    let found: Vec<((IndexT, IndexT), Vec<IndMatch>)> = match options.method {
        Method::FastCascadeHashingL2 => fast_cascade(options, descriptors, &groups, progress),
        Method::CascadeHashingL2 => {
            // One set of projections, so that a pair's matches do not depend on the others.
            let hasher = hasher(options);
            groups
                .par_iter()
                .flat_map_iter(|(first, seconds)| {
                    let database = descriptors[first];
                    let mean = cascade::mean(database);
                    let hashed = hasher.hash(database, &mean);
                    let results: Vec<_> = seconds
                        .par_iter()
                        .map(|second| {
                            let queries = descriptors[second];
                            let hashed_queries = hasher.hash(queries, &mean);
                            let found =
                                cascade::search(database, &hashed, queries, &hashed_queries);
                            let mut matches = ratio_test(&found, options.distance_ratio);
                            if options.cross_check && !queries.is_empty() {
                                let mean = cascade::mean(queries);
                                let back = cascade::search(
                                    queries,
                                    &hasher.hash(queries, &mean),
                                    database,
                                    &hasher.hash(database, &mean),
                                );
                                cross_check(
                                    &mut matches,
                                    &ratio_test(&back, options.distance_ratio),
                                );
                            }
                            progress.add(1);
                            ((*first, *second), matches)
                        })
                        .collect();
                    results
                })
                .collect()
        }
        _ => groups
            .par_iter()
            .flat_map_iter(|(first, seconds)| {
                let database = descriptors[first];
                let index = Index::new(options, *first, database);
                let results: Vec<_> = seconds
                    .par_iter()
                    .map(|second| {
                        let queries = descriptors[second];
                        let mut matches =
                            ratio_test(&index.search(queries), options.distance_ratio);
                        if options.cross_check && !matches.is_empty() {
                            let back = Index::new(options, *second, queries).search(database);
                            cross_check(&mut matches, &ratio_test(&back, options.distance_ratio));
                        }
                        progress.add(1);
                        ((*first, *second), matches)
                    })
                    .collect();
                results
            })
            .collect(),
    };

    for ((first, second), mut matches) in found {
        deduplicate(
            &mut matches,
            &regions[&first].features,
            &regions[&second].features,
            |m| m.ratio.into(),
        );
        if !matches.is_empty() {
            out.entry((first, second))
                .or_default()
                .insert(kind, matches);
        }
    }
}

/// The projections the seed gives.
fn hasher(options: &Options) -> Hasher {
    Hasher::new(&mut Mt19937::new(options.seed))
}

/// One set of projections for all views, so that each is hashed once. The mean is over the
/// views in use, as upstream takes it.
fn fast_cascade<T: Element>(
    options: &Options,
    descriptors: &Typed<'_, T>,
    groups: &BTreeMap<IndexT, Vec<IndexT>>,
    progress: &Progress,
) -> Vec<((IndexT, IndexT), Vec<IndMatch>)> {
    let views: BTreeSet<IndexT> = groups
        .iter()
        .flat_map(|(&first, seconds)| seconds.iter().copied().chain([first]))
        .collect();
    if views.is_empty() {
        return Vec::new();
    }
    let hasher = hasher(options);
    let means: Vec<[f32; 128]> = views
        .iter()
        .map(|view| cascade::mean(descriptors[view]))
        .collect();
    let mean = cascade::mean(&means);
    let hashed: BTreeMap<IndexT, Hashed> = views
        .into_par_iter()
        .map(|view| (view, hasher.hash(descriptors[&view], &mean)))
        .collect();
    let tasks: Vec<(IndexT, IndexT)> = groups
        .iter()
        .flat_map(|(&first, seconds)| seconds.iter().map(move |&second| (first, second)))
        .collect();
    tasks
        .into_par_iter()
        .map(|(first, second)| {
            let found = cascade::search(
                descriptors[&first],
                &hashed[&first],
                descriptors[&second],
                &hashed[&second],
            );
            progress.add(1);
            ((first, second), ratio_test(&found, options.distance_ratio))
        })
        .collect()
}

/// The structure searched for the neighbours of one image's descriptors.
enum Index<'a, T: Element> {
    Exact(Exact<'a, T>),
    Forest(KdForest<'a, T>),
}

impl<'a, T: Element> Index<'a, T> {
    fn new(options: &Options, view: IndexT, database: &'a [[T; 128]]) -> Self {
        if options.method == Method::AnnL2 {
            // Seeded by the view, so that a view's matches do not depend on the other pairs.
            let generator = Mt19937::from_seed_sequence(&[options.seed, view]);
            Self::Forest(KdForest::new(database, generator))
        } else {
            Self::Exact(Exact::new(database))
        }
    }

    fn search(&self, queries: &[[T; 128]]) -> Vec<Option<Neighbours>> {
        match self {
            Self::Exact(index) => index.search(queries),
            Self::Forest(index) => index.search(queries),
        }
    }
}
