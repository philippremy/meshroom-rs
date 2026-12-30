//! Homography growing: finds the planes of a scene one after another, growing a homography
//! from the frame of a single match (Srajer's thesis, as in upstream).

use av_core::IndexT;
use av_features::PointFeature;
use av_numeric::svd::svd;
use nalgebra::{DMatrix, DVector, Matrix3, Vector2, Vector3};
use rayon::prelude::*;

use super::refine::refine_homography;
use crate::matches::{IndMatch, MatchesPerDesc};
use crate::regions::AllRegions;

const MOST_HOMOGRAPHIES: usize = 10;
/// A homography needs this many matches.
const FEWEST_MATCHES: usize = 20;
const REFINEMENTS: usize = 8;
const SIMILARITY_TOLERANCE: f64 = 20.0;
const AFFINITY_TOLERANCE: f64 = 10.0;
const HOMOGRAPHY_TOLERANCE: f64 = 5.0;
const FEWEST_INLIERS: usize = 6;

/// The matches that lie on one of the planes.
pub fn filter(
    regions: &AllRegions,
    pair: (IndexT, IndexT),
    matches: &MatchesPerDesc,
) -> MatchesPerDesc {
    matches
        .iter()
        .map(|(&kind, matches)| {
            let first = &regions[&kind][&pair.0].features;
            let second = &regions[&kind][&pair.1].features;
            (kind, planes(first, second, matches))
        })
        .collect()
}

struct Matched<'a> {
    first: &'a [PointFeature],
    second: &'a [PointFeature],
}

impl Matched<'_> {
    fn points(&self, m: IndMatch) -> (Vector2<f64>, Vector2<f64>) {
        let (a, b) = (self.first[m.i as usize], self.second[m.j as usize]);
        (
            Vector2::new(a.x.into(), a.y.into()),
            Vector2::new(b.x.into(), b.y.into()),
        )
    }

    /// The positions in `matches` of those the transformation maps within `tolerance`.
    fn inliers(&self, matches: &[IndMatch], h: &Matrix3<f64>, tolerance: f64) -> Vec<usize> {
        let squared = tolerance * tolerance;
        (0..matches.len())
            .filter(|&k| {
                let (p, q) = self.points(matches[k]);
                let mapped = h * p.push(1.0);
                (q - mapped.xy() / mapped.z).norm_squared() < squared
            })
            .collect()
    }

    /// The similarity that takes the frame of one feature to that of the other.
    fn similarity(&self, m: IndMatch) -> Option<Matrix3<f64>> {
        let frame = |f: PointFeature| {
            let (scale, angle) = (f64::from(f.scale), f64::from(f.orientation));
            let (sin, cos) = angle.sin_cos();
            Matrix3::new(
                scale * cos,
                -scale * sin,
                f.x.into(),
                scale * sin,
                scale * cos,
                f.y.into(),
                0.0,
                0.0,
                1.0,
            )
        };
        let first = frame(self.first[m.i as usize]).try_inverse()?;
        Some(frame(self.second[m.j as usize]) * first)
    }

    /// The least squares affinity of the chosen matches.
    fn affinity(&self, matches: &[IndMatch], chosen: &[usize]) -> Option<Matrix3<f64>> {
        let n = chosen.len();
        let mut system = DMatrix::zeros(2 * n, 6);
        let mut values = DVector::zeros(2 * n);
        for (row, &k) in chosen.iter().enumerate() {
            let (p, q) = self.points(matches[k]);
            for (column, value) in [p.x, p.y, 1.0].into_iter().enumerate() {
                system[(row, column)] = value;
                system[(row + n, column + 3)] = value;
            }
            values[row] = q.x;
            values[row + n] = q.y;
        }
        let a = svd(&system)?.solve(&values, 1e-12);
        Some(Matrix3::new(
            a[0], a[1], a[2], a[3], a[4], a[5], 0.0, 0.0, 1.0,
        ))
    }

    /// The homography of the chosen matches, by the direct linear transform.
    fn homography(&self, matches: &[IndMatch], chosen: &[usize]) -> Option<Matrix3<f64>> {
        let n = chosen.len();
        let (first, second): (Vec<_>, Vec<_>) =
            chosen.iter().map(|&k| self.points(matches[k])).unzip();
        let (center_first, center_second) = (centering(&first), centering(&second));
        let mut system = DMatrix::zeros(2 * n, 9);
        for (row, (p, q)) in first.iter().zip(&second).enumerate() {
            let p: Vector3<f64> = center_first * p.push(1.0);
            let q: Vector3<f64> = center_second * q.push(1.0);
            for column in 0..3 {
                system[(row, column)] = p[column];
                system[(row, 6 + column)] = -q.x * p[column];
                system[(row + n, 3 + column)] = p[column];
                system[(row + n, 6 + column)] = -q.y * p[column];
            }
        }
        let v = svd(&system)?.v;
        let h = Matrix3::from_fn(|i, j| v[(3 * i + j, 8)]);
        Some(scaled(center_second.try_inverse()? * h * center_first))
    }

    /// Grows a homography from one match. Returns it with the matches it explains.
    fn grow(&self, matches: &[IndMatch], seed: usize) -> Option<(Matrix3<f64>, Vec<usize>)> {
        let mut inliers = Vec::new();
        let mut transformation = Matrix3::identity();
        for step in 0..REFINEMENTS {
            let tolerance;
            (transformation, tolerance) = match step {
                0 => (self.similarity(matches[seed])?, SIMILARITY_TOLERANCE),
                1..=4 => (self.affinity(matches, &inliers)?, AFFINITY_TOLERANCE),
                _ => (self.homography(matches, &inliers)?, HOMOGRAPHY_TOLERANCE),
            };
            inliers = self.inliers(matches, &transformation, tolerance);
            if inliers.len() < FEWEST_INLIERS {
                return None;
            }
        }
        (transformation != Matrix3::identity()).then_some((transformation, inliers))
    }
}

