//! Tracks: the features of different views that matches join into one point.
//!
//! Later programs refer to tracks by number, so the numbering is upstream's, which comes
//! from the order of LEMON's union-find; [`Sets`] reproduces it. Which feature a track keeps
//! where it has two of one view is not: upstream takes the one that order leaves last.

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use av_core::IndexT;
use av_features::{DescriberType, PointFeature};
use serde::Deserialize;

use crate::matches::PairwiseMatches;

/// The features of each view, for each describer type.
pub type Features = BTreeMap<(IndexT, DescriberType), Vec<PointFeature>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub describer: DescriberType,
    /// The view and feature of each observation, ordered by view.
    pub features: Vec<(IndexT, u32)>,
}

/// The tracks, numbered by their position.
#[derive(Debug, Default)]
pub struct Tracks {
    pub tracks: Vec<Track>,
    /// How many were left out as too short, or for having two features of one view.
    pub dropped: usize,
}

/// A feature of a view. The order of these is the order of upstream's graph nodes.
type Node = (IndexT, DescriberType, u32);

/// Joins the matched features. `remove_forks` drops a track with two features of one view;
/// without it, the one with the most matches is kept, of equals the one numbered first.
/// Tracks seen by fewer than `min_length` views are dropped.
pub fn build(matches: &PairwiseMatches, remove_forks: bool, min_length: usize) -> Tracks {
    let mut nodes: Vec<Node> = Vec::new();
    for (&(first, second), per_desc) in matches {
        for (&kind, list) in per_desc {
            nodes.extend(
                list.iter()
                    .flat_map(|m| [(first, kind, m.i), (second, kind, m.j)]),
            );
        }
    }
    nodes.sort_unstable();
    nodes.dedup();
    nodes.shrink_to_fit();

    let mut sets = Sets::new(nodes.len());
    let node = |wanted: Node| {
        nodes
            .binary_search(&wanted)
            .expect("every matched feature has a node")
    };
    // How many matches each feature has.
    let mut matched = vec![0_u32; nodes.len()];
    for (&(first, second), per_desc) in matches {
        for (&kind, list) in per_desc {
            for m in list {
                let (a, b) = (node((first, kind, m.i)), node((second, kind, m.j)));
                matched[a] += 1;
                matched[b] += 1;
                sets.join(a, b);
            }
        }
    }

    let mut result = Tracks::default();
    let mut members = Vec::new();
    for root in 0..nodes.len() {
        if !sets.is_root(root) {
            continue;
        }
        members.clear();
        members.extend(
            sets.members(root)
                .map(|k| (nodes[k].0, Reverse(matched[k]), nodes[k].2)),
        );
        let count = members.len();
        // By view; of several features of a view, the one to keep comes first.
        members.sort_unstable();
        members.dedup_by_key(|&mut (view, ..)| view);
        if (remove_forks && members.len() != count) || members.len() < min_length {
            result.dropped += 1;
        } else {
            result.tracks.push(Track {
                describer: nodes[root].1,
                features: members
                    .iter()
                    .map(|&(view, _, feature)| (view, feature))
                    .collect(),
            });
        }
    }
    result
}

/// Disjoint sets that list their members, and pick their representative, as LEMON's
/// `UnionFindEnum` does.
struct Sets {
    parent: Vec<usize>,
    size: Vec<usize>,
    /// The member after each, and the last member of each root's set.
    next: Vec<Option<usize>>,
    tail: Vec<usize>,
}

impl Sets {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
            size: vec![1; n],
            next: vec![None; n],
            tail: (0..n).collect(),
        }
    }

    fn is_root(&self, k: usize) -> bool {
        self.parent[k] == k
    }

    fn root(&mut self, mut k: usize) -> usize {
        while self.parent[k] != k {
            self.parent[k] = self.parent[self.parent[k]];
            k = self.parent[k];
        }
        k
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a == b {
            return;
        }
        // The larger set's root stays; of equal ones, that of the second.
        let (kept, absorbed) = if self.size[a] > self.size[b] {
            (a, b)
        } else {
            (b, a)
        };
        self.parent[absorbed] = kept;
        self.size[kept] += self.size[absorbed];
        self.next[self.tail[kept]] = Some(absorbed);
        self.tail[kept] = self.tail[absorbed];
    }

    fn members(&self, root: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(Some(root), |&k| self.next[k])
    }
}

