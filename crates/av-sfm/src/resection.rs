//! The pose of one more camera, from the reconstructed points its image shows.

use std::f64::consts::PI;

use av_camera::Intrinsic;
use av_features::DescriberType;
use av_multiview::three_point_poses;
use av_numeric::random::Mt19937;
use av_robust::{ContrarioKernel, Kernel, acransac};
use av_sfmdata::Pose;
use nalgebra::{Matrix3x4, Vector2, Vector3};

use crate::bundle::{self, BundleOptions, refine_pose};

/// A pose is only taken if the inliers' weights add up to more than this.
const SUPPORT: f32 = 3.0;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Of the robust estimation.
    pub iterations: usize,
    /// The largest error of an inlier, in pixels. Infinite: chosen by the estimation.
    pub precision: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            iterations: 50_000,
            precision: f64::INFINITY,
        }
    }
}

/// What the image of a view shows of the reconstruction, index by index.
#[derive(Debug, Default)]
pub struct Correspondences {
    pub points: Vec<Vector3<f64>>,
    /// In pixels, as observed.
    pub observed: Vec<Vector2<f64>>,
    pub kinds: Vec<DescriberType>,
}

#[derive(Debug)]
pub struct Resection {
    pub pose: Pose,
    pub inliers: usize,
    /// The largest error of an inlier under the refined pose, in pixels.
    pub error_max: f64,
}

struct PoseKernel<'a> {
    intrinsic: &'a Intrinsic,
    points: &'a [Vector3<f64>],
    /// Where the ideal camera would have seen them, in pixels.
    undistorted: Vec<Vector2<f64>>,
    rays: Vec<Vector3<f64>>,
}

impl Kernel for PoseKernel<'_> {
    /// `[R | t]`, from the world to the camera.
    type Model = Matrix3x4<f64>;

    fn min_samples(&self) -> usize {
        3
    }

    fn max_models(&self) -> usize {
        4
    }

    fn len(&self) -> usize {
        self.points.len()
    }

    fn fit(&self, sample: &[usize], models: &mut Vec<Self::Model>) {
        let pick = |of: &[Vector3<f64>]| [of[sample[0]], of[sample[1]], of[sample[2]]];
        three_point_poses(pick(&self.rays), pick(self.points), models);
    }

    /// The distance in pixels, not its square.
    fn error(&self, index: usize, model: &Self::Model) -> f64 {
        let point = model * self.points[index].push(1.0);
        let error = (self.undistorted[index] - self.intrinsic.project_ideal(point)).norm();
        if error.is_nan() { f64::INFINITY } else { error }
    }

    fn unnormalize(&self, _model: &mut Self::Model) {}
}

impl ContrarioKernel for PoseKernel<'_> {
    fn log_alpha0(&self) -> f64 {
        (PI / f64::from(self.intrinsic.width * self.intrinsic.height)).log10()
    }

    fn error_dimension(&self) -> f64 {
        2.0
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

/// Finds the camera's pose by robust estimation from three points at a time, then refines it
/// on the inliers. `None` if no pose has enough of them.
pub fn resect(
    options: &Options,
    bundle: &BundleOptions,
    intrinsic: &Intrinsic,
    seen: &Correspondences,
    generator: &mut Mt19937,
) -> Result<Option<Resection>, bundle::Error> {
    let kernel = PoseKernel {
        intrinsic,
        points: &seen.points,
        undistorted: seen
            .observed
            .iter()
            .map(|&p| intrinsic.undistorted_pixel(p))
            .collect(),
        rays: seen
            .observed
            .iter()
            .map(|&p| intrinsic.back_project(p))
            .collect(),
    };
    let found = acransac(&kernel, generator, options.iterations, options.precision);
    let mut support = 0.0f32;
    for &i in &found.inliers {
        support += seen.kinds[i].support_weight();
    }
    let Some(model) = found.model else {
        return Ok(None);
    };
    if support <= SUPPORT {
        return Ok(None);
    }

    let rotation = model.fixed_view::<3, 3>(0, 0).into_owned();
    let pose = Pose {
        rotation,
        center: -rotation.transpose() * model.column(3),
    };
    let pick = |i: &usize| (seen.points[*i], seen.observed[*i]);
    let (points, observed): (Vec<_>, Vec<_>) = found.inliers.iter().map(pick).unzip();
    let Some(pose) = refine_pose(intrinsic, &pose, &points, &observed, bundle)? else {
        return Ok(None);
    };
    let error_max = points
        .iter()
        .zip(&observed)
        .map(|(&x, &p)| (p - intrinsic.project(pose.to_camera(x))).norm())
        .fold(0.0, f64::max);
    Ok(Some(Resection {
        pose,
        inliers: found.inliers.len(),
        error_max,
    }))
}

#[cfg(test)]
mod tests {
    use av_camera::{CameraModel, DistortionKind};
    use nalgebra::Rotation3;

    use super::*;

    fn camera() -> Intrinsic {
        let mut intrinsic = Intrinsic::new(
            CameraModel::Pinhole,
            Some(DistortionKind::RadialK3),
            None,
            4000,
            3000,
        );
        intrinsic.scale = Vector2::new(3000.0, 3000.0);
        intrinsic.distortion.as_mut().unwrap().params = vec![-0.05, 0.01, 0.0];
        intrinsic
    }

    #[test]
    fn a_pose_is_found_among_outliers() {
        let intrinsic = camera();
        let pose = Pose {
            rotation: Rotation3::from_euler_angles(0.1, -0.2, 0.05).into_inner(),
            center: Vector3::new(0.5, -0.3, -1.0),
        };
        let mut seen = Correspondences::default();
        for k in 0..100 {
            let k = f64::from(k);
            let point = Vector3::new(
                (0.7 * k).sin() * 2.0,
                (1.3 * k).cos() * 1.5,
                5.0 + (0.4 * k).sin(),
            );
            let mut observed = intrinsic.project(pose.to_camera(point));
            if k % 5.0 == 0.0 {
                observed = Vector2::new((37.0 * k) % 4000.0, (91.0 * k) % 3000.0);
            }
            seen.points.push(point);
            seen.observed.push(observed);
            seen.kinds.push(DescriberType::Sift);
        }
        let options = Options {
            iterations: 1024,
            ..Options::default()
        };
        let mut generator = Mt19937::new(1);
        let found = resect(
            &options,
            &BundleOptions::default(),
            &intrinsic,
            &seen,
            &mut generator,
        )
        .unwrap()
        .expect("finds the pose");
        assert!(found.inliers >= 78, "{}", found.inliers);
        assert!((found.pose.center - pose.center).norm() < 1e-6);
        assert!((found.pose.rotation - pose.rotation).norm() < 1e-6);
    }
}
