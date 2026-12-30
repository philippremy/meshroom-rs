use super::*;
use crate::CameraModel;

pub(crate) fn distortion(kind: DistortionKind) -> Distortion {
    let mut distortion = Distortion::new(kind);
    distortion.params = match kind {
        DistortionKind::RadialK1 => vec![-0.1],
        DistortionKind::RadialK3 | DistortionKind::RadialK3Pt => vec![-0.1, 0.02, -0.003],
        DistortionKind::Brown => vec![-0.1, 0.02, -0.003, 0.001, -0.002],
        DistortionKind::Fisheye => vec![0.02, -0.01, 0.003, -0.001],
        DistortionKind::Fisheye1 => vec![0.8],
    };
    distortion
}

pub(crate) fn undistortion(kind: UndistortionKind) -> Undistortion {
    let mut undistortion = Undistortion::new(kind, 4000, 3000);
    undistortion.params = match kind {
        UndistortionKind::RadialK3 => vec![-0.1, 0.02, -0.003],
        UndistortionKind::Anamorphic4 => vec![
            0.03, -0.02, 0.01, 0.015, -0.008, 0.006, 0.004, -0.003, 0.002, 0.001, 0.2, 1.02, 0.98,
        ],
        UndistortionKind::Anamorphic4Fisheye => vec![
            0.03, -0.02, 0.01, 0.015, -0.008, 0.006, 0.004, -0.003, 0.002, 0.001, 0.2, 1.02, 0.98,
            1.5,
        ],
        UndistortionKind::ClassicLd => vec![0.05, 1.1, 0.01, -0.02, 0.004],
        UndistortionKind::Radial4 => {
            vec![0.05, 0.004, -0.003, -0.01, 0.002, 0.001, 0.3, 0.02]
        }
    };
    undistortion.offset = Vector2::new(12.0, -7.0);
    undistortion.set_pixel_aspect_ratio(1.3);
    undistortion
}

const POINTS: [[f64; 2]; 5] = [
    [0.3, -0.2],
    [-0.5, 0.4],
    [0.05, 0.6],
    [1e-12, 0.0],
    [0.0, 0.0],
];

pub(crate) const DISTORTIONS: [DistortionKind; 6] = [
    DistortionKind::RadialK1,
    DistortionKind::RadialK3,
    DistortionKind::RadialK3Pt,
    DistortionKind::Brown,
    DistortionKind::Fisheye,
    DistortionKind::Fisheye1,
];

#[test]
fn adding_is_taken_back_by_removing() {
    for kind in DISTORTIONS {
        let distortion = distortion(kind);
        for p in POINTS.map(Vector2::from) {
            let back = distortion.remove(distortion.add(p));
            // Removing is only as exact as its search.
            assert!((back - p).norm() < 1e-4, "{kind:?} at {p}: {back}");
        }
    }
}

pub(crate) const UNDISTORTIONS: [UndistortionKind; 5] = [
    UndistortionKind::RadialK3,
    UndistortionKind::Anamorphic4,
    UndistortionKind::ClassicLd,
    UndistortionKind::Radial4,
    UndistortionKind::Anamorphic4Fisheye,
];

#[test]
fn distorting_is_taken_back_by_undistorting() {
    for kind in UNDISTORTIONS {
        let undistortion = undistortion(kind);
        for p in [[100.0, 200.0], [2000.0, 1500.0], [3900.0, 2800.0]].map(Vector2::from) {
            let back = undistortion.undistort(undistortion.distort(p));
            assert!((back - p).norm() < 1e-4, "{kind:?} at {p}: {back}");
        }
    }
}

#[test]
fn the_undistortion_derivatives_are_those_of_the_model() {
    for kind in UNDISTORTIONS {
        let undistortion = undistortion(kind);
        for p in POINTS.map(Vector2::from) {
            let h = 1e-6;
            let column = |step: Vector2<f64>| {
                (undistortion.undistort_normalized(p + step)
                    - undistortion.undistort_normalized(p - step))
                    / (2.0 * h)
            };
            let numeric = Matrix2::from_columns(&[
                column(Vector2::new(h, 0.0)),
                column(Vector2::new(0.0, h)),
            ]);
            let found = undistortion.undistort_jacobian(p);
            assert!(
                (found - numeric).abs().max() < 1e-8,
                "{kind:?} at {p}: {found} and {numeric}"
            );
        }
    }
}

fn fisheye_step(focal: f64) -> Undistortion {
    let mut undistortion = Undistortion::new(UndistortionKind::Anamorphic4Fisheye, 1920, 1080);
    undistortion.params[13] = focal;
    undistortion
}

