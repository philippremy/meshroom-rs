//! Computes Meshroom's template for an object photographed from two sides, through its engine,
//! from photographs of an object that is made up, and compares the cameras and the mesh with it.
//! The object lies on a table, and is turned over on it for the second half of the photographs.
//!
//! Takes minutes and a GPU, so it is only run when asked for:
//! `cargo test --release -p alicevision --test two_sides -- --ignored --nocapture`. Needs the
//! port built with the same profile, with its links.

mod common;

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};

use av_sfm::similarity;
use common::{ONE, add_images, compute, noise, open, prepare, save_photo};
use meshroom_core::registry;
use nalgebra::{Matrix3, Rotation3, Vector3};
use rayon::prelude::*;

const SIZE: (usize, usize) = (900, 600);
const FOCAL_MM: f64 = 50.0;
const DISTANCE: f64 = 4.5;
const NAME: &str = "test-two-sides";

/// How far the object's surface is from its middle: an uneven pebble.
fn radius(direction: &Vector3<f64>) -> f64 {
    let d = direction;
    let round = (d.x.powi(2) + (d.y / 0.75).powi(2) + (d.z / 0.85).powi(2)).sqrt();
    (1.0 + 0.3 * (noise(d * 2.5, 1) - 0.5)) / round
}

/// How far a point is above the surface, along the line to the middle.
fn height(point: &Vector3<f64>) -> f64 {
    let far = point.norm();
    far - radius(&(point / far))
}

/// A color between 0 and 1, spotted finely enough to have features.
fn spots(point: &Vector3<f64>, seed: u64) -> [f64; 3] {
    let gray: f64 = [(7.0, 0.5), (22.0, 0.6), (50.0, 0.5)]
        .iter()
        .enumerate()
        .map(|(k, &(scale, contrast))| (noise(point * scale, seed + k as u64) - 0.5) * contrast)
        .sum();
    [10, 11, 12].map(|k| {
        let tint = 0.3 * (noise(point * 3.0, seed + k) - 0.5);
        (0.5 + gray + tint).clamp(0.02, 0.98)
    })
}

/// The turn from the object to the room.
fn sides() -> [Matrix3<f64>; 2] {
    let over = Rotation3::from_euler_angles(PI, 0.7, 0.0).into_inner();
    [Matrix3::identity(), over]
}

/// Where the table is when the object lies on it so; up is +Y.
fn table(turn: &Matrix3<f64>) -> f64 {
    directions(20_000)
        .map(|d| (turn * d * radius(&d)).y)
        .fold(f64::INFINITY, f64::min)
}

/// Directions spread evenly.
fn directions(count: usize) -> impl Iterator<Item = Vector3<f64>> {
    (0..count).map(move |k| {
        let y = 1.0 - (2 * k + 1) as f64 / count as f64;
        let turn = k as f64 * PI * (3.0 - 5f64.sqrt());
        let around = (1.0 - y * y).sqrt();
        Vector3::new(around * turn.cos(), y, around * turn.sin())
    })
}

/// Where the cameras are in the room, all of which look at the object's middle.
fn cameras() -> Vec<Vector3<f64>> {
    let ring = |count: u32, degrees: f64| {
        (0..count).map(move |k| {
            let around = f64::from(k) * TAU / f64::from(count);
            let up = degrees.to_radians();
            let level = Vector3::new(around.cos(), 0.0, around.sin()) * up.cos();
            (level + Vector3::y() * up.sin()) * DISTANCE
        })
    };
    ring(14, 14.0).chain(ring(9, 48.0)).collect()
}

