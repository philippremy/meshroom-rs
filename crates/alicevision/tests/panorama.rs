//! Computes Meshroom's panorama templates, through its engine, from photographs of a world that
//! is made up, and compares the cameras and the panorama with that world.
//!
//! Takes minutes, so it is only run when asked for:
//! `cargo test --release -p alicevision --test panorama -- --ignored --nocapture`. Needs the
//! port built with the same profile, with its links.

mod common;

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::path::{Path, PathBuf};

use av_image::{ColorConfig, read_rgba_in, read_spec};
use av_panorama::warp::direction;
use av_sfmdata::SfmData;
use common::{ONE, add_images, compute, noise, open, prepare, save_photo};
use nalgebra::{Matrix3, Vector3};
use rayon::prelude::*;

/// The light from a direction.
fn world(direction: &Vector3<f64>) -> [f64; 3] {
    let d = direction.normalize();
    let detail = [(6.0, 1.2), (25.0, 1.6), (70.0, 1.6), (160.0, 1.0)];
    let light: f64 = detail
        .iter()
        .enumerate()
        .map(|(k, &(scale, height))| (noise(d * scale, k as u64) - 0.5) * height)
        .sum();
    let sun = 2.0 * (12.0 * (d.dot(&Vector3::new(0.5, -0.2, 0.8).normalize()) - 1.0)).exp();
    let light = 0.18 * (1.6 * light + sun).exp();
    [10, 11, 12].map(|seed| light * (0.7 + 0.6 * noise(d * 9.0, seed)))
}

struct Lens {
    focal_mm: f64,
    fisheye: bool,
    size: (usize, usize),
}

impl Lens {
    /// The direction a pixel shows, from the camera.
    fn ray(&self, x: usize, y: usize) -> Option<Vector3<f64>> {
        let (width, height) = self.size;
        let focal = self.focal_mm / 36.0 * width as f64;
        let x = (x as f64 - width as f64 / 2.0) / focal;
        let y = (y as f64 - height as f64 / 2.0) / focal;
        if !self.fisheye {
            return Some(Vector3::new(x, y, 1.0));
        }
        let angle = x.hypot(y);
        let part = if angle > 1e-9 {
            angle.sin() / angle
        } else {
            1.0
        };
        (angle < FRAC_PI_2).then(|| Vector3::new(x * part, y * part, angle.cos()))
    }
}

/// From the world to a camera that looks at a longitude and latitude.
fn turned(longitude: f64, latitude: f64) -> Matrix3<f64> {
    let forward = direction(longitude / TAU + 0.5, latitude / PI + 0.5, (1, 1));
    let right = Vector3::new(longitude.cos(), 0.0, -longitude.sin());
    let down = forward.cross(&right);
    Matrix3::from_rows(&[right.transpose(), down.transpose(), forward.transpose()])
}

/// Takes three photographs with each camera.
fn photograph(folder: &Path, lens: &Lens, cameras: &[Matrix3<f64>]) -> Vec<PathBuf> {
    let (width, height) = lens.size;
    let mut paths = Vec::new();
    for (number, rotation) in cameras.iter().enumerate() {
        let light: Vec<[f64; 3]> = (0..width * height)
            .into_par_iter()
            .map(|k| match lens.ray(k % width, k / width) {
                Some(ray) => world(&(rotation.transpose() * ray)),
                None => [0.0; 3],
            })
            .collect();
        for (bracket, denominator) in [400u32, 100, 25].into_iter().enumerate() {
            let exposure = 100.0 / f64::from(denominator);
            let bytes: Vec<u8> = light
                .iter()
                .flatten()
                .map(|&v| {
                    let v = (v * exposure).min(1.0);
                    let v = if v <= 0.003_130_8 {
                        12.92 * v
                    } else {
                        1.055 * v.powf(1.0 / 2.4) - 0.055
                    };
                    (v * 255.0).round() as u8
                })
                .collect();
            let path = folder.join(format!("img_{:03}.jpg", 3 * number + bracket));
            save_photo(&path, &bytes, lens.size, lens.focal_mm, (1, denominator));
            paths.push(path);
        }
    }
    paths
}

/// Computes a template and returns the folder of each node.
fn compute_template(name: &str, template: &str, images: &[PathBuf]) -> HashMap<String, PathBuf> {
    let (mut project, context) = open(name, template);
    add_images(&mut project, &context, name, "CameraInit_1", images);
    compute(name, &project, &context)
}