/// Writes the tracks as upstream's JSON, a list of `[number, track]`, with the position and
/// scale of each feature.
pub fn save(tracks: &[Track], features: &Features, path: &Path) -> io::Result<()> {
    crate::file::replace(path, |out| write_to(out, tracks, features))
}

fn write_to(out: &mut impl Write, tracks: &[Track], features: &Features) -> io::Result<()> {
    out.write_all(b"[")?;
    for (number, track) in tracks.iter().enumerate() {
        if number > 0 {
            out.write_all(b",")?;
        }
        write!(
            out,
            "[{number},{{\"descType\":\"{}\",\"featPerView\":[",
            track.describer
        )?;
        for (k, &(view, index)) in track.features.iter().enumerate() {
            let feature = features
                .get(&(view, track.describer))
                .and_then(|list| list.get(index as usize))
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "the matches name {} feature {index} of view {view}, \
                             which the features do not have",
                            track.describer
                        ),
                    )
                })?;
            if k > 0 {
                out.write_all(b",")?;
            }
            write!(out, "[{view},{{\"featureId\":{index},\"coords\":[")?;
            number_to(out, feature.x)?;
            out.write_all(b",")?;
            number_to(out, feature.y)?;
            out.write_all(b"],\"scale\":")?;
            number_to(out, feature.scale)?;
            // The depth is not known.
            out.write_all(b",\"depth\":-1.0}]")?;
        }
        out.write_all(b"]}]")?;
    }
    out.write_all(b"]")
}

/// Writes tracks that were read, with whatever was changed in them, in the same format as
/// [`save`].
pub fn save_stored(tracks: &StoredTracks, path: &Path) -> io::Result<()> {
    crate::file::replace(path, |out| {
        out.write_all(b"[")?;
        for (k, (number, track)) in tracks.iter().enumerate() {
            if k > 0 {
                out.write_all(b",")?;
            }
            write!(
                out,
                "[{number},{{\"descType\":\"{}\",\"featPerView\":[",
                track.describer
            )?;
            for (k, (view, o)) in track.observations.iter().enumerate() {
                if k > 0 {
                    out.write_all(b",")?;
                }
                write!(out, "[{view},{{\"featureId\":{},\"coords\":[", o.feature)?;
                serde_json::to_writer(&mut *out, &o.coords[0])?;
                out.write_all(b",")?;
                serde_json::to_writer(&mut *out, &o.coords[1])?;
                out.write_all(b"],\"scale\":")?;
                serde_json::to_writer(&mut *out, &o.scale)?;
                out.write_all(b",\"depth\":")?;
                serde_json::to_writer(&mut *out, &o.depth)?;
                out.write_all(b"}]")?;
            }
            out.write_all(b"]}]")?;
        }
        out.write_all(b"]")
    })
}

/// Writes the `double` that holds `value`.
fn number_to(out: &mut impl Write, value: f32) -> io::Result<()> {
    serde_json::to_writer(out, &f64::from(value)).map_err(io::Error::from)
}

/// One view's sighting of a track, as a tracks file holds it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Observation {
    #[serde(rename = "featureId")]
    pub feature: u32,
    /// In pixels.
    pub coords: [f64; 2],
    #[serde(default = "unit_scale")]
    pub scale: f64,
    /// Negative where not known.
    #[serde(default = "no_depth")]
    pub depth: f64,
}

fn unit_scale() -> f64 {
    1.0
}

fn no_depth() -> f64 {
    -1.0
}

/// A track of a tracks file.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredTrack {
    pub describer: DescriberType,
    /// By view.
    pub observations: Vec<(IndexT, Observation)>,
}

impl StoredTrack {
    pub fn observation(&self, view: IndexT) -> Option<&Observation> {
        let at = self.observations.binary_search_by_key(&view, |o| o.0);
        at.ok().map(|at| &self.observations[at].1)
    }
}

/// The tracks of a tracks file, by number.
pub type StoredTracks = BTreeMap<usize, StoredTrack>;

#[derive(Deserialize)]
struct FileTrack {
    #[serde(rename = "descType")]
    describer: String,
    #[serde(rename = "featPerView")]
    observations: Vec<(IndexT, Observation)>,
}

/// Reads a tracks file.
pub fn load(path: &Path) -> io::Result<StoredTracks> {
    parse(&fs::read(path)?)
}

