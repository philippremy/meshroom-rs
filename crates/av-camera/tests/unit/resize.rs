use super::*;
use crate::CameraModel;

fn camera(undistortion: bool) -> Intrinsic {
    let distortion = (!undistortion).then_some(DistortionKind::Brown);
    let kind = undistortion.then_some(UndistortionKind::RadialK3);
    let mut camera = Intrinsic::new(CameraModel::Pinhole, distortion, kind, 400, 300);
    camera.scale = Vector2::new(350.0, 420.0);
    camera.offset = Vector2::new(13.0, -7.0);
    if let Some(model) = &mut camera.distortion {
        model.params = vec![-0.1, 0.02, 0.0, 0.01, -0.03];
    }
    if let Some(model) = &mut camera.undistortion {
        model.params = vec![-0.1, 0.02, 0.0];
        model.offset = Vector2::new(4.0, 9.0);
    }
    camera
}

#[test]
fn a_turned_camera_sees_the_turned_pixels() {
    for undistortion in [false, true] {
        let camera = camera(undistortion);
        for orientation in 1..=8 {
            let mut upright = camera.clone();
            assert!(upright.reorient(orientation));
            let size = |c: &Intrinsic| Vector2::new(f64::from(c.width), f64::from(c.height));
            let place = |p: Vector2<f64>| {
                turned(orientation, p - size(&camera) * 0.5) + size(&upright) * 0.5
            };
            for p in [Vector2::new(10.0, 20.0), Vector2::new(333.0, 217.0)] {
                let expected = place(camera.undistorted_pixel(p));
                let found = upright.undistorted_pixel(place(p));
                assert!((found - expected).norm() < 1e-6, "{orientation}: {found}");
            }
        }
    }
}

#[test]
fn a_smaller_camera_sees_the_same() {
    for undistortion in [false, true] {
        let camera = camera(undistortion);
        // Also with pixels made square.
        for factor in [Vector2::new(0.5, 0.5), Vector2::new(0.6, 0.5)] {
            let size = ((400.0 * factor.x) as u32, (300.0 * factor.y) as u32);
            let mut small = camera.clone();
            small.rescale(factor, size);
            assert_eq!((small.width, small.height), size);
            for p in [Vector2::new(10.0, 20.0), Vector2::new(333.0, 217.0)] {
                let expected = camera.undistorted_pixel(p).component_mul(&factor);
                let found = small.undistorted_pixel(p.component_mul(&factor));
                assert!((found - expected).norm() < 1e-6, "{factor}: {found}");
            }
        }
    }
}
