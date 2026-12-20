//! The refinement of the homographies of homography growing: upstream's
//! `RefineHRobustCostFunctor`, minimised as upstream has Ceres do it.

use av_solver::{CostFunction, Loss, Options, Problem, Termination, solve};
use nalgebra::{Matrix3, Vector2};

/// What a residual cannot fall below, however far off its point is.
const FLOOR: f64 = 0.25;

/// One correspondence: a residual by the distance of the mapped point, which levels off for
/// those far beyond the tolerance.
struct Transfer {
    from: Vector2<f64>,
    to: Vector2<f64>,
    variance: f64,
}

impl CostFunction for Transfer {
    fn residual_size(&self) -> usize {
        1
    }

    /// The nine numbers of the homography are stored column after column.
    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let h = Matrix3::from_column_slice(parameters[0]);
        let mapped = h * self.from.push(1.0);
        let projected = mapped.xy() / mapped.z;
        let error = self.to - projected;
        let weight = (-error.norm_squared() / (2.0 * self.variance)).exp();
        residuals[0] = -(weight + FLOOR).ln() + (1.0 + FLOOR).ln();

        let Some(jacobians) = jacobians else {
            return;
        };
        let distance = error.norm();
        if distance == 0.0 {
            return;
        }
        // The derivative of the residual by the distance, then by the mapped point.
        let slope = weight * distance / (self.variance * (weight + FLOOR));
        let by_point = -error / distance * slope;
        let from = self.from.push(1.0) / mapped.z;
        for j in 0..3 {
            jacobians[0][3 * j] = by_point.x * from[j];
            jacobians[0][3 * j + 1] = by_point.y * from[j];
            jacobians[0][3 * j + 2] = -by_point.dot(&projected) * from[j];
        }
    }
}

/// Fits the homography to the point pairs, letting those far beyond `tolerance` go. The
/// result is not normalised; `None` if there is no usable one.
pub(super) fn refine_homography(
    points: &[(Vector2<f64>, Vector2<f64>)],
    h: Matrix3<f64>,
    tolerance: f64,
) -> Option<Matrix3<f64>> {
    let sigma = tolerance / (-(FLOOR * FLOOR).ln()).sqrt();
    let mut problem = Problem::default();
    let block = problem.add_block(h.as_slice());
    for &(from, to) in points {
        let cost = Transfer {
            from,
            to,
            variance: sigma * sigma,
        };
        problem.add_residual(cost, Loss::SQUARED, &[block]);
    }
    let options = Options {
        max_iterations: 10,
        ..Options::default()
    };
    let summary = solve(&mut problem, &options);
    (summary.termination != Termination::Failure)
        .then(|| Matrix3::from_column_slice(problem.values(block)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_homography_is_fitted_despite_outliers() {
        let truth = Matrix3::new(1.1, 0.02, 5.0, -0.03, 0.95, -4.0, 1e-5, 2e-5, 1.0);
        let points: Vec<_> = (0..60)
            .map(|k| {
                let from = Vector2::new(f64::from(k % 8) * 100.0, f64::from(k / 8) * 100.0);
                let mapped = truth * from.push(1.0);
                let mut to = mapped.xy() / mapped.z;
                if k % 10 == 0 {
                    to += Vector2::new(200.0, -150.0);
                }
                (from, to)
            })
            .collect();
        let start = truth + Matrix3::new(0.002, 0.0, 1.0, 0.0, -0.002, -1.0, 0.0, 0.0, 0.0);
        let found = refine_homography(&points, start, 5.0).unwrap();
        // Close, not exact: the residual grows with the square of the distance, so each of the
        // ten iterations only halves what is left.
        assert!((found / found[(2, 2)] - truth).norm() < 0.1);
        assert!((start - truth).norm() > 1.0);
    }

    #[test]
    fn the_derivatives_are_those_of_the_residual() {
        let cost = Transfer {
            from: Vector2::new(3.0, -2.0),
            to: Vector2::new(4.0, 1.0),
            variance: 9.0,
        };
        let h = [1.0, 0.1, 0.01, -0.2, 0.9, 0.02, 2.0, -1.0, 1.0];
        let residual = |h: &[f64]| {
            let mut r = [0.0];
            cost.evaluate(&[h], &mut r, None);
            r[0]
        };
        let mut jacobian = [0.0; 9];
        cost.evaluate(&[&h], &mut [0.0], Some(&mut [&mut jacobian]));
        for (i, &derivative) in jacobian.iter().enumerate() {
            let (mut up, mut down) = (h, h);
            up[i] += 1e-6;
            down[i] -= 1e-6;
            let numeric = (residual(&up) - residual(&down)) / 2e-6;
            assert!((derivative - numeric).abs() < 1e-7, "{i}");
        }
    }
}
