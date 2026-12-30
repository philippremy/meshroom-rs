use super::*;

#[test]
fn the_command_line_is_valid() {
    command().debug_assert();
}

#[test]
fn focal_lengths_follow_the_size() {
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 4000, 3000);
    camera.scale.x = 3000.0;
    camera.scale.y = 3000.0;
    assert_eq!(focal(&camera, (504, 378)), 378.0);
    // Pixels twice as wide as high: the image was stretched to its true width.
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 1000, 1000);
    camera.scale.x = 500.0;
    camera.scale.y = 1000.0;
    assert_eq!(focal(&camera, (504, 252)), 252.0);
}
