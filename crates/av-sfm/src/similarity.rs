//! Similarities of space: a scale, a rotation and a translation, and their estimation from
//! points known in two frames.

use std::f64::consts::PI;

use av_numeric::random::Mt19937;
use av_numeric::svd::svd;
use av_robust::{ContrarioKernel, Kernel, acransac};
use nalgebra::{Matrix3, Vector3};

const ITERATIONS: usize = 1024;

/// Takes a point `x` to `scale * rotation * x + translation`.
#[derive(Clone, Debug, PartialEq)]
pub struct Similarity {
    pub scale: f64,
    pub rotation: Matrix3<f64>,
    pub translation: Vector3<f64>,
}

impl Default for Similarity {
    fn default() -> Self {
        Self {
            scale: 1.0,
            rotation: Matrix3::identity(),
            translation: Vector3::zeros(),
        }
    }
}

impl Similarity {
    pub fn apply(&self, point: Vector3<f64>) -> Vector3<f64> {
        self.scale * self.rotation * point + self.translation
    }
}

fn mean(points: &[Vector3<f64>]) -> Vector3<f64> {
    points.iter().sum::<Vector3<f64>>() / points.len() as f64
}

/// The similarity that takes the points `from` closest to the points `to`, by Umeyama's least
/// squares method. `None` if there is none: no points, a mirror image, or all points in one
/// place.
pub fn fit(from: &[Vector3<f64>], to: &[Vector3<f64>], with_scaling: bool) -> Option<Similarity> {
    if from.is_empty() || from.len() != to.len() {
        return None;
    }
    let n = from.len() as f64;
    let (from_mean, to_mean) = (mean(from), mean(to));
    let mut covariance = Matrix3::zeros();
    let mut variance = 0.0;
    for (x, y) in from.iter().zip(to) {
        covariance += (y - to_mean) * (x - from_mean).transpose();
        variance += (x - from_mean).norm_squared();
    }
    covariance /= n;
    variance /= n;

    let found = svd(&covariance)?;
    let (u, v) = (found.u(), found.v);
    // Not a mirror image: flip along the smallest singular value.
    let mut signs = Vector3::new(1.0, 1.0, 1.0);
    if u.determinant() * v.determinant() < 0.0 {
        signs.z = -1.0;
    }
    let rotation = u * Matrix3::from_diagonal(&signs) * v.transpose();
    let scale = if with_scaling {
        found.singular_values.dot(&signs) / variance
    } else {
        1.0
    };
    (scale.is_finite() && scale >= f64::EPSILON).then(|| Similarity {
        scale,
        rotation,
        translation: to_mean - scale * rotation * from_mean,
    })
}

struct Points<'a> {
    from: &'a [Vector3<f64>],
    to: &'a [Vector3<f64>],
}

impl Kernel for Points<'_> {
    type Model = Similarity;

    fn min_samples(&self) -> usize {
        3
    }

    fn max_models(&self) -> usize {
        1
    }

    fn len(&self) -> usize {
        self.from.len()
    }

    fn fit(&self, sample: &[usize], models: &mut Vec<Similarity>) {
        let pick = |of: &[Vector3<f64>]| sample.iter().map(|&k| of[k]).collect::<Vec<_>>();
        models.extend(fit(&pick(self.from), &pick(self.to), true));
    }

    /// The fourth power of the distance: upstream squares an already squared one, and the
    /// inliers chosen follow from it.
    fn error(&self, index: usize, model: &Similarity) -> f64 {
        let squared = (self.to[index] - model.apply(self.from[index])).norm_squared();
        squared * squared
    }

    fn unnormalize(&self, _model: &mut Similarity) {}
}

impl ContrarioKernel for Points<'_> {
    fn log_alpha0(&self) -> f64 {
        PI.log10()
    }

    fn error_dimension(&self) -> f64 {
        2.0
    }

    fn threshold_normalizer(&self) -> f64 {
        1.0
    }

    fn unnormalize_error(&self, error: f64) -> f64 {
        error.sqrt()
    }
}

/// The similarity that takes most points `from` to their places in `to`, found by a-contrario
/// RANSAC and fitted to its inliers. With too few points to tell inliers apart, as upstream,
/// the best of the models through three of them.
pub fn estimate(
    from: &[Vector3<f64>],
    to: &[Vector3<f64>],
    generator: &mut Mt19937,
) -> Option<Similarity> {
    estimate_with_inliers(from, to, generator).map(|found| found.0)
}

/// As [`estimate`], with the numbers of the points that agree with it.
pub fn estimate_with_inliers(
    from: &[Vector3<f64>],
    to: &[Vector3<f64>],
    generator: &mut Mt19937,
) -> Option<(Similarity, Vec<usize>)> {
    let kernel = Points { from, to };
    let found = acransac(&kernel, generator, ITERATIONS, f64::INFINITY);
    let model = found.model?;
    // Upstream refines with a Levenberg-Marquardt loop; the least squares fit is its limit.
    let pick = |of: &[Vector3<f64>]| found.inliers.iter().map(|&k| of[k]).collect::<Vec<_>>();
    let fitted = fit(&pick(from), &pick(to), true).unwrap_or(model);
    Some((fitted, found.inliers))
}

#[cfg(test)]
mod tests {
    use nalgebra::Rotation3;

    use super::*;

    #[test]
    fn a_similarity_is_found_despite_outliers() {
        let truth = Similarity {
            scale: 2.5,
            rotation: Rotation3::from_euler_angles(0.3, -0.2, 1.1).into_inner(),
            translation: Vector3::new(4.0, -1.0, 2.0),
        };
        let from: Vec<_> = (0..40)
            .map(|k| {
                let k = f64::from(k);
                Vector3::new((k * 0.7).sin() * 3.0, (k * 1.3).cos() * 2.0, k * 0.1)
            })
            .collect();
        let mut to: Vec<_> = from.iter().map(|&p| truth.apply(p)).collect();
        for point in to.iter_mut().step_by(7) {
            *point += Vector3::new(5.0, 5.0, -3.0);
        }
        let found = estimate(&from, &to, &mut Mt19937::new(Mt19937::DEFAULT_SEED)).unwrap();
        assert!((found.scale - truth.scale).abs() < 1e-12);
        assert!((found.rotation - truth.rotation).norm() < 1e-12);
        assert!((found.translation - truth.translation).norm() < 1e-12);
    }

    #[test]
    fn a_mirror_image_is_not_fitted_by_a_reflection() {
        let from: [Vector3<f64>; 4] = [Vector3::x(), Vector3::y(), Vector3::z(), Vector3::zeros()];
        let to = from.map(|p| Vector3::new(-p.x, p.y, p.z));
        let found = fit(&from, &to, true).unwrap();
        assert!((found.rotation.determinant() - 1.0).abs() < 1e-12);
    }
}
