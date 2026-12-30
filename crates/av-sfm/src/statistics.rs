//! Upstream's `sfmStatistics`: the residuals, observation lengths and scales of
//! a reconstruction, as box statistics and histograms, of all its views or of
//! some; and their statistics view by view.

use std::collections::{BTreeMap, BTreeSet};

use av_core::IndexT;
use av_sfmdata::SfmData;

use crate::triangulation::cameras;

/// Upstream's `BoxStats`: the least, greatest, mean, median and quartiles of
/// values, all 0 for none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxStats {
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub median: f64,
    pub first_quartile: f64,
    pub third_quartile: f64,
}

impl BoxStats {
    pub fn of(values: impl IntoIterator<Item = f64>) -> Self {
        let mut sorted: Vec<f64> = values.into_iter().collect();
        if sorted.is_empty() {
            return Self::default();
        }
        sorted.sort_by(f64::total_cmp);
        let n = sorted.len();
        Self {
            min: sorted[0],
            max: sorted[n - 1],
            // Summed in order, as upstream sums the sorted values.
            mean: sorted.iter().sum::<f64>() / n as f64,
            median: sorted[n / 2],
            first_quartile: sorted[n / 4],
            third_quartile: sorted[n * 3 / 4],
        }
    }
}

/// Upstream's `utils::Histogram`: counts of values in equal bins from `start`
/// to `end`, `end` itself in the last one.
#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    pub start: f64,
    pub end: f64,
    pub bins: Vec<usize>,
    pub underflow: usize,
    pub overflow: usize,
}

impl Default for Histogram {
    /// Upstream's default: ten bins from 0 to 1.
    fn default() -> Self {
        Self::new(0.0, 1.0, 10)
    }
}

impl Histogram {
    pub fn new(start: f64, end: f64, bins: usize) -> Self {
        Self {
            start,
            end,
            bins: vec![0; bins],
            underflow: 0,
            overflow: 0,
        }
    }

    pub fn add(&mut self, x: f64) {
        if x < self.start {
            self.underflow += 1;
        } else if x > self.end {
            self.overflow += 1;
        } else if !self.bins.is_empty() {
            let per_unit = self.bins.len() as f64 / (self.end - self.start);
            let i = ((x - self.start) * per_unit) as usize;
            let last = self.bins.len() - 1;
            self.bins[i.min(last)] += 1;
        }
    }

    /// Where each bin starts. Upstream's `GetXbinsValue` spreads them from
    /// `start` to `end` itself, which puts every bin but the first after where
    /// it starts: see `docs/agents/upstream-quirks.md`.
    pub fn bin_starts(&self) -> Vec<f64> {
        let width = (self.end - self.start) / self.bins.len() as f64;
        (0..self.bins.len())
            .map(|i| self.start + width * i as f64)
            .collect()
    }

    /// Each count divided by `by` and rounded, as upstream averages the
    /// histogram of all views over the cameras. Nothing for no cameras.
    pub fn averaged(mut self, by: usize) -> Self {
        if by > 0 {
            for count in &mut self.bins {
                *count = (*count as f64 / by as f64).round() as usize;
            }
        }
        self
    }
}

/// The views to count: all of them if none are named.
fn counted(views: &BTreeSet<IndexT>, view: IndexT) -> bool {
    views.is_empty() || views.contains(&view)
}

/// How far each observation of the named views is from where its camera sees
/// its landmark, in pixels, distortion included. Observations by views without
/// a camera are left out, where upstream would throw.
fn residuals(sfm: &SfmData, views: &BTreeSet<IndexT>) -> BTreeMap<IndexT, Vec<f64>> {
    let cameras = cameras(sfm);
    let mut residuals: BTreeMap<IndexT, Vec<f64>> = BTreeMap::new();
    for landmark in sfm.landmarks.values() {
        for (&view, observation) in &landmark.observations {
            if !counted(views, view) {
                continue;
            }
            let Some(camera) = cameras.get(&view) else {
                continue;
            };
            let seen = camera
                .intrinsic
                .project(camera.pose.to_camera(landmark.position));
            residuals
                .entry(view)
                .or_default()
                .push((observation.position - seen).norm());
        }
    }
    residuals
}

/// Upstream's `computeResidualsHistogram`: bins of a fifth of a pixel up to
/// the largest residual, at most 30 pixels.
pub fn residuals_histogram(sfm: &SfmData, views: &BTreeSet<IndexT>) -> (BoxStats, Histogram) {
    let values: Vec<f64> = residuals(sfm, views).into_values().flatten().collect();
    if values.is_empty() {
        return (BoxStats::default(), Histogram::default());
    }
    let stats = BoxStats::of(values.iter().copied());
    let max = (stats.max.ceil() as usize).clamp(1, 30);
    let mut histogram = Histogram::new(0.0, max as f64, max * 5);
    values.iter().for_each(|&v| histogram.add(v));
    (stats, histogram)
}

