use super::*;
use av_camera::{CameraModel, FisheyeCircle, rotation_exp};

const PANORAMA: (usize, usize) = (1000, 500);

fn pinhole() -> Intrinsic {
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 600, 400);
    camera.scale = Vector2::new(500.0, 500.0);
    camera
}

fn fisheye() -> Intrinsic {
    let mut camera = Intrinsic::new(CameraModel::Equidistant, None, None, 600, 600);
    camera.scale = Vector2::new(180.0, 180.0);
    camera.projection = Projection::Equidistant(FisheyeCircle {
        center: Vector2::new(300.0, 300.0),
        radius: 280.0,
    });
    camera
}

fn turned(yaw: f64, pitch: f64, roll: f64) -> Matrix3<f64> {
    (rotation_exp(&(Vector3::y() * yaw))
        * rotation_exp(&(Vector3::x() * pitch))
        * rotation_exp(&(Vector3::z() * roll)))
    .transpose()
}

#[test]
fn a_direction_is_shown_where_it_came_from() {
    for (x, y) in [(0.0, 250.0), (999.0, 10.0), (500.0, 499.0), (350.5, 150.25)] {
        let back = position(&direction(x, y, PANORAMA), PANORAMA);
        assert!((back - Vector2::new(x, y)).norm() < 1e-6, "{back}");
    }
    assert!((direction(500.0, 250.0, PANORAMA) - Vector3::z()).norm() < 1e-12);
}

#[test]
fn regions_hold_all_of_the_image_and_no_more() {
    for camera in [pinhole(), fisheye()] {
        for (yaw, pitch, roll) in [
            (0.0, 0.0, 0.0),
            (3.1, 0.2, 0.4),
            (-2.0, 0.9, 1.0),
            (1.0, 1.5, 0.0),
            (2.5, -1.4, 0.7),
        ] {
            let viewer = Viewer::new(&camera, turned(yaw, pitch, roll), PANORAMA);
            let regions = viewer.regions();
            let whole = viewer.pixels(&viewer.whole());
            let mut covered = Raster::filled(PANORAMA.0, PANORAMA.1, false);
            for region in &regions {
                assert!(region.left >= 0 && region.left < 1000 && region.width <= 1000);
                let shown = viewer.shown(region);
                assert_eq!(shown, *region, "is as small as can be");
                for y in region.top..region.bottom() {
                    for x in region.left..region.right() {
                        let at = y as usize * 1000 + (x % 1000) as usize;
                        covered.values[at] = true;
                    }
                }
            }
            for (k, pixel) in whole.values.iter().enumerate() {
                assert!(pixel.is_none() || covered.values[k], "{yaw} {pitch}: {k}");
            }
            // One that crosses the border is not taken for one that goes round.
            if yaw == 3.1 && camera == pinhole() {
                assert!(regions.len() == 1 && regions[0].width < 300, "{regions:?}");
            }
        }
    }
}

#[test]
fn an_image_is_drawn_where_it_looks() {
    let camera = pinhole();
    // Its pixels tell where they are.
    let image = Raster::from_fn(600, 400, |x, y| [x as f32, y as f32, 7.0, 1.0]);
    let pyramid = Pyramid::new(image);
    let viewer = Viewer::new(&camera, turned(0.5, 0.1, 0.0), PANORAMA);
    let region = viewer.regions()[0];
    let drawn = viewer.draw(&pyramid, &region);
    let ahead = position(&(viewer.rotation.transpose() * Vector3::z()), PANORAMA);
    let at = |x: f64, y: f64| {
        let (x, y) = (x as i64 - region.left, y as i64 - region.top);
        (
            drawn.colors.at(x as usize, y as usize),
            drawn.weights.at(x as usize, y as usize),
        )
    };
    let ([x, y, b], weight) = at(ahead.x, ahead.y);
    assert!((x - 300.0).abs() < 4.0 && (y - 200.0).abs() < 4.0 && b == 7.0);
    assert!(weight > 0.97);
    let ([x, ..], weight) = at(ahead.x + 25.0, ahead.y);
    assert!((x - 379.0).abs() < 6.0 && weight < 0.8, "{x} {weight}");
    // Every pixel shows the image or nothing.
    for (color, weight) in drawn.colors.values.iter().zip(&drawn.weights.values) {
        assert_eq!(*weight < 0.0, *color == NOTHING);
    }
}

#[test]
fn the_width_follows_from_the_focal_length() {
    let camera = pinhole();
    // In the middle, a panorama of 2π focal lengths shows the image at its own size.
    let width = suitable_width([(&camera, turned(0.3, 0.0, 0.0))], 1.0).unwrap();
    assert!((3100..5200).contains(&width), "{width}");
    let more = suitable_width([(&camera, turned(0.3, 0.0, 0.0))], 0.0).unwrap();
    assert!(more < width, "{more}");
}