fn scaled(h: Matrix3<f64>) -> Matrix3<f64> {
    if h[(2, 2)].abs() > f64::EPSILON {
        h / h[(2, 2)]
    } else {
        h
    }
}

/// Moves the points to their mean and scales each axis by its deviation.
fn centering(points: &[Vector2<f64>]) -> Matrix3<f64> {
    let n = points.len() as f64;
    let mean = points.iter().sum::<Vector2<f64>>() / n;
    let squares: Vector2<f64> = points
        .iter()
        .map(|p| (p - mean).component_mul(&(p - mean)))
        .sum();
    let deviation = (squares / (n - 1.0)).map(|v| v.sqrt().max(0.1));
    Matrix3::new(
        1.0 / deviation.x,
        0.0,
        -mean.x / deviation.x,
        0.0,
        1.0 / deviation.y,
        -mean.y / deviation.y,
        0.0,
        0.0,
        1.0,
    )
}

fn planes(first: &[PointFeature], second: &[PointFeature], putative: &[IndMatch]) -> Vec<IndMatch> {
    let matched = Matched { first, second };
    let mut remaining = putative.to_vec();
    // The most distinctive matches seed first.
    remaining.sort_by(|a, b| a.ratio.total_cmp(&b.ratio));
    let mut found = Vec::new();
    for _ in 0..MOST_HOMOGRAPHIES {
        // A match that an earlier seed's plane explains is not used as a seed. Seeds are
        // grown in batches, so that the result is that of one thread.
        let mut used = vec![false; remaining.len()];
        let mut best: Option<(Matrix3<f64>, Vec<usize>)> = None;
        let mut next = 0;
        while next < remaining.len() {
            let batch: Vec<usize> = (next..remaining.len())
                .filter(|&k| !used[k])
                .take(2 * rayon::current_num_threads())
                .collect();
            let Some(&last) = batch.last() else {
                break;
            };
            next = last + 1;
            let grown: Vec<_> = batch
                .par_iter()
                .map(|&seed| (seed, matched.grow(&remaining, seed)))
                .collect();
            for (seed, result) in grown {
                let Some((h, inliers)) = result else {
                    continue;
                };
                if used[seed] {
                    continue;
                }
                inliers.iter().for_each(|&k| used[k] = true);
                if best.as_ref().is_none_or(|(_, b)| inliers.len() > b.len()) {
                    best = Some((h, inliers));
                }
            }
        }
        let Some((h, inliers)) = best else {
            break;
        };
        let points: Vec<_> = inliers
            .iter()
            .map(|&k| matched.points(remaining[k]))
            .collect();
        // Without a usable refinement, the homography stays as it grew, and so do its matches.
        let inliers = match refine_homography(&points, h, HOMOGRAPHY_TOLERANCE) {
            Some(h) => matched.inliers(&remaining, &scaled(h), HOMOGRAPHY_TOLERANCE),
            None => inliers,
        };
        if inliers.len() < FEWEST_MATCHES {
            break;
        }
        found.extend(inliers.iter().map(|&k| remaining[k]));
        let mut kept = vec![true; remaining.len()];
        inliers.iter().for_each(|&k| kept[k] = false);
        let mut flags = kept.into_iter();
        remaining.retain(|_| flags.next() == Some(true));
        if remaining.len() < FEWEST_MATCHES {
            break;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_two_planes() {
        let feature = |x: f32, y: f32, scale: f32| PointFeature {
            x,
            y,
            scale,
            orientation: 0.0,
        };
        let mut first = Vec::new();
        let mut second = Vec::new();
        // One plane is shifted, the other shifted and twice as large; then outliers.
        for k in 0..100u32 {
            let (x, y) = ((k % 10) as f32 * 20.0, (k / 10) as f32 * 20.0);
            first.push(feature(x, y, 2.0));
            second.push(feature(x + 30.0, y + 5.0, 2.0));
        }
        for k in 0..60u32 {
            let (x, y) = (500.0 + (k % 10) as f32 * 20.0, (k / 10) as f32 * 20.0);
            first.push(feature(x, y, 2.0));
            second.push(feature(2.0 * x, 2.0 * y + 300.0, 4.0));
        }
        for k in 0..40u32 {
            first.push(feature((k * 37 % 400) as f32, (k * 91 % 400) as f32, 2.0));
            second.push(feature((k * 53 % 397) as f32, (k * 17 % 389) as f32, 2.0));
        }
        let matches: Vec<IndMatch> = (0..200)
            .map(|k| IndMatch {
                i: k,
                j: k,
                ratio: 0.5,
            })
            .collect();
        let mut found: Vec<u32> = planes(&first, &second, &matches)
            .iter()
            .map(|m| m.i)
            .collect();
        found.sort_unstable();
        assert!(found.iter().filter(|&&i| i < 160).count() == 160);
        assert!(found.len() <= 162, "{}", found.len());
    }
}
