//! **Provisional, to be revisited** once the solver for bundle adjustment is chosen.
//!
//! Upstream refines the homographies of homography growing with Ceres. Until the port has
//! decided what replaces Ceres (`docs/design.md`, "To revisit"), this small
//! Levenberg-Marquardt stands in for it, for this one problem only. It is not meant to grow
//! into a general solver.

use nalgebra::{Matrix3, SMatrix, SVector, Vector2};

const ITERATIONS: usize = 10;
const FLOOR: f64 = 0.25;

/// Fits the homography to the point pairs, with a loss that lets those far beyond
/// `tolerance` go. The result is not normalised.
pub fn refine_homography(
    points: &[(Vector2<f64>, Vector2<f64>)],
    mut h: Matrix3<f64>,
    tolerance: f64,
) -> Matrix3<f64> {
    let sigma = tolerance / (-(FLOOR * FLOOR).ln()).sqrt();
    let variance = sigma * sigma;
    let residual = |h: &Matrix3<f64>, (p, q): (Vector2<f64>, Vector2<f64>)| {
        let mapped = h * p.push(1.0);
        let error = q - mapped.xy() / mapped.z;
        let weight = (-error.norm_squared() / (2.0 * variance)).exp();
        (p, mapped, error, weight)
    };
    let cost = |h: &Matrix3<f64>| -> f64 {
        points
            .iter()
            .map(|&pair| {
                let weight = residual(h, pair).3;
                let r = -(weight + FLOOR).ln() + (1.0 + FLOOR).ln();
                r * r
            })
            .sum()
    };
    let mut current = cost(&h);
    let mut damping = 1e-4;
    for _ in 0..ITERATIONS {
        let mut normal = SMatrix::<f64, 9, 9>::zeros();
        let mut gradient = SVector::<f64, 9>::zeros();
        for &pair in points {
            let (p, mapped, error, weight) = residual(&h, pair);
            let distance = error.norm();
            if distance == 0.0 {
                continue;
            }
            let r = -(weight + FLOOR).ln() + (1.0 + FLOOR).ln();
            // The derivative of the residual by the distance, then by the mapped point.
            let slope = weight * distance / (variance * (weight + FLOOR));
            let by_point = -error / distance * slope;
            let projected = mapped.xy() / mapped.z;
            let homogeneous = p.push(1.0) / mapped.z;
            let mut row = SVector::<f64, 9>::zeros();
            for j in 0..3 {
                row[j] = by_point.x * homogeneous[j];
                row[3 + j] = by_point.y * homogeneous[j];
                row[6 + j] = -by_point.dot(&projected) * homogeneous[j];
            }
            normal += row * row.transpose();
            gradient += row * r;
        }
        let mut damped = normal;
        for i in 0..9 {
            damped[(i, i)] += damping * normal[(i, i)].max(1e-12);
        }
        let Some(step) = damped.cholesky().map(|c| c.solve(&gradient)) else {
            damping *= 10.0;
            continue;
        };
        let candidate = h - Matrix3::from_fn(|i, j| step[3 * i + j]);
        let next = cost(&candidate);
        if next < current {
            let done = current - next <= current * 1e-6;
            h = candidate;
            current = next;
            damping /= 10.0;
            if done {
                break;
            }
        } else {
            damping *= 10.0;
        }
    }
    h
}
