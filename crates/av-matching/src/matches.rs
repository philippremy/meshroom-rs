//! Matches between the features of two images, and the text files that hold them.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use av_core::IndexT;
use av_features::{DescriberType, PointFeature};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IndMatch {
    /// The feature of the first view.
    pub i: u32,
    /// The feature of the second view.
    pub j: u32,
    /// The squared distance to the nearest descriptor over that to the second nearest.
    /// 0 where it is not known.
    pub ratio: f32,
}

pub type MatchesPerDesc = BTreeMap<DescriberType, Vec<IndMatch>>;

/// Matches of pairs of views.
pub type PairwiseMatches = BTreeMap<(IndexT, IndexT), MatchesPerDesc>;

pub fn count(matches: &MatchesPerDesc) -> usize {
    matches.values().map(Vec::len).sum()
}

/// Keeps at most one match for each position of each image. A point with several
/// orientations has a feature for each, and their matches can contradict one another. Of
/// competing matches, the one with the lowest `rank` is kept. The result is ordered by
/// position.
pub fn deduplicate(
    matches: &mut Vec<IndMatch>,
    first: &[PointFeature],
    second: &[PointFeature],
    rank: impl Fn(&IndMatch) -> f64,
) {
    // Adding zero turns -0 into 0.
    let position = |f: PointFeature| [f.x + 0.0, f.y + 0.0];
    let ends = |m: &IndMatch| {
        (
            position(first[m.i as usize]),
            position(second[m.j as usize]),
        )
    };
    matches.sort_by(|a, b| {
        rank(a)
            .total_cmp(&rank(b))
            .then_with(|| (a.i, a.j).cmp(&(b.i, b.j)))
    });
    let (mut taken_first, mut taken_second) = (HashSet::new(), HashSet::new());
    matches.retain(|m| {
        let (a, b) = ends(m);
        let (a, b) = (a.map(f32::to_bits), b.map(f32::to_bits));
        let free = !taken_first.contains(&a) && !taken_second.contains(&b);
        if free {
            taken_first.insert(a);
            taken_second.insert(b);
        }
        free
    });
    // No two share a first position now, so it orders them.
    matches.sort_by(|a, b| {
        let (a, b) = (ends(a).0, ends(b).0);
        a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
    });
}

/// Writes `<prefix>matches.txt` into `folder`, or one such file for each first view, its
/// name starting with the view's id.
pub fn save(
    matches: &PairwiseMatches,
    folder: &Path,
    per_view: bool,
    prefix: &str,
) -> io::Result<()> {
    if !per_view {
        return save_file(&folder.join(format!("{prefix}matches.txt")), matches.iter());
    }
    let mut views: Vec<IndexT> = matches.keys().map(|&(first, _)| first).collect();
    views.dedup();
    for view in views {
        let path = folder.join(format!("{view}.{prefix}matches.txt"));
        save_file(&path, matches.range((view, 0)..=(view, IndexT::MAX)))?;
    }
    Ok(())
}

fn save_file<'a>(
    path: &Path,
    pairs: impl Iterator<Item = (&'a (IndexT, IndexT), &'a MatchesPerDesc)>,
) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let written = File::create(&temporary).and_then(|file| {
        let mut out = BufWriter::new(file);
        write_to(&mut out, pairs)?;
        out.flush()
    });
    let renamed = written.and_then(|()| fs::rename(&temporary, path));
    if renamed.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    renamed
}

fn write_to<'a>(
    out: &mut impl Write,
    pairs: impl Iterator<Item = (&'a (IndexT, IndexT), &'a MatchesPerDesc)>,
) -> io::Result<()> {
    for (&(first, second), per_desc) in pairs {
        writeln!(out, "{first} {second}")?;
        writeln!(out, "{}", per_desc.len())?;
        for (kind, matches) in per_desc {
            writeln!(out, "{kind} {}", matches.len())?;
            for m in matches {
                writeln!(out, "{} {}", m.i, m.j)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> PointFeature {
        PointFeature {
            x,
            y,
            scale: 1.0,
            orientation: 0.0,
        }
    }

    #[test]
    fn a_position_is_matched_once_and_the_best_match_wins() {
        // Features 0 and 1 of each image are one point with two orientations.
        let first = [at(1.0, 2.0), at(1.0, 2.0), at(1.0, 3.0), at(0.0, 9.0)];
        let second = [at(5.0, 5.0), at(5.0, 5.0), at(6.0, 5.0), at(7.0, 5.0)];
        let m = |i, j, ratio| IndMatch { i, j, ratio };
        let mut matches = vec![
            // Both orientations matched to the same point.
            m(0, 0, 0.5),
            m(1, 1, 0.25),
            // The same first position matched elsewhere.
            m(0, 2, 0.75),
            // Another first position matched to the taken second one.
            m(2, 0, 0.5),
            m(3, 3, 0.5),
        ];
        let expected = [m(3, 3, 0.5), m(1, 1, 0.25)];
        for _ in 0..matches.len() {
            matches.rotate_left(1);
            let mut kept = matches.clone();
            deduplicate(&mut kept, &first, &second, |m| m.ratio.into());
            assert_eq!(kept, expected);
        }
    }

    #[test]
    fn files_list_pairs_and_types() {
        let matches = PairwiseMatches::from([(
            (7, 3),
            MatchesPerDesc::from([(
                DescriberType::DspSift,
                vec![IndMatch {
                    i: 4,
                    j: 5,
                    ratio: 0.5,
                }],
            )]),
        )]);
        let mut out = Vec::new();
        write_to(&mut out, matches.iter()).unwrap();
        assert_eq!(out, b"7 3\n1\ndspsift 1\n4 5\n");
    }
}