/// The turn from the world to the panorama, checked to be the same for all the cameras.
fn alignment(sfm: &SfmData, truth: &[Matrix3<f64>], tolerance: f64) -> Matrix3<f64> {
    let mut found: Option<Matrix3<f64>> = None;
    let mut worst = 0.0f64;
    let mut count = 0;
    for view in sfm.views.values() {
        let name = Path::new(&view.image.path).file_stem().unwrap();
        let name = name.to_str().unwrap();
        // The merged images are numbered as the cameras are.
        let number = name
            .strip_prefix("hdr_")
            .and_then(|n| n.parse::<usize>().ok());
        let Some((_, pose)) = sfm.camera(view) else {
            println!("{name} has no camera");
            continue;
        };
        let number = number.unwrap_or_else(|| panic!("which image is {name}?"));
        let turn = pose.rotation.transpose() * truth[number];
        let first = found.get_or_insert(turn);
        let cos = ((first.transpose() * turn).trace() - 1.0) / 2.0;
        worst = worst.max(cos.clamp(-1.0, 1.0).acos().to_degrees());
        count += 1;
    }
    println!("{count} cameras, turned at most {worst:.4} degrees from the first");
    assert_eq!(count, truth.len());
    assert!(worst < tolerance);
    found.unwrap()
}

/// Compares the panorama with the world, and returns the parts of the pixels whose brightness
/// is within 5 % and 25 %.
fn compare(panorama: &Path, turn: &Matrix3<f64>, latitude: f64) -> (f64, f64) {
    let spec = read_spec(panorama).unwrap();
    println!("{}: {}x{}", panorama.display(), spec.width, spec.height);
    let colors = ColorConfig::from_environment().unwrap();
    let image = read_rgba_in(panorama, "no_conversion", &colors).unwrap();
    let size = (image.width, image.height);
    assert_eq!(size.0 / 2, size.1);
    assert!(
        image.pixels.iter().all(|p| p[3] == 1.0),
        "there are holes in the panorama"
    );
    let mut ratios: Vec<f64> = (0..size.0 * size.1)
        .into_par_iter()
        .step_by(7)
        .filter_map(|k| {
            let d = turn.transpose() * direction((k % size.0) as f64, (k / size.0) as f64, size);
            (d.y.asin().abs() < latitude)
                .then(|| f64::from(image.pixels[k][1]).max(1e-9).ln() - world(&d)[1].ln())
        })
        .collect();
    ratios.sort_by(f64::total_cmp);
    let middle = ratios[ratios.len() / 2];
    let within = |part: f64| {
        let near = ratios.iter().filter(|&r| (r - middle).abs() < part).count();
        near as f64 / ratios.len() as f64
    };
    let found = (within(0.05), within(0.25));
    println!(
        "gain {:.3}, within 5 %: {:.3}, within 25 %: {:.3}",
        middle.exp(),
        found.0,
        found.1
    );
    found
}

#[test]
#[ignore = "takes minutes"]
fn the_template_makes_the_world() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let work = prepare("test-panorama");
    let lens = Lens {
        focal_mm: 28.0,
        fisheye: false,
        size: (1200, 800),
    };
    let cameras: Vec<Matrix3<f64>> = (0..16)
        .map(|k| {
            let latitude = if k < 8 { -16.0f64 } else { 16.0 };
            turned(f64::from(k % 8) * TAU / 8.0 + 0.1, latitude.to_radians())
        })
        .collect();
    let images = photograph(&work.join("images"), &lens, &cameras);
    let folders = compute_template("test-panorama", "panoramaHdr.mgt", &images);
    let sfm = av_sfmdata::load(&folders["PanoramaEstimation_1"].join("cameras.sfm")).unwrap();
    let turn = alignment(&sfm, &cameras, 0.1);
    let output = folders["PanoramaPostProcessing_1"].join("panorama.exr");
    let (near, close) = compare(&output, &turn, 30f64.to_radians());
    assert!(near > 0.8 && close > 0.98);
}

#[test]
#[ignore = "takes minutes"]
fn the_fisheye_template_makes_the_world() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let work = prepare("test-panorama-fisheye");
    let lens = Lens {
        focal_mm: 7.5,
        fisheye: true,
        size: (1500, 1000),
    };
    let cameras: Vec<Matrix3<f64>> = (0..6)
        .map(|k| turned(f64::from(k) * TAU / 6.0 + 0.1, 0.0))
        .collect();
    let images = photograph(&work.join("images"), &lens, &cameras);
    let folders = compute_template("test-panorama-fisheye", "panoramaFisheyeHdr.mgt", &images);
    let sfm = av_sfmdata::load(&folders["PanoramaEstimation_1"].join("cameras.sfm")).unwrap();
    let turn = alignment(&sfm, &cameras, 0.2);
    let output = folders["PanoramaPostProcessing_1"].join("panorama.exr");
    let (near, close) = compare(&output, &turn, 50f64.to_radians());
    assert!(near > 0.6 && close > 0.95);
}
