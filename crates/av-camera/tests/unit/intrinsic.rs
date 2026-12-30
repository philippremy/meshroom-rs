use super::*;

#[test]
fn focal_length_in_millimetres_round_trips() {
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 4032, 3024);
    camera.sensor_width = 4.89;
    camera.set_focal_length(4.1, 1.25, FocalAxis::Y);
    assert!((camera.focal_length() - 4.1).abs() < 1e-12);
    assert!((camera.pixel_aspect_ratio() - 1.25).abs() < 1e-12);
}

#[test]
fn unsupported_distortion_is_dropped() {
    let camera = Intrinsic::new(
        CameraModel::Equirectangular,
        Some(DistortionKind::Brown),
        Some(UndistortionKind::Radial4),
        100,
        50,
    );
    assert_eq!(camera.distortion, None);
    assert_eq!(camera.undistortion, None);
}
