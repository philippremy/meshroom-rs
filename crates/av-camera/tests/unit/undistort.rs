use super::*;
use crate::CameraModel;

#[test]
fn removing_inverts_adding() {
    let radial = |k: [f64; 3], p: Vector2<f64>| {
        let r2 = p.norm_squared();
        p * (1.0 + r2 * (k[0] + r2 * (k[1] + r2 * k[2])))
    };
    let mut distortion = Distortion::new(DistortionKind::RadialK3);
    distortion.params = vec![-0.1, 0.02, -0.003];
    for p in [
        Vector2::new(0.3, -0.2),
        Vector2::new(-0.5, 0.4),
        Vector2::zeros(),
    ] {
        let distorted = radial([-0.1, 0.02, -0.003], p);
        assert!((distortion.remove(distorted) - p).norm() < 1e-6);
    }

    let mut brown = Distortion::new(DistortionKind::Brown);
    brown.params = vec![-0.1, 0.02, -0.003, 0.001, -0.002];
    let p = Vector2::new(0.3, -0.2);
    let undistorted = brown.remove(p);
    let (x, y) = (undistorted.x, undistorted.y);
    let r2 = x * x + y * y;
    let radial = -0.1 * r2 + 0.02 * r2 * r2 - 0.003 * r2 * r2 * r2;
    let back = Vector2::new(
        x + x * radial - 0.002 * (r2 + 2.0 * x * x) + 0.002 * x * y,
        y + y * radial + 0.001 * (r2 + 2.0 * y * y) - 0.004 * x * y,
    );
    assert!((back - p).norm() < 1e-8);
}

#[test]
fn a_camera_without_distortion_leaves_pixels_alone() {
    let mut camera = Intrinsic::new(
        CameraModel::Pinhole,
        Some(DistortionKind::RadialK3),
        Some(UndistortionKind::Anamorphic4),
        640,
        480,
    );
    camera.scale = Vector2::new(500.0, 500.0);
    let p = Vector2::new(12.5, 400.25);
    assert!((camera.undistorted_pixel(p) - p).norm() < 1e-9);
}
