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
