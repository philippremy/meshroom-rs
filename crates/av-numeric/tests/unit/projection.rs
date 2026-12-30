use super::*;
use nalgebra::Rotation3;

#[test]
fn a_projection_splits_into_what_made_it() {
    let calibration = Matrix3::new(2000.0, 3.0, 1000.0, 0.0, 2100.0, 700.0, 0.0, 0.0, 1.0);
    let rotation = Rotation3::from_euler_angles(0.3, -1.1, 2.5).into_inner();
    let translation = Vector3::new(1.0, -2.0, 3.0);
    let mut pose = Matrix3x4::zeros();
    pose.fixed_columns_mut::<3>(0).copy_from(&rotation);
    pose.set_column(3, &translation);

    // The matrix is only defined up to scale.
    for scale in [1.0, 2.5, -0.5] {
        let found = decompose(&(calibration * pose * scale)).unwrap();
        assert!((found.calibration - calibration).abs().max() < 1e-9);
        assert!((found.rotation - rotation).abs().max() < 1e-12);
        assert!((found.translation - translation).abs().max() < 1e-9);
    }
}

#[test]
fn a_singular_projection_has_no_parts() {
    assert_eq!(decompose(&Matrix3x4::zeros()), None);
}

#[test]
fn decomposing_gives_the_parts_back() {
    let calibration = Matrix3::new(800.0, 0.0, 320.0, 0.0, 790.0, 240.0, 0.0, 0.0, 1.0);
    let rotation = *nalgebra::Rotation3::from_euler_angles(0.3, -0.2, 1.1).matrix();
    let center = Vector3::new(1.0, -2.0, 0.5);
    let mut extrinsic = Matrix3x4::zeros();
    extrinsic.fixed_view_mut::<3, 3>(0, 0).copy_from(&rotation);
    extrinsic.set_column(3, &-(rotation * center));
    // A projection matrix is the same camera at any scale.
    let (k, r, c) = decompose_by_rows(&(calibration * extrinsic * 2.5)).unwrap();
    assert!((k - calibration).norm() < 1e-9);
    assert!((r - rotation).norm() < 1e-12);
    assert!((c - center).norm() < 1e-12);
}