/// Photographs one side and writes a mask for each photograph.
fn photograph(work: &Path, side: usize, turn: &Matrix3<f64>) -> Vec<PathBuf> {
    let table = table(turn);
    let (width, height_px) = SIZE;
    let focal = FOCAL_MM / 36.0 * width as f64;
    let take = |(number, center): (usize, Vector3<f64>)| {
        let forward = -center.normalize();
        let right = forward.cross(&Vector3::y()).normalize();
        let down = forward.cross(&right);
        let pixels: Vec<([f64; 3], bool)> = (0..width * height_px)
            .into_par_iter()
            .map(|k| {
                let x = ((k % width) as f64 - width as f64 / 2.0) / focal;
                let y = ((k / width) as f64 - height_px as f64 / 2.0) / focal;
                let ray = (forward + right * x + down * y).normalize();
                // The object is within 1.4 of the middle.
                let nearest = -center.dot(&ray);
                let aside = (center + ray * nearest).norm();
                if aside < 1.4 {
                    let half = (1.4f64.powi(2) - aside.powi(2)).sqrt();
                    let mut far = nearest - half;
                    while far < nearest + half {
                        let point = turn.transpose() * (center + ray * far);
                        let above = height(&point);
                        if above < 5e-4 {
                            return (spots(&point, 100), true);
                        }
                        far += 0.6 * above;
                    }
                }
                let far = (table - center.y) / ray.y;
                if far > 0.0 && far < 12.0 {
                    return (spots(&(center + ray * far), 200), false);
                }
                ([0.5; 3], false)
            })
            .collect();
        let stem = format!("side{side}_{number:02}");
        let bytes: Vec<u8> = pixels
            .iter()
            .flat_map(|p| p.0.map(|v| (v * 255.0).round() as u8))
            .collect();
        let path = work.join("images").join(format!("{stem}.jpg"));
        save_photo(&path, &bytes, SIZE, FOCAL_MM, (1, 100));
        let mask: Vec<u8> = pixels.iter().map(|p| if p.1 { 255 } else { 0 }).collect();
        image::GrayImage::from_raw(width as u32, height_px as u32, mask)
            .unwrap()
            .save(work.join("masks").join(format!("{stem}.png")))
            .unwrap();
        path
    };
    cameras().into_iter().enumerate().map(take).collect()
}

/// The template with the photographs, and masks in place of the segmentation, which needs
/// networks to download. All images are matched with each other, which needs no vocabulary tree.
fn compute_template(work: &Path, images: &[Vec<PathBuf>]) -> HashMap<String, PathBuf> {
    let (mut project, context) = open(NAME, "photogrammetryObjectTwoSides.mgt");
    let masks = work.join("masks").to_str().unwrap().to_owned();
    for (side, images) in images.iter().enumerate() {
        let camera_init = format!("CameraInit_{}", side + 3);
        add_images(&mut project, &context, NAME, &camera_init, images);
        let segmentation = format!("ImageSegmentationSam3_{}", side + 1);
        project.remove_node(registry(), &segmentation).unwrap();
        let masked = format!("FeatureExtraction_{}", side + 7);
        let output = format!("{camera_init}.output");
        project
            .connect(registry(), &output, &masked, "input")
            .unwrap();
    }
    let masked = ["FeatureExtraction_7", "FeatureExtraction_8"];
    for node in masked {
        let mut set = |path, value: &str| project.set(registry(), node, path, value.into());
        set("masksFolder", &masks).unwrap();
        set("maskExtension", "png").unwrap();
    }
    for node in [
        "ImageMatching_5",
        "ImageMatching_6",
        "ImageMatching_7",
        "ImageMatching_8",
        "ImageMatchingMultiSfM_2",
    ] {
        project
            .set(registry(), node, "method", "Exhaustive".into())
            .unwrap();
    }
    compute(NAME, &project, &context)
}

fn with_extension(folder: &Path, extension: &str) -> PathBuf {
    let mut files = std::fs::read_dir(folder).unwrap().flatten();
    let found = files.find(|f| f.path().extension().is_some_and(|e| e == extension));
    found.expect("the node's output").path()
}

