//! Matching restricted to the features that a known relation allows.

use av_features::Descriptors;
use av_multiview::kernels::transfer_distance;
use nalgebra::{Matrix3, Vector2, Vector3};
use rayon::prelude::*;

use crate::matches::IndMatch;
use crate::search::Element;

/// For each feature of the first view, the one of the second which the homography places
/// closest, within `max_error` (squared pixels).
pub fn by_transfer(
    homography: &Matrix3<f64>,
    x: &[Vector2<f64>],
    y: &[Vector2<f64>],
    max_error: f64,
) -> Vec<IndMatch> {
    x.par_iter()
        .enumerate()
        .filter_map(|(i, &p)| {
            let mut best = max_error;
            let mut found = None;
            for (j, &q) in y.iter().enumerate() {
                let error = transfer_distance(homography, p, q);
                if error < best {
                    best = error;
                    found = Some(j);
                }
            }
            found.map(|j| IndMatch {
                i: i as u32,
                j: j as u32,
                ratio: 0.0,
            })
        })
        .collect()
}

/// For each feature of the first view, the most similar of those of the second which lie
/// within `max_error` (squared pixels) of its epipolar line, if it passes the ratio test.
/// `ratio` applies to squared descriptor distances.
pub fn by_descriptors(
    fundamental: &Matrix3<f64>,
    x: &[Vector2<f64>],
    y: &[Vector2<f64>],
    x_descriptors: &Descriptors,
    y_descriptors: &Descriptors,
    max_error: f64,
    ratio: f64,
) -> Vec<IndMatch> {
    match (x_descriptors, y_descriptors) {
        (Descriptors::Bytes(a), Descriptors::Bytes(b)) => {
            epipolar(fundamental, x, y, a, b, max_error, ratio)
        }
        (Descriptors::Floats(a), Descriptors::Floats(b)) => {
            epipolar(fundamental, x, y, a, b, max_error, ratio)
        }
        _ => Vec::new(),
    }
}

fn epipolar<T: Element>(
    fundamental: &Matrix3<f64>,
    x: &[Vector2<f64>],
    y: &[Vector2<f64>],
    x_descriptors: &[[T; 128]],
    y_descriptors: &[[T; 128]],
    max_error: f64,
    ratio: f64,
) -> Vec<IndMatch> {
    let y_norms: Vec<T::Norm> = y_descriptors.iter().map(T::norm).collect();
    x.par_iter()
        .enumerate()
        .filter_map(|(i, &p)| {
            let line: Vector3<f64> = fundamental * p.push(1.0);
            // The test `(line . q)² / |line.xy|² < max_error` without the division.
            let bound = max_error * line.xy().norm_squared();
            let descriptor = &x_descriptors[i];
            let norm = T::norm(descriptor);
            let (mut best, mut second, mut index) = (f32::INFINITY, f32::INFINITY, 0);
            for (j, q) in y.iter().enumerate() {
                let product = line.x * q.x + line.y * q.y + line.z;
                if product * product < bound {
                    let d = T::distance(descriptor, norm, &y_descriptors[j], y_norms[j]);
                    if d < best {
                        second = best;
                        best = d;
                        index = j as u32;
                    } else if d < second {
                        second = d;
                    }
                }
            }
            let found = IndMatch {
                i: i as u32,
                j: index,
                ratio: 0.0,
            };
            (second < f32::INFINITY && f64::from(best) < ratio * f64::from(second)).then_some(found)
        })
        .collect()
}
