use super::*;
use av_camera::{CameraModel, Distortion, DistortionKind};

fn camera(distortion: Option<f64>) -> Intrinsic {
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 200, 100);
    camera.scale = Vector2::new(150.0, 150.0);
    camera.offset = Vector2::new(3.0, -2.0);
    camera.distortion = distortion.map(|k| {
        let mut distortion = Distortion::new(DistortionKind::RadialK1);
        distortion.params[0] = k;
        distortion
    });
    camera
}

#[test]
fn an_undistorted_photo_gets_the_picture_as_it_is() {
    let camera = camera(None);
    let frame = Frame::new(&camera, Pose::default()).unwrap();
    assert_eq!((frame.width, frame.height), (200, 100));
    let pixels = (0..200 * 100).map(|k| [(k % 251) as u8; 3]).collect();
    let picture = RgbImage {
        width: 200,
        height: 100,
        pixels,
    };
    let coverage = frame.to_photo(&camera, &picture);
    for (value, pixel) in coverage.values.iter().zip(&picture.pixels) {
        assert!((value * 255.0 - f32::from(pixel[0])).abs() < 1e-3);
    }
}

#[test]
fn a_distorted_photo_gets_a_point_where_the_camera_sees_it() {
    for k in [-0.2, 0.2] {
        let camera = camera(Some(k));
        let frame = Frame::new(&camera, Pose::default()).unwrap();
        // Towards a corner, where the distortion is large.
        let point = Vector3::new(0.45, 0.2, 1.0);
        let rendered = point.xy() * frame.focal + frame.center;
        let (x, y) = (rendered.x.round() as usize, rendered.y.round() as usize);
        let mut pixels = vec![[0; 3]; frame.width * frame.height];
        pixels[y * frame.width + x] = [255; 3];
        let picture = RgbImage {
            width: frame.width,
            height: frame.height,
            pixels,
        };
        let values = frame.to_photo(&camera, &picture).values;
        let best = (0..values.len())
            .max_by(|&a, &b| values[a].total_cmp(&values[b]))
            .unwrap();
        let seen = camera.project(point);
        let found = Vector2::new((best % 200) as f64, (best / 200) as f64);
        assert!((found - seen).norm() < 1.5, "{k}: {found} {seen}");
    }
}

#[test]
fn points_have_the_same_size_however_far() {
    let camera = camera(None);
    let count = |z: f64| {
        let points = [Vector3::new(0.0, 0.0, z)].into_iter();
        let drawn = draw_points(&camera, &Pose::default(), points, 0.04);
        drawn.values.iter().filter(|&&v| v > 0.0).count()
    };
    assert_eq!((count(1.0), count(9.0), count(-1.0)), (36, 36, 0));
}