#[test]
#[ignore = "takes minutes and a GPU"]
fn the_template_makes_the_object() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let work = prepare(NAME);
    std::fs::create_dir_all(work.join("masks")).unwrap();
    let images: Vec<_> = sides()
        .iter()
        .enumerate()
        .map(|(side, turn)| photograph(&work, side, turn))
        .collect();
    let folders = compute_template(&work, &images);
    compare(&folders);
}

fn compare(folders: &HashMap<String, PathBuf>) {
    // The cameras, as the object sees them.
    let sfm = av_sfmdata::load(&with_extension(&folders["SfMColorizing_2"], "usda")).unwrap();
    let rooms = cameras();
    let mut found = Vec::new();
    let mut truth = Vec::new();
    let mut side_of = HashMap::new();
    for (id, view) in &sfm.views {
        let stem = Path::new(&view.image.path).file_stem().unwrap();
        let (side, number) = stem.to_str().unwrap()[4..].split_once('_').unwrap();
        let (side, number): (usize, usize) = (side.parse().unwrap(), number.parse().unwrap());
        side_of.insert(*id, side);
        let Some((_, pose)) = sfm.camera(view) else {
            println!("{stem:?} has no camera");
            continue;
        };
        found.push(pose.center);
        truth.push(sides()[side].transpose() * rooms[number]);
    }
    let to_object = similarity::fit(&found, &truth, true).unwrap();
    let worst = (found.iter().zip(&truth))
        .map(|(f, t)| (to_object.apply(*f) - t).norm())
        .fold(0.0, f64::max);
    // The last triangulation makes the points of each side again, without the matches between
    // them: only the merged scene has some that both see.
    let merged = av_sfmdata::load(&with_extension(&folders["SfMMerge_2"], "usda")).unwrap();
    let both = (merged.landmarks.values())
        .filter(|l| l.observations.keys().any(|v| side_of[v] == 0))
        .filter(|l| l.observations.keys().any(|v| side_of[v] == 1))
        .count();
    println!(
        "{} cameras of {}, at most {worst:.4} off at a distance of {DISTANCE}; {} landmarks, \
         {both} seen on both sides when merged; {} intrinsics",
        found.len(),
        sfm.views.len(),
        sfm.landmarks.len(),
        sfm.intrinsics.len(),
    );
    let part = |heights: &[f64], limit: f64| {
        heights.iter().filter(|h| h.abs() < limit).count() as f64 / heights.len() as f64
    };
    let heights: Vec<f64> = (sfm.landmarks.values())
        .map(|l| height(&to_object.apply(l.position)))
        .collect();
    let landmarks = part(&heights, 0.01);
    println!("landmarks within 0.01 of the surface: {landmarks:.3}");

    let mesh = with_extension(&folders["MeshFiltering_1"], "obj");
    let vertices: Vec<Vector3<f64>> = (std::fs::read_to_string(mesh).unwrap().lines())
        .filter_map(|line| line.strip_prefix("v "))
        .map(|line| {
            let mut numbers = line.split_whitespace().map(|n| n.parse().unwrap());
            let [x, y, z] = std::array::from_fn(|_| numbers.next().unwrap());
            // Meshes are written with Y up, scenes have it down.
            to_object.apply(Vector3::new(x, -y, -z))
        })
        .collect();
    let heights: Vec<f64> = vertices.iter().map(height).collect();
    let near = part(&heights, 0.02);
    let sampled: Vec<_> = directions(2000).map(|d| d * radius(&d)).collect();
    let covered = (sampled.par_iter())
        .filter(|p| vertices.iter().any(|v| (v - *p).norm() < 0.06))
        .count() as f64
        / sampled.len() as f64;
    println!(
        "{} vertices, {near:.3} of them within 0.02 of the surface, {covered:.3} of which they cover",
        vertices.len()
    );
    let textures = std::fs::read_dir(&folders["Texturing_1"]).unwrap().count();
    assert!(textures > 1);

    assert_eq!(found.len(), 2 * rooms.len());
    assert!(worst < 0.03 && both > 100 && landmarks > 0.9);
    assert!(near > 0.95 && covered > 0.98);
}