fn parse(data: &[u8]) -> io::Result<StoredTracks> {
    let invalid = |what: String| io::Error::new(io::ErrorKind::InvalidData, what);
    let listed: Vec<(usize, FileTrack)> = serde_json::from_slice(data)?;
    listed
        .into_iter()
        .map(|(number, track)| {
            let describer = track
                .describer
                .parse()
                .map_err(|e| invalid(format!("track {number}: {e}")))?;
            let mut observations = track.observations;
            // As upstream's map holds them: by view, the first of two for one view.
            observations.sort_by_key(|o| o.0);
            observations.dedup_by_key(|o| o.0);
            Ok((
                number,
                StoredTrack {
                    describer,
                    observations,
                },
            ))
        })
        .collect()
}

/// Joins the tracks of several files: those that share a feature become one.
#[derive(Default)]
pub struct Merger {
    tracks: Vec<StoredTrack>,
    /// The track that has a feature.
    owners: HashMap<(DescriberType, IndexT, u32), usize>,
}

impl Merger {
    pub fn add(&mut self, tracks: StoredTracks) {
        for track in tracks.into_values() {
            let key = |view: IndexT, o: &Observation| (track.describer, view, o.feature);
            // How many features the track shares with each that is there already.
            let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
            for (view, o) in &track.observations {
                if let Some(&owner) = self.owners.get(&key(*view, o)) {
                    *shared.entry(owner).or_default() += 1;
                }
            }
            // It joins the longest, where a feature shared counts as much as one of its own; of
            // equal ones, the first.
            let score =
                |&(owner, shared): &(usize, usize)| self.tracks[owner].observations.len() + shared;
            let target = shared.into_iter().rev().max_by_key(score);
            let target = target.map_or(self.tracks.len(), |(owner, _)| owner);
            if target == self.tracks.len() {
                self.tracks.push(StoredTrack {
                    describer: track.describer,
                    observations: Vec::new(),
                });
            }
            let into = &mut self.tracks[target].observations;
            for (view, o) in track.observations {
                let Entry::Vacant(owner) = self.owners.entry((track.describer, view, o.feature))
                else {
                    continue;
                };
                owner.insert(target);
                // Of two features in one view, the last is kept.
                match into.binary_search_by_key(&view, |o| o.0) {
                    Ok(at) => into[at].1 = o,
                    Err(at) => into.insert(at, (view, o)),
                }
            }
        }
    }

    /// The tracks, numbered from 0.
    pub fn finish(self) -> StoredTracks {
        self.tracks.into_iter().enumerate().collect()
    }
}

/// The numbers of the tracks each view sees, in order.
pub fn per_view(tracks: &StoredTracks) -> BTreeMap<IndexT, Vec<usize>> {
    let mut views: BTreeMap<IndexT, Vec<usize>> = BTreeMap::new();
    for (&number, track) in tracks {
        for &(view, _) in &track.observations {
            views.entry(view).or_default().push(number);
        }
    }
    views
}

/// The pairs of views that see a track together, the lower id first.
pub fn covisible_pairs(tracks: &StoredTracks) -> BTreeSet<(IndexT, IndexT)> {
    let mut pairs = BTreeSet::new();
    for track in tracks.values() {
        for (k, &(first, _)) in track.observations.iter().enumerate() {
            pairs.extend(
                track.observations[k + 1..]
                    .iter()
                    .map(|&(second, _)| (first, second)),
            );
        }
    }
    pairs
}

