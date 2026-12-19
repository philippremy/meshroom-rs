//! Projects points and back-projects pixels, a camera and a point to a line, for
//! `baseline/compare_projection.py`. `baseline/camera_project.cpp` is upstream's side and
//! describes the lines.

use std::io::BufRead;

use av_camera::{CameraModel, DistortionKind, Intrinsic, Projection, UndistortionKind};
use nalgebra::{Vector2, Vector3};

fn main() {
    for line in std::io::stdin().lock().lines() {
        let line = line.expect("readable input");
        let mut words = line.split_whitespace();
        let mut word = || words.next().expect("a full line");
        let model: CameraModel = word().parse().expect("a camera model");
        let distortion: Option<DistortionKind> = match word() {
            "none" => None,
            name => Some(name.parse().expect("a distortion")),
        };
        let undistortion: Option<UndistortionKind> = match word() {
            "none" => None,
            name => Some(name.parse().expect("an undistortion")),
        };
        let mut numbers = words.map(|w| w.parse::<f64>().expect("a number"));
        let mut next = || numbers.next().expect("a full line");
        let (width, height) = (next() as u32, next() as u32);
        let mut camera = Intrinsic::new(model, distortion, undistortion, width, height);
        camera.sensor_width = next();
        camera.sensor_height = next();
        camera.scale = Vector2::new(next(), next());
        camera.offset = Vector2::new(next(), next());
        let offset = Vector2::new(next(), next());
        let ratio = next();
        let desqueezed = next() != 0.0;
        let radius = next();
        if let Projection::Equidistant(circle) = &mut camera.projection {
            circle.radius = radius;
        }
        let mut list = || (0..next() as usize).map(|_| next()).collect::<Vec<f64>>();
        let (d, u) = (list(), list());
        if let Some(distortion) = &mut camera.distortion {
            distortion.params = d;
        }
        if let Some(undistortion) = &mut camera.undistortion {
            undistortion.params = u;
            undistortion.offset = offset;
            undistortion.set_pixel_aspect_ratio(ratio);
            undistortion.set_desqueezed(desqueezed);
        }
        let point = Vector3::new(next(), next(), next());
        let pixel = Vector2::new(next(), next());
        let seen = camera.project(point);
        let ray = camera.back_project(pixel);
        println!(
            "{:e} {:e} {:e} {:e} {:e}",
            seen.x, seen.y, ray.x, ray.y, ray.z
        );
    }
}
