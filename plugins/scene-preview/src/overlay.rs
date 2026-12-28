//! Where a scene is in a photo, and drawing it there.

use std::path::Path;

use av_camera::{Intrinsic, Projection};
use av_image::RgbImage;
use av_sfmdata::Pose;
use nalgebra::{Vector2, Vector3};
use serde_json::{Value, json};

/// How much of each pixel something covers, from 0 to 1.
pub struct Coverage {
    pub width: usize,
    pub values: Vec<f32>,
}

/// What is rendered for a photo: a picture without distortion and with square pixels, with all
/// that the photo shows.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    focal: f64,
    /// The pixel straight ahead.
    center: Vector2<f64>,
    pose: Pose,
}

impl Frame {
    /// `None` for cameras that no flat picture can stand for.
    pub fn new(camera: &Intrinsic, pose: Pose) -> Option<Self> {
        if !matches!(camera.projection, Projection::Pinhole) {
            return None;
        }
        let (width, height) = (camera.width as usize, camera.height as usize);
        let scale = camera.calibration_matrix();
        let focal = scale[(0, 0)].max(scale[(1, 1)]);
        // The photo's border, in units of the focal length.
        let (right, bottom) = (width as f64 - 0.5, height as f64 - 0.5);
        let (mut least, mut most) = (Vector2::repeat(f64::MAX), Vector2::repeat(f64::MIN));
        for k in 0..=64 {
            let share = f64::from(k) / 64.0;
            let (x, y) = (share * (right + 0.5) - 0.5, share * (bottom + 0.5) - 0.5);
            for p in [(x, -0.5), (x, bottom), (-0.5, y), (right, y)] {
                let p = ahead(camera, Vector2::new(p.0, p.1));
                (least, most) = (least.inf(&p), most.sup(&p));
            }
        }
        let size = (most - least) * focal;
        // A distortion that goes astray near the corners must not ask for a giant picture.
        let limit = |size: f64, photo: usize| (size - 1e-6).ceil().clamp(1.0, 2.0 * photo as f64);
        let limited = Vector2::new(limit(size.x, width), limit(size.y, height));
        let whole = size.x <= limited.x && size.y <= limited.y;
        let center = if whole {
            -least * focal - Vector2::repeat(0.5)
        } else {
            limited / 2.0 - Vector2::repeat(0.5)
        };
        Some(Self {
            width: limited.x as usize,
            height: limited.y as usize,
            focal,
            center,
            pose,
        })
    }

    /// The camera as `render.py` takes it. `scene` is what it must not cut off.
    pub fn for_blender(&self, scene: &[Vector3<f64>], output: &Path) -> Value {
        let (width, height) = (self.width as f64, self.height as f64);
        // Blender's cameras look back along Z, with Y up.
        let turned = self.pose.rotation.transpose();
        let c = self.pose.center;
        let row = |k: usize| [turned[(k, 0)], -turned[(k, 1)], -turned[(k, 2)], c[k]];
        let farthest = (scene.iter())
            .map(|point| (point - c).norm_squared())
            .fold(0.0, f64::max)
            .sqrt();
        let far = if farthest > 0.0 { 1.01 * farthest } else { 1.0 };
        json!({
            "width": self.width,
            "height": self.height,
            "focal": self.focal,
            "shift": [
                (width / 2.0 - self.center.x - 0.5) / width,
                (self.center.y + 0.5 - height / 2.0) / width,
            ],
            "clip": [far * 1e-5, far],
            "matrix": [row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]],
            "output": output,
        })
    }

    /// Takes the rendered picture back to the photo.
    pub fn to_photo(&self, camera: &Intrinsic, rendered: &RgbImage) -> Coverage {
        let (width, height) = (camera.width as usize, camera.height as usize);
        let at = |x: f64, y: f64| {
            let inside = x >= 0.0 && y >= 0.0 && x < self.width as f64 && y < self.height as f64;
            if inside {
                f64::from(rendered.pixels[y as usize * self.width + x as usize][0]) / 255.0
            } else {
                0.0
            }
        };
        let values = (0..width * height)
            .map(|k| {
                let p = Vector2::new((k % width) as f64, (k / width) as f64);
                let q = ahead(camera, p) * self.focal + self.center;
                // An undistorted photo's pixels are the picture's own.
                let q = q.map(|v| {
                    if (v - v.round()).abs() < 1e-6 {
                        v.round()
                    } else {
                        v
                    }
                });
                let (x, y) = (q.x.floor(), q.y.floor());
                let (right, down) = (q.x - x, q.y - y);
                let above = at(x, y) * (1.0 - right) + at(x + 1.0, y) * right;
                let below = at(x, y + 1.0) * (1.0 - right) + at(x + 1.0, y + 1.0) * right;
                (above * (1.0 - down) + below * down) as f32
            })
            .collect();
        Coverage { width, values }
    }
}

/// The direction of a photo's pixel, where it meets the plane one unit ahead.
fn ahead(camera: &Intrinsic, pixel: Vector2<f64>) -> Vector2<f64> {
    camera.remove_distortion(camera.image_to_camera(pixel))
}

/// Points as squares whose side is `size` times the focal length, however far away.
pub fn draw_points(
    camera: &Intrinsic,
    pose: &Pose,
    points: impl Iterator<Item = Vector3<f64>>,
    size: f64,
) -> Coverage {
    let (width, height) = (camera.width as usize, camera.height as usize);
    let mut values = vec![0.0; width * height];
    let half = (size * camera.calibration_matrix()[(0, 0)] / 2.0).max(0.5);
    for point in points {
        let point = pose.to_camera(point);
        if point.z <= 0.0 && matches!(camera.projection, Projection::Pinhole) {
            continue;
        }
        let p = camera.project(point);
        let range = |center: f64, count: usize| {
            let first = (center - half).ceil().max(0.0);
            let end = (center + half).ceil().min(count as f64);
            first as usize..end.max(0.0) as usize
        };
        for y in range(p.y, height) {
            for x in range(p.x, width) {
                values[y * width + x] = 1.0;
            }
        }
    }
    Coverage { width, values }
}

/// Paints what is covered in a colour.
pub fn paint(photo: &mut RgbImage, coverage: &Coverage, color: [u8; 3]) {
    debug_assert_eq!(photo.width, coverage.width);
    for (pixel, &share) in photo.pixels.iter_mut().zip(&coverage.values) {
        for (value, color) in pixel.iter_mut().zip(color) {
            let mixed = f32::from(*value) * (1.0 - share) + f32::from(color) * share;
            *value = mixed.round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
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
}