/// Upstream's `computeObservationsLengthsHistogram`: how many views see each
/// landmark seen by one of the named views, in bins of one up to the largest,
/// at most 1000.
pub fn observation_lengths_histogram(
    sfm: &SfmData,
    views: &BTreeSet<IndexT>,
) -> (BoxStats, Histogram) {
    let lengths: Vec<f64> = sfm
        .landmarks
        .values()
        .filter(|l| l.observations.keys().any(|&v| counted(views, v)))
        .map(|l| l.observations.len() as f64)
        .collect();
    if lengths.is_empty() {
        return (BoxStats::default(), Histogram::default());
    }
    let stats = BoxStats::of(lengths.iter().copied());
    let max = (stats.max.ceil() as usize + 1).clamp(1, 1000);
    let mut histogram = Histogram::new(0.0, max as f64, max);
    lengths.iter().for_each(|&v| histogram.add(v));
    (stats, histogram)
}

/// Upstream's `computeScaleHistogram`: the scales of the named views'
/// observations, from 0 to the largest, at most 100, in one bin more than that.
pub fn scale_histogram(sfm: &SfmData, views: &BTreeSet<IndexT>) -> (BoxStats, Histogram) {
    let scales: Vec<f64> = sfm
        .landmarks
        .values()
        .flat_map(|l| l.observations.iter())
        .filter(|&(&v, _)| counted(views, v))
        .map(|(_, o)| o.scale)
        .collect();
    if scales.is_empty() {
        return (BoxStats::default(), Histogram::default());
    }
    let stats = BoxStats::of(scales.iter().copied());
    // A negative or NaN largest scale gives 0 here, then 1, as in upstream's
    // `size_t`; unlike upstream's, the conversion is defined.
    let max = (stats.max.ceil() as usize).clamp(1, 100);
    let mut histogram = Histogram::new(0.0, max as f64, max + 1);
    scales.iter().for_each(|&v| histogram.add(v));
    (stats, histogram)
}

/// Upstream's `computeLandmarksPerView`: how many landmarks each view sees, in
/// the order of the views' ids; nothing without landmarks.
pub fn landmarks_per_view(sfm: &SfmData) -> Vec<usize> {
    if sfm.landmarks.is_empty() {
        return Vec::new();
    }
    let mut counts: BTreeMap<IndexT, usize> = BTreeMap::new();
    for landmark in sfm.landmarks.values() {
        for &view in landmark.observations.keys() {
            *counts.entry(view).or_default() += 1;
        }
    }
    sfm.views
        .keys()
        .map(|v| counts.get(v).copied().unwrap_or(0))
        .collect()
}

/// Upstream's `computeResidualsPerView`: the box statistics of each view's
/// residuals, in the order of the views' ids, zeros for a view without any;
/// nothing without landmarks.
pub fn residuals_per_view(sfm: &SfmData) -> Vec<BoxStats> {
    if sfm.landmarks.is_empty() {
        return Vec::new();
    }
    let residuals = residuals(sfm, &BTreeSet::new());
    sfm.views
        .keys()
        .map(|v| {
            residuals
                .get(v)
                .map_or_else(BoxStats::default, |r| BoxStats::of(r.iter().copied()))
        })
        .collect()
}

/// Upstream's `computeObservationsLengthsPerView`: the box statistics of how
/// many views see each landmark a view sees, in the order of the views' ids;
/// nothing without landmarks.
pub fn observation_lengths_per_view(sfm: &SfmData) -> Vec<BoxStats> {
    if sfm.landmarks.is_empty() {
        return Vec::new();
    }
    let mut lengths: BTreeMap<IndexT, Vec<f64>> = BTreeMap::new();
    for landmark in sfm.landmarks.values() {
        let length = landmark.observations.len() as f64;
        for &view in landmark.observations.keys() {
            lengths.entry(view).or_default().push(length);
        }
    }
    sfm.views
        .keys()
        .map(|v| {
            lengths
                .get(v)
                .map_or_else(BoxStats::default, |l| BoxStats::of(l.iter().copied()))
        })
        .collect()
}

/// Upstream's `getValidViews().size()`: the views with a pose and a camera.
pub fn camera_count(sfm: &SfmData) -> usize {
    cameras(sfm).len()
}

#[cfg(test)]
#[path = "../tests/unit/statistics.rs"]
mod tests;
