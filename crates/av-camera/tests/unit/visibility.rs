use super::*;
use crate::{CameraModel, Distortion, DistortionKind, FisheyeCircle};

#[test]
fn what_is_behind_or_beyond_the_image_is_not_seen() {
    let mut camera = Intrinsic::new(
        CameraModel::Pinhole,
        Some(DistortionKind::RadialK3),
        None,
        200,
        100,
    );
    camera.scale = Vector2::new(100.0, 100.0);
    // Turns round at about 1.8, inside of which the image ends.
    camera.distortion = Some(Distortion {
        params: vec![-0.1, 0.0, 0.0],
        ..Distortion::new(DistortionKind::RadialK3)
    });
    let seen = |camera: &Intrinsic, x: f64, y: f64, z: f64| {
        Visibility::new(camera).project(&Vector3::new(x, y, z))
    };
    assert_eq!(
        seen(&camera, 0.0, 0.0, 2.0),
        Some(Vector2::new(100.0, 50.0))
    );
    assert_eq!(seen(&camera, 0.0, 0.0, -2.0), None);
    // This would land in the image again.
    let folded = camera.project(Vector3::new(2.9, 0.0, 1.0));
    assert!(folded.x < 200.0);
    assert_eq!(seen(&camera, 2.9, 0.0, 1.0), None);

    let mut fisheye = Intrinsic::new(CameraModel::Equidistant, None, None, 200, 100);
    fisheye.projection = Projection::Equidistant(FisheyeCircle {
        center: Vector2::new(100.0, 50.0),
        radius: 40.0,
    });
    fisheye.scale = Vector2::new(40.0, 40.0);
    assert!(seen(&fisheye, 0.5, 0.0, 1.0).is_some());
    assert_eq!(seen(&fisheye, 1.0, 0.0, -1.0), None);
}
