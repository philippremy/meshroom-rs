//! The relative pose problems of two views, for robust estimation.
//!
//! Points are in pixels, without distortion. Errors are squared distances, in the units each
//! kernel states.

use crate::{five_points_rays, rotation};
use std::f64::consts::PI;

use av_robust::{ContrarioKernel, Kernel, LeastSquaresKernel};
use nalgebra::{Matrix3, Vector2, Vector3};

use crate::{
    eight_points, five_points, four_points, seven_points, seven_points_spherical, ten_points,
};

/// Scales points by the image size and centres them, for the solvers' conditioning.
#[derive(Clone, Copy, Debug)]
struct Normalizer {
    transform: Matrix3<f64>,
    scale: f64,
}

impl Normalizer {
    fn from_image_size(width: u64, height: u64) -> Self {
        let scale = 1.0 / (width as f64 * height as f64).sqrt();
        let transform = Matrix3::new(
            scale,
            0.0,
            -0.5 * width as f64 * scale,
            0.0,
            scale,
            -0.5 * height as f64 * scale,
            0.0,
            0.0,
            1.0,
        );
        Self { transform, scale }
    }

    fn apply(&self, points: &[Vector2<f64>]) -> Vec<Vector2<f64>> {
        points
            .iter()
            .map(|p| {
                let h = self.transform * p.push(1.0);
                h.xy() / h.z
            })
            .collect()
    }
}

/// The squared distance, in the second view, of `y` to the epipolar line of `x`.
pub fn epipolar_distance(f: &Matrix3<f64>, x: Vector2<f64>, y: Vector2<f64>) -> f64 {
    let line = f * x.push(1.0);
    let product = line.dot(&y.push(1.0));
    product * product / line.xy().norm_squared()
}

/// The mean of the two epipolar distances, quartered to match the Sampson distance.
fn symmetric_epipolar_distance(f: &Matrix3<f64>, x: Vector2<f64>, y: Vector2<f64>) -> f64 {
    let (x, y) = (x.push(1.0), y.push(1.0));
    let line = f * x;
    let other = f.transpose() * y;
    let product = y.dot(&line);
    product * product * (1.0 / line.xy().norm_squared() + 1.0 / other.xy().norm_squared()) / 4.0
}

/// The squared distance of `y` to where the homography maps `x`.
pub fn transfer_distance(h: &Matrix3<f64>, x: Vector2<f64>, y: Vector2<f64>) -> f64 {
    let mapped = h * x.push(1.0);
    (y - mapped.xy() / mapped.z).norm_squared()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A fundamental matrix from seven points.
    Fundamental,
    /// A fundamental matrix from ten points of images with radial distortion.
    FundamentalDistorted,
    Homography,
}

/// A fundamental matrix or homography between two images of known size.
///
/// Errors are in normalised units: pixels times the second image's scale factor.
pub struct PlanarKernel {
    problem: Problem,
    x: Vec<Vector2<f64>>,
    y: Vec<Vector2<f64>>,
    first: Normalizer,
    second: Normalizer,
    log_alpha0: f64,
    /// Whether errors average the distances in both images.
    symmetric: bool,
}

impl PlanarKernel {
    /// `sizes` are the width and height of the two images.
    pub fn new(
        problem: Problem,
        x: &[Vector2<f64>],
        y: &[Vector2<f64>],
        sizes: [(u64, u64); 2],
    ) -> Self {
        let first = Normalizer::from_image_size(sizes[0].0, sizes[0].1);
        let second = Normalizer::from_image_size(sizes[1].0, sizes[1].1);
        let (width, height) = (sizes[1].0 as f64, sizes[1].1 as f64);
        let area = width * height;
        let log_alpha0 = if problem == Problem::Homography {
            (PI / area / (second.scale * second.scale)).log10()
        } else {
            let diameter = (width * width + height * height).sqrt();
            (2.0 * diameter / area / second.scale).log10()
        };
        Self {
            problem,
            x: first.apply(x),
            y: second.apply(y),
            first,
            second,
            log_alpha0,
            symmetric: false,
        }
    }

