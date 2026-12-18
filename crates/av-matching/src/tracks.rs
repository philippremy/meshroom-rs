//! Tracks: the features of different views that matches join into one point.
//!
//! Later programs refer to tracks by number, so the numbering is upstream's. So is which
//! feature a track keeps where it has two of one view. Upstream takes both from the order
//! of LEMON's union-find, which [`Sets`] reproduces.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;

use av_core::IndexT;
use av_features::{DescriberType, PointFeature};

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
/// without it, one of them is kept. Tracks seen by fewer than `min_length` views are
/// dropped.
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
    for (&(first, second), per_desc) in matches {
        for (&kind, list) in per_desc {
            for m in list {
                sets.join(node((first, kind, m.i)), node((second, kind, m.j)));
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
        members.extend(sets.members(root).map(|k| (nodes[k].0, nodes[k].2)));
        let count = members.len();
        // Stable, so that the features of a view stay in their order.
        members.sort_by_key(|&(view, _)| view);
        // Of several features of a view, upstream keeps the last.
        members.dedup_by(|later, kept| {
            let same = later.0 == kept.0;
            if same {
                kept.1 = later.1;
            }
            same
        });
        if (remove_forks && members.len() != count) || members.len() < min_length {
            result.dropped += 1;
        } else {
            result.tracks.push(Track {
                describer: nodes[root].1,
                features: members.clone(),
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

/// Writes the `double` that holds `value`.
fn number_to(out: &mut impl Write, value: f32) -> io::Result<()> {
    serde_json::to_writer(out, &f64::from(value)).map_err(io::Error::from)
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
    fn a_fork_keeps_the_feature_upstream_keeps() {
        // Features 0 and 1 of view 1 end up in one track.
        let matches = matches(&[
            ((1, 2), &[(0, 0)]),
            ((1, 3), &[(1, 0)]),
            ((2, 3), &[(0, 0)]),
        ]);
        // The set is (3, 0), (1, 1), then (2, 0), (1, 0).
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
}
