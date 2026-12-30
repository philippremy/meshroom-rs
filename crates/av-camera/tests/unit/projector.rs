use super::*;
use crate::CameraModel;
use crate::distort::tests::{DISTORTIONS, UNDISTORTIONS, distortion, undistortion};

fn close(found: f64, expected: f64, what: &str) {
    assert!(
        (found - expected).abs() < 1e-5 * expected.abs().max(1.0),
        "{what}: {found}, and by differences {expected}"
    );
}

fn check_lift(
    camera: &Intrinsic,
    projector: &Projector,
    params: &[f64],
    pixel: Vector2<f64>,
    what: &str,
) {
    let (scale, offset) = (camera.scale, camera.offset);
    let found = projector.differentiate_lift(scale, offset, params, pixel);
    assert!(
        (found.ray - camera.back_project(pixel)).norm() < 1e-9,
        "{what}"
    );
    // The distortions are taken off to 1e-8 only, so by wide steps.
    let check = |derivative: Vector3<f64>, h: f64, at: &dyn Fn(f64) -> Vector3<f64>| {
        let expected = (at(h) - at(-h)) / (2.0 * h);
        // Close to where a distortion folds back, a step is not small.
        assert!(
            derivative.norm() * h > 2e-3
                || (derivative - expected).norm() < 1e-3 * expected.norm().max(1e-4 / h),
            "{what}: {derivative:?}, and by differences {expected:?}"
        );
    };
    for axis in 0..2 {
        check(found.by_scale[axis], 1.0, &|h| {
            let mut moved = scale;
            moved[axis] += h;
            projector.lift(moved, offset, params, pixel)
        });
        check(found.by_offset[axis], 1.0, &|h| {
            let mut moved = offset;
            moved[axis] += h;
            projector.lift(scale, moved, params, pixel)
        });
    }
    for i in 0..params.len() {
        check(found.by_distortion[i], 1e-3, &|h| {
            let mut moved = params.to_vec();
            moved[i] += h;
            projector.lift(scale, offset, &moved, pixel)
        });
    }
}

#[test]
fn projection_is_the_cameras_and_its_derivatives_are_its_own() {
    let mut cameras = 0;
    for model in [
        CameraModel::Pinhole,
        CameraModel::Equidistant,
        CameraModel::Equirectangular,
    ] {
        for kind in std::iter::once(None).chain(DISTORTIONS.map(Some)) {
            let mut camera = Intrinsic::new(model, kind, None, 4000, 3000);
            camera.scale = Vector2::new(1700.0, 1650.0);
            camera.offset = Vector2::new(11.0, -4.0);
            if let Some(d) = &mut camera.distortion {
                *d = distortion(d.kind);
            }
            cameras += 1;
            let projector = Projector::new(&camera);
            let params = camera.distortion.clone().map_or(vec![], |d| d.params);
            let mut points = vec![[0.4, -0.3, 2.0], [-1.0, 0.8, 1.5], [1e-7, 2e-7, 3.0]];
            if model != CameraModel::Pinhole {
                points.extend([[1.0, 0.7, -0.4], [-0.6, -2.0, 0.1]]);
            }
            if model != CameraModel::Equirectangular {
                points.push([0.0, 0.0, 5.0]);
            }
            for point in points.into_iter().map(Vector3::from) {
                let what = format!("{model:?} {kind:?} at {point:?}");
                let seen = projector.differentiate(camera.scale, camera.offset, &params, point);
                let value = projector.project(camera.scale, camera.offset, &params, point);
                assert!((seen.pixel - value).norm() < 1e-9, "{what}");
                assert!((camera.project(point) - value).norm() < 1e-8, "{what}");

                let difference =
                    |h: f64, at: &dyn Fn(f64) -> Vector2<f64>| (at(h) - at(-h)) / (2.0 * h);
                for axis in 0..2 {
                    let found = difference(1e-3, &|h| {
                        let mut scale = camera.scale;
                        scale[axis] += h;
                        projector.project(scale, camera.offset, &params, point)
                    });
                    for row in 0..2 {
                        close(
                            seen.by_scale[(row, axis)],
                            found[row],
                            &format!("{what}, scale"),
                        );
                    }
                }
                for axis in 0..3 {
                    let found = difference(1e-6, &|h| {
                        let mut moved = point;
                        moved[axis] += h;
                        projector.project(camera.scale, camera.offset, &params, moved)
                    });
                    for row in 0..2 {
                        close(
                            seen.by_point[(row, axis)],
                            found[row],
                            &format!("{what}, point"),
                        );
                    }
                }
                // By the axis, what the distortions are taken off to is too coarse.
                if point.xy().norm() > 1e-3 {
                    check_lift(&camera, &projector, &params, seen.pixel, &what);
                }
                for i in 0..params.len() {
                    let found = difference(1e-6, &|h| {
                        let mut moved = params.clone();
                        moved[i] += h;
                        projector.project(camera.scale, camera.offset, &moved, point)
                    });
                    for row in 0..2 {
                        close(
                            seen.by_distortion[i][row],
                            found[row],
                            &format!("{what}, k{i}"),
                        );
                    }
                }
            }
        }
    }
    assert_eq!(cameras, 21);
}

#[test]
fn derivatives_are_finite_where_the_image_tears() {
    for (model, point) in [
        (CameraModel::Equidistant, Vector3::new(0.0, 0.0, -1.0)),
        (CameraModel::Equirectangular, Vector3::new(0.0, 1.0, 0.0)),
    ] {
        let camera = Intrinsic::new(model, None, None, 4000, 3000);
        let seen = Projector::new(&camera).differentiate(camera.scale, camera.offset, &[], point);
        assert!(
            seen.by_point
                .iter()
                .chain(&seen.pixel)
                .all(|v| v.is_finite()),
            "{model:?}"
        );
    }
}

#[test]
fn the_undistortion_derivative_in_pixels_is_that_of_undistort() {
    for kind in UNDISTORTIONS {
        let model = undistortion(kind);
        for p in [[100.0, 200.0], [2000.0, 1500.0], [3900.0, 2800.0]].map(Vector2::from) {
            let found = model.undistort_derivative(p);
            for axis in 0..2 {
                let mut step = Vector2::zeros();
                step[axis] = 1e-2;
                let expected = (model.undistort(p + step) - model.undistort(p - step)) / 2e-2;
                for row in 0..2 {
                    close(
                        found[(row, axis)],
                        expected[row],
                        &format!("{kind:?} at {p}"),
                    );
                }
            }
        }
    }
}
