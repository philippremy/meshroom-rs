//! Matches between the features of two images, and the text files that hold them.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use av_core::IndexT;
use av_features::{DescriberType, PointFeature};
use rayon::prelude::*;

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
    crate::file::replace(path, |out| write_to(out, pairs))
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("cannot read '{}': {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("'{}' is not a match file: {what}", path.display())]
    Syntax { path: PathBuf, what: String },
    #[error("there is no match file in the matches folders")]
    Nothing,
}

/// Reads every file whose name ends with `matches.txt` in the folders, skipping folders
/// that do not exist. The matches of a pair that several files hold are joined, in the
/// order of the folders' and files' names. The distance ratios are not stored.
pub fn load(folders: &[&Path]) -> Result<PairwiseMatches, LoadError> {
    let folders: BTreeSet<PathBuf> = folders
        .iter()
        .filter_map(|folder| folder.canonicalize().ok())
        .collect();
    let mut files = Vec::new();
    for folder in &folders {
        let io = |source| LoadError::Io {
            path: folder.clone(),
            source,
        };
        let mut found = Vec::new();
        for entry in fs::read_dir(folder).map_err(io)? {
            let path = entry.map_err(io)?.path();
            let named = path
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().ends_with(b"matches.txt"));
            if named && path.is_file() {
                found.push(path);
            }
        }
        found.sort();
        files.append(&mut found);
    }
    if files.is_empty() {
        return Err(LoadError::Nothing);
    }
    let read: Vec<PairwiseMatches> = files
        .par_iter()
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|source| LoadError::Io {
                path: path.clone(),
                source,
            })?;
            parse(&text).map_err(|what| LoadError::Syntax {
                path: path.clone(),
                what,
            })
        })
        .collect::<Result<_, _>>()?;
    let mut all = PairwiseMatches::new();
    for (pair, per_desc) in read.into_iter().flatten() {
        let joined = all.entry(pair).or_default();
        for (kind, mut matches) in per_desc {
            joined.entry(kind).or_default().append(&mut matches);
        }
    }
    Ok(all)
}

fn parse(text: &str) -> Result<PairwiseMatches, String> {
    fn next<'a, T: FromStr>(words: &mut impl Iterator<Item = &'a str>) -> Result<T, String>
    where
        T::Err: std::fmt::Display,
    {
        let word = words.next().ok_or("it ends too early")?;
        word.parse().map_err(|e| format!("'{word}': {e}"))
    }
    let mut words = text.split_ascii_whitespace().peekable();
    let mut pairs = PairwiseMatches::new();
    while words.peek().is_some() {
        let pair = (next(&mut words)?, next(&mut words)?);
        let kinds: usize = next(&mut words)?;
        for _ in 0..kinds {
            let kind: DescriberType = next(&mut words)?;
            let count: usize = next(&mut words)?;
            let matches = (0..count)
                .map(|_| {
                    Ok(IndMatch {
                        i: next(&mut words)?,
                        j: next(&mut words)?,
                        ratio: 0.0,
                    })
                })
                .collect::<Result<_, String>>()?;
            // As upstream reads it, a pair listed again in one file replaces the first.
            pairs.entry(pair).or_default().insert(kind, matches);
        }
    }
    Ok(pairs)
}

/// Keeps the matches of pairs within `views` and of the `kinds` asked for. A list shorter
/// than `fewest` is emptied, and one longer than `most` cut off; 0 sets no limit.
pub fn select(
    matches: &mut PairwiseMatches,
    views: &BTreeSet<IndexT>,
    kinds: &[DescriberType],
    fewest: usize,
    most: usize,
) {
    matches.retain(|&(first, second), per_desc| {
        per_desc.retain(|kind, list| {
            if list.len() < fewest {
                list.clear();
            } else if most > 0 {
                list.truncate(most);
            }
            kinds.contains(kind)
        });
        views.contains(&first) && views.contains(&second) && !per_desc.is_empty()
    });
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
#[path = "../tests/unit/matches.rs"]
mod tests;