    /// Uses the symmetric epipolar distance, as the LO-RANSAC estimation does.
    pub fn symmetric(mut self) -> Self {
        self.symmetric = true;
        self
    }

    fn subset(&self, indices: &[usize]) -> (Vec<Vector2<f64>>, Vec<Vector2<f64>>) {
        indices.iter().map(|&i| (self.x[i], self.y[i])).unzip()
    }
}

impl Kernel for PlanarKernel {
    type Model = Matrix3<f64>;

    fn min_samples(&self) -> usize {
        match self.problem {
            Problem::Fundamental => 7,
            Problem::FundamentalDistorted => 10,
            Problem::Homography => 4,
        }
    }

    fn max_models(&self) -> usize {
        match self.problem {
            Problem::Fundamental => 3,
            Problem::FundamentalDistorted => 10,
            Problem::Homography => 1,
        }
    }

    fn len(&self) -> usize {
        self.x.len()
    }

    fn fit(&self, sample: &[usize], models: &mut Vec<Self::Model>) {
        let (x, y) = self.subset(sample);
        match self.problem {
            Problem::Fundamental => seven_points(&x, &y, models),
            Problem::FundamentalDistorted => ten_points(&x, &y, models),
            Problem::Homography => four_points(&x, &y, models),
        }
    }

    fn error(&self, index: usize, model: &Self::Model) -> f64 {
        let (x, y) = (self.x[index], self.y[index]);
        match self.problem {
            Problem::Homography => transfer_distance(model, x, y),
            _ if self.symmetric => symmetric_epipolar_distance(model, x, y),
            _ => epipolar_distance(model, x, y),
        }
    }

    fn unnormalize(&self, model: &mut Self::Model) {
        *model = match self.problem {
            Problem::Homography => match self.second.transform.try_inverse() {
                Some(inverse) => inverse * *model * self.first.transform,
                None => *model,
            },
            _ => self.second.transform.transpose() * *model * self.first.transform,
        };
    }
}

impl ContrarioKernel for PlanarKernel {
    fn log_alpha0(&self) -> f64 {
        self.log_alpha0
    }

    fn error_dimension(&self) -> f64 {
        if self.problem == Problem::Homography {
            2.0
        } else {
            1.0
        }
    }

    fn threshold_normalizer(&self) -> f64 {
        self.second.scale
    }

    fn unnormalize_error(&self, squared: f64) -> f64 {
        squared.sqrt() / self.second.scale
    }
}

impl LeastSquaresKernel for PlanarKernel {
    fn min_samples_least_squares(&self) -> usize {
        8
    }

    /// The eight point fit; for fundamental matrices only.
    fn fit_least_squares(
        &self,
        indices: &[usize],
        weights: Option<&[f64]>,
        models: &mut Vec<Self::Model>,
    ) {
        debug_assert!(self.problem == Problem::Fundamental);
        let (x, y) = self.subset(indices);
        eight_points(&x, &y, weights, models);
    }
}

/// An essential matrix between two calibrated cameras. Errors are in pixels of the second.
pub struct EssentialKernel {
    x: Vec<Vector2<f64>>,
    y: Vec<Vector2<f64>>,
    camera_x: Vec<Vector2<f64>>,
    camera_y: Vec<Vector2<f64>>,
    inverses: [Matrix3<f64>; 2],
    log_alpha0: f64,
    symmetric: bool,
}

impl EssentialKernel {
    /// `calibrations` are the matrices K of both cameras, `second_size` the size of the
    /// second image. `None` if a calibration cannot be inverted.
    pub fn new(
        x: &[Vector2<f64>],
        y: &[Vector2<f64>],
        calibrations: [Matrix3<f64>; 2],
        second_size: (u64, u64),
    ) -> Option<Self> {
        let inverses = [
            calibrations[0].try_inverse()?,
            calibrations[1].try_inverse()?,
        ];
        let to_camera = |points: &[Vector2<f64>], inverse: &Matrix3<f64>| -> Vec<Vector2<f64>> {
            points
                .iter()
                .map(|p| {
                    let h = inverse * p.push(1.0);
                    h.xy() / h.z
                })
                .collect()
        };
        let (width, height) = (second_size.0 as f64, second_size.1 as f64);
        let diameter = (width * width + height * height).sqrt();
        Some(Self {
            camera_x: to_camera(x, &inverses[0]),
            camera_y: to_camera(y, &inverses[1]),
            x: x.to_vec(),
            y: y.to_vec(),
            inverses,
            log_alpha0: (2.0 * diameter / (width * height) * 0.5).log10(),
            symmetric: false,
        })
    }