#[test]
fn a_very_long_fisheye_is_the_anamorphic_lens() {
    let plain = undistortion(UndistortionKind::Anamorphic4);
    let mut fisheye = undistortion(UndistortionKind::Anamorphic4Fisheye);
    fisheye.params[13] = 1e8;
    for p in [[100.0, 200.0], [2000.0, 1500.0], [3900.0, 2800.0]].map(Vector2::from) {
        assert!((fisheye.undistort(p) - plain.undistort(p)).norm() < 1e-6);
    }
}

#[test]
fn the_fisheye_step_is_that_from_an_angle_to_its_tangent() {
    let found = fisheye_step(1.0).undistort_normalized(Vector2::new(0.3, 0.4));
    let expected = Vector2::new(0.3, 0.4) * (0.5f64.tan() / 0.5);
    assert!((found - expected).norm() < 1e-12);
    // The same in every direction of the scene, on squeezed pixels too.
    let mut squeezed = fisheye_step(0.8);
    squeezed.set_pixel_aspect_ratio(2.0);
    let (center, _) = squeezed.frame();
    let right = squeezed.undistort(center + Vector2::new(300.0, 0.0)) - center;
    let down = squeezed.undistort(center + Vector2::new(0.0, 600.0)) - center;
    assert!(right.x > 303.0 && (right.x - down.y / 2.0).abs() < 1e-9);
}

#[test]
fn a_fisheye_has_no_place_for_what_is_beside_the_camera() {
    let nan = |p: Vector2<f64>| p.x.is_nan() && p.y.is_nan();
    assert!(nan(
        fisheye_step(0.5).undistort_normalized(Vector2::new(0.8, 0.0))
    ));
    for focal in [0.0, -1.0] {
        for p in [Vector2::new(0.3, 0.1), Vector2::zeros()] {
            let lens = fisheye_step(focal);
            assert!(nan(lens.undistort_normalized(p)) && nan(lens.distort_normalized(p)));
            assert!(lens.undistort_jacobian(p).iter().all(|v| v.is_nan()));
        }
    }
}

#[test]
fn the_residual_scaling_is_what_the_fisheye_step_magnifies() {
    let lens = fisheye_step(1.0);
    let (center, _) = lens.frame();
    let found = lens.residual_scaling(center + Vector2::new(0.5 * lens.diagonal, 0.0));
    let expected = Matrix2::new(1.25, 0.0, 0.0, 0.5 / 0.5f64.atan());
    assert!((found.unwrap() - expected).abs().max() < 1e-12);
    assert_eq!(lens.residual_scaling(center), Some(Matrix2::identity()));
    let plain = undistortion(UndistortionKind::Anamorphic4);
    assert_eq!(plain.residual_scaling(center), None);
}

#[test]
fn a_fisheye_measures_its_plane_in_radii_of_its_circle() {
    let mut camera = Intrinsic::new(CameraModel::Equidistant, None, None, 4000, 3000);
    camera.scale = Vector2::new(1700.0, 1700.0);
    let Projection::Equidistant(circle) = &mut camera.projection else {
        unreachable!()
    };
    circle.radius = 1200.0;
    // At half the field of view, a point falls on the circle.
    let half = 0.5 * camera.equidistant_field();
    let seen = camera.project(Vector3::new(half.sin(), 0.0, half.cos()));
    assert!(
        (seen - Vector2::new(3200.0, 1500.0)).norm() < 1e-9,
        "{seen}"
    );
}

#[test]
fn a_point_is_seen_along_the_ray_to_it() {
    for model in [
        CameraModel::Pinhole,
        CameraModel::Equidistant,
        CameraModel::Equirectangular,
    ] {
        let mut camera = Intrinsic::new(model, Some(DistortionKind::RadialK3), None, 4000, 3000);
        camera.scale = match model {
            CameraModel::Equirectangular => Vector2::new(4000.0 / 6.3, 3000.0 / 3.15),
            _ => Vector2::new(1700.0, 1700.0),
        };
        camera.offset = Vector2::new(11.0, -4.0);
        if let Some(distortion) = &mut camera.distortion {
            distortion.params = vec![-0.02, 0.003, -0.0002];
        }
        for point in [[0.4, -0.3, 2.0], [-1.0, 0.8, 3.0], [0.0, 0.0, 5.0]].map(Vector3::from) {
            let ray = camera.back_project(camera.project(point));
            assert!(
                (ray - point.normalize()).norm() < 1e-4,
                "{model:?} at {point}: {ray}"
            );
        }
    }
}