/// The values both ascending lists hold.
pub fn common(a: &[usize], b: &[usize]) -> Vec<usize> {
    let (mut a, mut b) = (a.iter().peekable(), b.iter().peekable());
    let mut both = Vec::new();
    while let (Some(&&x), Some(&&y)) = (a.peek(), b.peek()) {
        if x == y {
            both.push(x);
        }
        if x <= y {
            a.next();
        }
        if y <= x {
            b.next();
        }
    }
    both
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matches::{IndMatch, MatchesPerDesc};

    /// The pairs of views, each with its matches.
    type Listed<'a> = &'a [((IndexT, IndexT), &'a [(u32, u32)])];

    fn matches(pairs: Listed) -> PairwiseMatches {
        pairs
            .iter()
            .map(|&(views, list)| {
                let list = list
                    .iter()
                    .map(|&(i, j)| IndMatch { i, j, ratio: 0.0 })
                    .collect();
                (views, MatchesPerDesc::from([(DescriberType::Sift, list)]))
            })
            .collect()
    }

    fn features(tracks: &Tracks) -> Vec<Vec<(IndexT, u32)>> {
        tracks.tracks.iter().map(|t| t.features.clone()).collect()
    }

    #[test]
    fn stored_tracks_are_written_as_they_are_read() {
        let data = br#"[[0,{"descType":"sift","featPerView":[[1,{"featureId":3,"coords":[10.5,20.25],"scale":2.0,"depth":-1.0}],[4,{"featureId":0,"coords":[0.1,7.0],"scale":1.5,"depth":3.5}]]}],[2,{"descType":"sift","featPerView":[[2,{"featureId":9,"coords":[1.0,2.0],"scale":1.0,"depth":-1.0}]]}]]"#;
        let tracks = parse(data).unwrap();
        let folder = std::env::current_dir()
            .unwrap()
            .join("../../tmp/test-tracks");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("stored_{}.json", std::process::id()));
        save_stored(&tracks, &path).unwrap();
        let again = load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(tracks, again);
    }

    #[test]
    fn a_fork_keeps_the_feature_with_the_most_matches() {
        // Feature 1 of view 1 has two matches, feature 0 one.
        let forked = matches(&[
            ((1, 2), &[(1, 0)]),
            ((1, 3), &[(1, 0)]),
            ((1, 4), &[(0, 0)]),
            ((2, 4), &[(0, 0)]),
        ]);
        assert_eq!(
            features(&build(&forked, false, 2)),
            [vec![(1, 1), (2, 0), (3, 0), (4, 0)]]
        );
    }

    #[test]
    fn a_fork_of_equals_keeps_the_feature_numbered_first() {
        // Features 0 and 1 of view 1 end up in one track.
        let matches = matches(&[
            ((1, 2), &[(0, 0)]),
            ((1, 3), &[(1, 0)]),
            ((2, 3), &[(0, 0)]),
        ]);
        assert_eq!(
            features(&build(&matches, false, 2)),
            [vec![(1, 0), (2, 0), (3, 0)]]
        );
        let without = build(&matches, true, 2);
        assert!(without.tracks.is_empty());
        assert_eq!(without.dropped, 1);
    }

    #[test]
    fn tracks_are_numbered_by_their_representative() {
        let matches = matches(&[((1, 2), &[(1, 1)]), ((1, 3), &[(0, 9)])]);
        // The representative of each is its feature in the later view.
        assert_eq!(
            features(&build(&matches, true, 2)),
            [vec![(1, 1), (2, 1)], vec![(1, 0), (3, 9)]]
        );
        assert_eq!(build(&matches, true, 3).dropped, 2);
    }

    #[test]
    fn a_tracks_file_is_read() {
        let text = br#"[[4,{"descType":"sift","featPerView":[[7,{"featureId":1,"coords":[1.5,2.0]}],[3,{"featureId":0,"coords":[3.0,4.0],"scale":2.0,"depth":5.0}]]}],
            [9,{"descType":"sift","featPerView":[[3,{"featureId":2,"coords":[0.0,0.0]}]]}]]"#;
        let tracks = parse(text).unwrap();
        assert_eq!(tracks[&4].observations[0].0, 3);
        let plain = tracks[&4].observation(7).unwrap();
        assert_eq!((plain.scale, plain.depth), (1.0, -1.0));
        assert_eq!(covisible_pairs(&tracks), BTreeSet::from([(3, 7)]));
        let views = per_view(&tracks);
        assert_eq!(views[&3], [4, 9]);
        assert_eq!(common(&views[&3], &views[&7]), [4]);
    }

    #[test]
    fn written_as_a_list_of_numbered_tracks() {
        let tracks = build(&matches(&[((1, 2), &[(0, 0)])]), true, 2).tracks;
        let feature = PointFeature {
            x: 1.5,
            y: 2.0,
            scale: 3.0,
            orientation: 0.0,
        };
        let mut all = Features::new();
        all.insert((1, DescriberType::Sift), vec![feature]);
        let mut out = Vec::new();
        assert!(write_to(&mut out, &tracks, &all).is_err());
        all.insert((2, DescriberType::Sift), vec![feature]);
        out.clear();
        write_to(&mut out, &tracks, &all).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "[[0,{\"descType\":\"sift\",\"featPerView\":[\
             [1,{\"featureId\":0,\"coords\":[1.5,2.0],\"scale\":3.0,\"depth\":-1.0}],\
             [2,{\"featureId\":0,\"coords\":[1.5,2.0],\"scale\":3.0,\"depth\":-1.0}]]}]]"
        );
    }

    /// Tracks from their features, as (view, feature).
    fn stored(tracks: &[(DescriberType, &[(IndexT, u32)])]) -> StoredTracks {
        let track = |&(describer, features): &(DescriberType, &[(IndexT, u32)])| StoredTrack {
            describer,
            observations: (features.iter())
                .map(|&(view, feature)| {
                    let coords = [f64::from(view), f64::from(feature)];
                    let o = Observation {
                        feature,
                        coords,
                        scale: 1.0,
                        depth: -1.0,
                    };
                    (view, o)
                })
                .collect(),
        };
        tracks.iter().map(track).enumerate().collect()
    }

    fn merged(files: &[StoredTracks]) -> StoredTracks {
        let mut merger = Merger::default();
        files.iter().for_each(|file| merger.add(file.clone()));
        merger.finish()
    }

    /// The cases of upstream's `tracksMerger_test.cpp`.
    #[test]
    fn tracks_that_share_a_feature_are_merged() {
        use DescriberType::{Akaze, Sift};
        type Case<'a> = &'a [(DescriberType, &'a [(IndexT, u32)])];
        let cases: [(Case, Case, Case); 7] = [
            // None shared.
            (
                &[(Sift, &[(0, 1), (1, 2)])],
                &[(Sift, &[(0, 3), (2, 4)])],
                &[(Sift, &[(0, 1), (1, 2)]), (Sift, &[(0, 3), (2, 4)])],
            ),
            (
                &[(Sift, &[(0, 1), (1, 2)])],
                &[(Sift, &[(0, 1), (2, 5)])],
                &[(Sift, &[(0, 1), (1, 2), (2, 5)])],
            ),
            // Both in one file.
            (
                &[(Sift, &[(0, 1), (1, 2)]), (Sift, &[(1, 2), (2, 3)])],
                &[],
                &[(Sift, &[(0, 1), (1, 2), (2, 3)])],
            ),
            // Of different kinds.
            (
                &[(Sift, &[(0, 1), (1, 2)])],
                &[(Akaze, &[(0, 1), (1, 2)])],
                &[(Sift, &[(0, 1), (1, 2)]), (Akaze, &[(0, 1), (1, 2)])],
            ),
            // The longest wins, though it shares less.
            (
                &[
                    (Sift, &[(0, 1), (1, 1), (2, 1), (3, 1)]),
                    (Sift, &[(4, 2), (5, 2)]),
                ],
                &[(Sift, &[(0, 1), (4, 2), (5, 2), (6, 9)])],
                &[
                    (Sift, &[(0, 1), (1, 1), (2, 1), (3, 1), (6, 9)]),
                    (Sift, &[(4, 2), (5, 2)]),
                ],
            ),
            // Of equally long ones, that which shares more.
            (
                &[
                    (Sift, &[(0, 1), (1, 1), (2, 1)]),
                    (Sift, &[(3, 2), (4, 2), (5, 2)]),
                ],
                &[(Sift, &[(0, 1), (3, 2), (4, 2), (6, 9)])],
                &[
                    (Sift, &[(0, 1), (1, 1), (2, 1)]),
                    (Sift, &[(3, 2), (4, 2), (5, 2), (6, 9)]),
                ],
            ),
            // Else the first.
            (
                &[(Sift, &[(0, 1), (1, 1), (2, 1)]), (Sift, &[(3, 2), (4, 2)])],
                &[(Sift, &[(0, 1), (3, 2), (4, 2), (6, 9)])],
                &[
                    (Sift, &[(0, 1), (1, 1), (2, 1), (6, 9)]),
                    (Sift, &[(3, 2), (4, 2)]),
                ],
            ),
        ];
        for (first, second, expected) in cases {
            assert_eq!(merged(&[stored(first), stored(second)]), stored(expected));
        }
        assert!(merged(&[StoredTracks::new()]).is_empty());
    }
}