    /// Uses the distances in both images.
    pub fn symmetric(mut self) -> Self {
        self.symmetric = true;
        self
    }

    fn distance_to(&self, f: &Matrix3<f64>, x: Vector2<f64>, y: Vector2<f64>) -> f64 {
        if self.symmetric {
            symmetric_epipolar_distance(f, x, y)
        } else {
            epipolar_distance(f, x, y)
        }
    }

    /// The fundamental matrix that goes with an essential matrix of these cameras.
    pub fn fundamental(&self, essential: &Matrix3<f64>) -> Matrix3<f64> {
        self.inverses[1].transpose() * essential * self.inverses[0]
    }
}

impl Kernel for EssentialKernel {
    type Model = Matrix3<f64>;

    fn min_samples(&self) -> usize {
        5
    }

    fn max_models(&self) -> usize {
        10
    }

    fn len(&self) -> usize {
        self.x.len()
    }

    fn fit(&self, sample: &[usize], models: &mut Vec<Self::Model>) {
        let (x, y): (Vec<_>, Vec<_>) = sample
            .iter()
            .map(|&i| (self.camera_x[i], self.camera_y[i]))
            .unzip();
        five_points(&x, &y, models);
    }

    fn error(&self, index: usize, model: &Self::Model) -> f64 {
        self.distance_to(&self.fundamental(model), self.x[index], self.y[index])
    }

    fn errors(&self, model: &Self::Model, errors: &mut Vec<f64>) {
        let f = self.fundamental(model);
        errors.clear();
        errors.extend(
            self.x
                .iter()
                .zip(&self.y)
                .map(|(&x, &y)| self.distance_to(&f, x, y)),
        );
    }

    fn unnormalize(&self, _: &mut Self::Model) {}
}

impl ContrarioKernel for EssentialKernel {
    fn log_alpha0(&self) -> f64 {
        self.log_alpha0
    }

    fn error_dimension(&self) -> f64 {
        1.0
    }

    fn threshold_normalizer(&self) -> f64 {
        1.0
    }

    fn unnormalize_error(&self, squared: f64) -> f64 {
        squared.sqrt()
    }
}

/// A fundamental matrix between the rays of two equidistant cameras. Errors are the squared
/// epipolar products.
pub struct SphericalKernel {
    x: Vec<Vector3<f64>>,
    y: Vec<Vector3<f64>>,
}

impl SphericalKernel {
    pub fn new(x: Vec<Vector3<f64>>, y: Vec<Vector3<f64>>) -> Self {
        Self { x, y }
    }
}

impl Kernel for SphericalKernel {
    type Model = Matrix3<f64>;

    fn min_samples(&self) -> usize {
        7
    }

    fn max_models(&self) -> usize {
        3
    }

    fn len(&self) -> usize {
        self.x.len()
    }

    fn fit(&self, sample: &[usize], models: &mut Vec<Self::Model>) {
        let (x, y): (Vec<_>, Vec<_>) = sample.iter().map(|&i| (self.x[i], self.y[i])).unzip();
        seven_points_spherical(&x, &y, models);
    }

    fn error(&self, index: usize, model: &Self::Model) -> f64 {
        let product = (model * self.x[index]).dot(&self.y[index]);
        product * product
    }

    fn unnormalize(&self, _: &mut Self::Model) {}
}

impl ContrarioKernel for SphericalKernel {
    /// Upstream's value, which is not the logarithm of a probability.
    fn log_alpha0(&self) -> f64 {
        PI
    }

    fn error_dimension(&self) -> f64 {
        2.0
    }

    fn threshold_normalizer(&self) -> f64 {
        1.0
    }

    fn unnormalize_error(&self, squared: f64) -> f64 {
        squared.sqrt()
    }
}

