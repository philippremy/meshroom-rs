use super::*;
use av_camera::DistortionKind;

fn pinhole_with_distortion() -> Intrinsic {
    let mut camera = Intrinsic::new(
        CameraModel::Pinhole,
        Some(DistortionKind::RadialK3),
        None,
        400,
        300,
    );
    camera.scale = Vector2::new(350.0, 352.0);
    camera.offset = Vector2::new(3.0, -2.0);
    if let Some(distortion) = &mut camera.distortion {
        distortion.params = vec![-0.05, 0.01, 0.0];
    }
    camera
}

#[test]
fn a_pinhole_keeps_its_focal_length_and_offset_but_not_its_distortion() {
    let mut sfm = SfmData::default();
    sfm.intrinsics.insert(7, pinhole_with_distortion());
    let new = to_pinhole(&mut sfm, 1.0, 0.5);
    let camera = &new[&7];
    assert_eq!((camera.width, camera.height), (200, 150));
    assert_eq!(camera.scale, Vector2::new(175.0, 176.0));
    assert_eq!(camera.offset, Vector2::new(1.5, -1.0));
    assert!(camera.distortion.is_none());
}

#[test]
fn a_pixel_goes_to_where_the_ideal_camera_sees_the_same_ray() {
    let old = pinhole_with_distortion();
    let mut sfm = SfmData::default();
    sfm.intrinsics.insert(0, old.clone());
    let new = &to_pinhole(&mut sfm, 1.0, 1.0)[&0];
    // The principal point is the same pixel in both.
    let centre = old.principal_point();
    let there = moved(&old, new, centre).unwrap();
    assert!((there - centre).norm() < 1e-9);
    // A pixel away from it goes to where the distortion left out would put it.
    let pixel = Vector2::new(350.0, 40.0);
    let there = moved(&old, new, pixel).unwrap();
    assert!((there - old.undistorted_pixel(pixel)).norm() < 1e-6);
    assert!((there - pixel).norm() > 0.1);
}

#[test]
fn a_camera_that_is_not_a_pinhole_gets_the_virtual_field_of_view() {
    let mut sfm = SfmData::default();
    sfm.intrinsics.insert(
        1,
        Intrinsic::new(CameraModel::Equidistant, None, None, 1000, 800),
    );
    let new = &to_pinhole(&mut sfm, 90f64.to_radians(), 1.0)[&1];
    assert!((new.scale.x - 500.0).abs() < 1e-9);
    assert_eq!(new.offset, Vector2::zeros());
}

#[test]
fn the_equirectangular_camera_is_twice_as_wide_as_high() {
    let mut sfm = SfmData::default();
    sfm.intrinsics.insert(
        2,
        Intrinsic::new(CameraModel::Pinhole, None, None, 640, 480),
    );
    let new = &to_equirectangular(&sfm)[&2];
    assert_eq!((new.width, new.height), (960, 480));
    assert!((new.scale.x - 480.0 / std::f64::consts::PI).abs() < 1e-12);
}
