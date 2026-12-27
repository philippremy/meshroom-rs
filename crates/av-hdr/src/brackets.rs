//! Finding the groups of images taken at different exposures for one HDR
//! image: upstream's `hdr/brackets.cpp`.

use std::{collections::BTreeMap, path::PathBuf};

use av_core::IndexT;

/// An image and its exposure, upstream's `LuminanceInfo`.
#[derive(Clone, Debug, PartialEq)]
pub struct LuminanceInfo {
    pub view_id: IndexT,
    pub path: PathBuf,
    pub exposure: f32,
}

/// The images of each folder, by path; images whose file does not exist are
/// left out.
fn split_by_folder(infos: &[LuminanceInfo]) -> Vec<Vec<LuminanceInfo>> {
    let mut found: Vec<LuminanceInfo> = infos
        .iter()
        .filter_map(|info| {
            let path = info.path.canonicalize().ok()?;
            Some(LuminanceInfo {
                path,
                ..info.clone()
            })
        })
        .collect();
    found.sort_by(|a, b| a.path.as_os_str().cmp(b.path.as_os_str()));
    let mut split: Vec<Vec<LuminanceInfo>> = Vec::new();
    for info in found {
        match split.last_mut() {
            Some(current) if current[0].path.parent() == info.path.parent() => current.push(info),
            _ => split.push(vec![info]),
        }
    }
    split
}

/// Runs of increasing or decreasing exposures; an extremum ends one run and
/// starts the next, and equal neighbours are apart.
fn split_monotonic(infos: &[LuminanceInfo]) -> Vec<Vec<LuminanceInfo>> {
    let Some(first) = infos.first() else {
        return Vec::new();
    };
    let mut split = Vec::new();
    let mut current = vec![first.clone()];
    for index in 1..infos.len() {
        let (value, previous) = (infos[index].exposure, infos[index - 1].exposure);
        if value == previous {
            split.push(std::mem::replace(&mut current, vec![infos[index].clone()]));
            continue;
        }
        current.push(infos[index].clone());
        if let Some(next) = infos.get(index + 1)
            && (next.exposure - value) * (value - previous) < 0.0
        {
            split.push(std::mem::replace(&mut current, vec![infos[index].clone()]));
        }
    }
    split.push(current);
    split
}

/// Where `smaller`'s exposures appear in a row in `larger`.
fn find_run(smaller: &[LuminanceInfo], larger: &[LuminanceInfo]) -> Option<usize> {
    // Upstream stops one start short and never finds the run at the end
    // (docs/upstream-quirks.md).
    (0..=larger.len().checked_sub(smaller.len())?).find(|&start| {
        smaller
            .iter()
            .zip(&larger[start..])
            .all(|(a, b)| a.exposure == b.exposure)
    })
}

/// The views of each HDR image, by exposure; all groups have the size most
/// runs of exposures have.
pub fn estimate_groups(infos: &[LuminanceInfo]) -> Vec<Vec<IndexT>> {
    let mut runs: Vec<Vec<LuminanceInfo>> = split_by_folder(infos)
        .iter()
        .flat_map(|folder| split_monotonic(folder))
        .collect();
    for run in &mut runs {
        run.sort_by(|a, b| a.exposure.total_cmp(&b.exposure));
    }
    // The size most runs have; the larger one of a tie, so that outliers do
    // not win.
    let mut votes: BTreeMap<usize, usize> = BTreeMap::new();
    for run in &runs {
        *votes.entry(run.len()).or_default() += 1;
    }
    let mut best = (0, 0);
    for (&size, &count) in &votes {
        if count > best.1 || (count == best.1 && size > best.0) {
            best = (size, count);
        }
    }
    let size = best.0;
    let (mut kept, others): (Vec<_>, Vec<_>) = runs.into_iter().partition(|r| r.len() == size);
    // A longer run may hold a group with outliers around it.
    for other in others.iter().filter(|o| o.len() > size) {
        if let Some(start) = kept.iter().find_map(|run| find_run(run, other)) {
            kept.push(other[start..start + size].to_vec());
        }
    }
    let consistent = kept.windows(2).all(|pair| {
        pair[0]
            .iter()
            .zip(&pair[1])
            .all(|(a, b)| a.exposure == b.exposure)
    });
    if !consistent {
        tracing::warn!(
            "Non consistent exposures between poses have been detected. Most likely the dataset \
             has been captured with an automatic exposure mode enabled. Final result can be impacted."
        );
    }
    tracing::info!("Groups found : {}", kept.len());
    kept.into_iter()
        .map(|run| run.into_iter().map(|info| info.view_id).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn infos(folder: &std::path::Path, exposures: &[f32]) -> Vec<LuminanceInfo> {
        exposures
            .iter()
            .enumerate()
            .map(|(i, &exposure)| {
                let path = folder.join(format!("{i:03}.jpg"));
                std::fs::write(&path, b"").unwrap();
                LuminanceInfo {
                    view_id: i as IndexT,
                    path,
                    exposure,
                }
            })
            .collect()
    }

    #[test]
    fn groups_of_brackets() {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-brackets");
        std::fs::create_dir_all(&folder).unwrap();
        // Three images per HDR, the middle exposure first.
        let three = infos(&folder, &[2.0, 1.0, 4.0, 2.0, 1.0, 4.0, 2.0, 1.0, 4.0]);
        let groups = estimate_groups(&three);
        assert!(groups.iter().all(|g| g.len() == 2), "{groups:?}");
        let rising = infos(&folder, &[1.0, 2.0, 4.0, 1.0, 2.0, 4.0]);
        assert_eq!(estimate_groups(&rising), vec![vec![0, 1, 2], vec![3, 4, 5]]);
        // A missing file is left out: 2 4 | 4 1 | 1 2 4, so groups of two, and
        // 2 4 at the end of the long run (which upstream misses).
        let mut missing = rising.clone();
        missing[0].path = folder.join("none.jpg");
        let groups = estimate_groups(&missing);
        assert_eq!(groups, vec![vec![1, 2], vec![3, 2], vec![4, 5]]);
        assert!(estimate_groups(&[]).is_empty());
    }

    #[test]
    fn runs() {
        let at = |exposures: &[f32]| -> Vec<LuminanceInfo> {
            exposures
                .iter()
                .map(|&exposure| LuminanceInfo {
                    view_id: 0,
                    path: PathBuf::new(),
                    exposure,
                })
                .collect()
        };
        let sizes =
            |e: &[f32]| -> Vec<usize> { split_monotonic(&at(e)).iter().map(Vec::len).collect() };
        assert_eq!(sizes(&[1.0, 2.0, 3.0, 1.0, 2.0, 3.0]), [3, 2, 3]);
        assert_eq!(sizes(&[1.0, 1.0, 2.0]), [1, 2]);
        // The run at the very end, which upstream misses.
        assert_eq!(find_run(&at(&[2.0, 3.0]), &at(&[1.0, 2.0, 3.0])), Some(1));
        assert_eq!(find_run(&at(&[5.0]), &at(&[1.0, 2.0])), None);
    }
}
