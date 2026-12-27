//! Finding the groups of images taken at different exposures for one HDR
//! image: upstream's `hdr/brackets.cpp`.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use av_core::IndexT;
use av_sfmdata::SfmData;

use crate::Error;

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
    warn_if_inconsistent(&kept);
    tracing::info!("Groups found : {}", kept.len());
    kept.into_iter()
        .map(|run| run.into_iter().map(|info| info.view_id).collect())
        .collect()
}

fn warn_if_inconsistent(groups: &[Vec<LuminanceInfo>]) {
    let consistent = groups.windows(2).all(|pair| {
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
}

/// Groups of `size` neighbouring images each, by exposure within a group.
fn divide_groups(infos: &[LuminanceInfo], size: usize) -> Result<Vec<Vec<IndexT>>, Error> {
    let mut groups = Vec::new();
    for folder in split_by_folder(infos) {
        if folder.len() % size != 0 {
            return Err(Error::Groups(folder.len(), size));
        }
        for group in folder.chunks(size) {
            // Upstream leaves them by name (docs/upstream-quirks.md).
            let mut group = group.to_vec();
            group.sort_by(|a, b| a.exposure.total_cmp(&b.exposure));
            groups.push(group);
        }
    }
    warn_if_inconsistent(&groups);
    Ok(groups
        .into_iter()
        .map(|group| group.into_iter().map(|info| info.view_id).collect())
        .collect())
}

/// The views of each HDR image of a scene, by exposure. With a `size` of 0, how many belong
/// together is found from the exposures.
pub fn scene_groups(scene: &SfmData, size: usize) -> Result<Vec<Vec<IndexT>>, Error> {
    let settings: Vec<_> = scene
        .views
        .values()
        .map(|view| (view, view.image.exposure_setting()))
        .collect();
    let mut f_numbers: Vec<f64> = settings.iter().map(|(_, s)| s.f_number).collect();
    f_numbers.sort_by(f64::total_cmp);
    f_numbers.dedup();
    if f_numbers.len() > 1 {
        tracing::warn!(
            "Different apertures amongst the dataset. For correct HDR, you should only change the \
             shutter speed (and eventually the ISO). Used f-numbers: {f_numbers:?}"
        );
    }
    let infos: Vec<LuminanceInfo> = settings
        .iter()
        .map(|(view, setting)| LuminanceInfo {
            view_id: view.id,
            path: PathBuf::from(&view.image.path),
            exposure: setting.standard_exposure() as f32,
        })
        .collect();
    if size == 0 {
        Ok(estimate_groups(&infos))
    } else {
        divide_groups(&infos, size)
    }
}

/// What the samples say about one image's brightness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Luminance {
    pub view: IndexT,
    pub exposure: f64,
    pub count: usize,
    pub sum: f64,
    pub min: f64,
    pub max: f64,
}

impl Luminance {
    /// Of an image without samples.
    pub fn unknown(view: IndexT) -> Self {
        Self {
            view,
            exposure: -1.0,
            count: 0,
            sum: 0.0,
            min: 1e6,
            max: 0.0,
        }
    }

    pub fn add(&mut self, exposure: f32, [r, g, b]: [f32; 3]) {
        let value = f64::from(r * 0.2126 + g * 0.7152 + b * 0.0722);
        self.exposure = f64::from(exposure);
        self.count += 1;
        self.sum += value;
        self.min = self.min.min(value);
        self.max = self.max.max(value);
    }

    fn mean(&self) -> f64 {
        if self.count > 0 {
            self.sum / self.count as f64
        } else {
            0.0
        }
    }
}

/// Writes upstream's file of luminance statistics, the images of each group in their order.
pub fn write_statistics(path: &Path, groups: &[Vec<Luminance>]) -> Result<(), Error> {
    use std::fmt::Write;
    let mut text = format!(
        "{}\n{}\n# viewId ; exposure ; sampleNumber ; meanLuminance ; minLuminance ; maxLuminance\n",
        groups.len(),
        groups.first().map_or(0, Vec::len)
    );
    for l in groups.iter().flatten() {
        let mean = l.mean();
        writeln!(
            text,
            "{} {} {} {mean} {} {}",
            l.view, l.exposure, l.count, l.min, l.max
        )
        .expect("writing to a string");
    }
    std::fs::write(path, text).map_err(|e| Error::Io(path.to_owned(), e))
}

/// Which image of the groups, all of `size` images, gives the HDR images their exposure: the one
/// whose mean luminance is on average the closest to `target`, by the statistics in `path`.
pub fn best_exposed(path: &Path, groups: usize, size: usize, target: f64) -> Result<usize, Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::Io(path.to_owned(), e))?;
    let means =
        mean_luminances(&text, groups, size).ok_or_else(|| Error::Statistics(path.to_owned()))?;
    // Where the highlights are saturated, the mean may fall again.
    let mut last = means.len() - 1;
    while last > 1 && (means[last] < means[last - 1] || means[last] < means[last - 2]) {
        last -= 1;
    }
    // Upstream never takes the last one (docs/upstream-quirks.md).
    let mut best = (0, 1000.0);
    for (index, mean) in means[..last].iter().enumerate() {
        let difference = (mean - target).abs();
        if difference < best.1 {
            best = (index, difference);
        }
    }
    Ok(best.0)
}