/// The rotation between two cameras in one place, from the rays they see points along. Errors
/// are squared angles.
pub struct RotationKernel {
    x: Vec<Vector3<f64>>,
    y: Vec<Vector3<f64>>,
}

impl RotationKernel {
    pub fn new(x: Vec<Vector3<f64>>, y: Vec<Vector3<f64>>) -> Self {
        Self { x, y }
    }
}

impl Kernel for RotationKernel {
    type Model = Matrix3<f64>;

    fn min_samples(&self) -> usize {
        3
    }

    fn max_models(&self) -> usize {
        1
    }

    fn len(&self) -> usize {
        self.x.len()
    }

    fn fit(&self, sample: &[usize], models: &mut Vec<Self::Model>) {
        let (x, y): (Vec<_>, Vec<_>) = sample.iter().map(|&i| (self.x[i], self.y[i])).unzip();
        models.extend(rotation(&x, &y));
    }

    fn error(&self, index: usize, model: &Self::Model) -> f64 {
        let (x, y) = (model * self.x[index], self.y[index]);
        x.cross(&y).norm().atan2(x.dot(&y)).powi(2)
    }

    fn unnormalize(&self, _: &mut Self::Model) {}
}

impl ContrarioKernel for RotationKernel {
    /// Upstream's value, which is not the logarithm of a probability.
    fn log_alpha0(&self) -> f64 {
        PI
    }

    fn error_dimension(&self) -> f64 {
        2.0
    }

    fn threshold_normalizer(&self) -> f64 {
        1.0
    }

    fn unnormalize_error(&self, squared: f64) -> f64 {
        squared.sqrt()
    }
}

/// The relative pose of two cameras from the rays they see points along, with angles as
/// errors: the essential matrix, or the rotation alone.
pub struct RayKernel {
    x: Vec<Vector3<f64>>,
    y: Vec<Vector3<f64>>,
    rotation_only: bool,
    log_alpha0: f64,
}

impl RayKernel {
    /// `pixel_probability` is that of the second camera.
    pub fn new(
        x: Vec<Vector3<f64>>,
        y: Vec<Vector3<f64>>,
        rotation_only: bool,
        pixel_probability: f64,
    ) -> Self {
        Self {
            x,
            y,
            rotation_only,
            log_alpha0: (pixel_probability * 2.0).log10(),
        }
    }
}

impl Kernel for RayKernel {
    type Model = Matrix3<f64>;

    fn min_samples(&self) -> usize {
        if self.rotation_only { 3 } else { 5 }
    }

    fn max_models(&self) -> usize {
        if self.rotation_only { 1 } else { 10 }
    }

    fn len(&self) -> usize {
        self.x.len()
    }

    fn fit(&self, sample: &[usize], models: &mut Vec<Self::Model>) {
        let (x, y): (Vec<_>, Vec<_>) = sample.iter().map(|&i| (self.x[i], self.y[i])).unzip();
        if self.rotation_only {
            models.extend(rotation(&x, &y));
        } else {
            five_points_rays(&x, &y, models);
        }
    }

    /// The angle, in radians.
    fn error(&self, index: usize, model: &Self::Model) -> f64 {
        let (x, y) = (self.x[index], self.y[index]);
        // Rounding can take the cosine or sine past 1.
        if self.rotation_only {
            y.dot(&(model * x)).clamp(-1.0, 1.0).acos()
        } else {
            y.dot(&(model * x).normalize())
                .clamp(-1.0, 1.0)
                .asin()
                .abs()
        }
    }

    fn unnormalize(&self, _: &mut Self::Model) {}
}

impl ContrarioKernel for RayKernel {
    fn log_alpha0(&self) -> f64 {
        self.log_alpha0
    }

    fn error_dimension(&self) -> f64 {
        1.0
    }

    fn threshold_normalizer(&self) -> f64 {
        1.0
    }

    fn unnormalize_error(&self, error: f64) -> f64 {
        error
    }

    fn distance(&self, error: f64) -> f64 {
        error
    }

    fn largest_error(&self, precision: f64) -> f64 {
        precision
    }
}