/// The mean over the groups for each place in them; not a number where nothing is known.
fn mean_luminances(text: &str, groups: usize, size: usize) -> Option<Vec<f64>> {
    let mut lines = text.lines();
    let mut number = || lines.next()?.trim().parse::<usize>().ok();
    let (file_groups, file_size) = (number()?, number()?);
    if file_groups != groups || file_size != size || size == 0 {
        return None;
    }
    let mut sums = vec![(0.0, 0.0); size];
    let mut lines = lines.skip(1);
    for index in 0..groups * size {
        let fields: Vec<f64> = lines
            .next()?
            .split_whitespace()
            .map(|field| field.parse().ok())
            .collect::<Option<_>>()?;
        let &[_, exposure, _, mean, _, _] = fields.as_slice() else {
            return None;
        };
        if exposure > 0.0 {
            let sum = &mut sums[index % size];
            sum.0 += mean;
            sum.1 += 1.0;
        }
    }
    Some(sums.iter().map(|(sum, count)| sum / count).collect())
}

/// The views' intrinsics of groups, by intrinsic: which groups each has. `None` for a group
/// without one or with several.
pub fn groups_by_intrinsic(
    scene: &SfmData,
    groups: &[Vec<IndexT>],
) -> Option<BTreeMap<IndexT, Vec<usize>>> {
    let mut found: BTreeMap<IndexT, Vec<usize>> = BTreeMap::new();
    for (index, group) in groups.iter().enumerate() {
        let intrinsics: BTreeSet<Option<IndexT>> =
            group.iter().map(|id| scene.views[id].intrinsic).collect();
        let mut intrinsics = intrinsics.into_iter();
        let (Some(Some(intrinsic)), None) = (intrinsics.next(), intrinsics.next()) else {
            return None;
        };
        found.entry(intrinsic).or_default().push(index);
    }
    Some(found)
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

    #[test]
    fn divided_groups_are_by_exposure() {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-brackets");
        std::fs::create_dir_all(&folder).unwrap();
        let images = infos(&folder, &[2.0, 1.0, 4.0, 2.0, 1.0, 4.0]);
        assert_eq!(
            divide_groups(&images, 3).unwrap(),
            vec![vec![1, 0, 2], vec![4, 3, 5]]
        );
        assert!(matches!(
            divide_groups(&images, 4),
            Err(Error::Groups(6, 4))
        ));
    }

    #[test]
    fn the_reference_is_found_by_luminance() {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tests");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("hdr_statistics.txt");
        let group = |values: [Option<f32>; 4]| -> Vec<Luminance> {
            values
                .iter()
                .enumerate()
                .map(|(i, value)| {
                    let mut luminance = Luminance::unknown(i as IndexT);
                    if let Some(v) = value {
                        luminance.add(i as f32 + 1.0, [*v; 3]);
                    }
                    luminance
                })
                .collect()
        };
        let groups = [
            group([Some(0.1), Some(0.3), Some(0.6), Some(0.9)]),
            // What is missing does not move the others.
            group([None, Some(0.3), Some(0.6), Some(0.9)]),
        ];
        write_statistics(&path, &groups).unwrap();
        assert_eq!(best_exposed(&path, 2, 4, 0.35).unwrap(), 1);
        assert_eq!(best_exposed(&path, 2, 4, 0.55).unwrap(), 2);
        assert!(matches!(
            best_exposed(&path, 1, 4, 0.5),
            Err(Error::Statistics(_))
        ));
    }
}
