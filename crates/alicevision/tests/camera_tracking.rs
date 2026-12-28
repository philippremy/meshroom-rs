//! Computes Meshroom's template for camera tracking without a calibration, through its engine,
//! from a made-up film, and compares the cameras and the mesh with what was filmed: a wall with
//! a relief, in front of which a ball moves that a mask hides.
//!
//! Takes minutes and a GPU, so it is only run when asked for:
//! `cargo test --release -p alicevision --test camera_tracking -- --ignored --nocapture`. Needs
//! the port built with the same profile, with its links. The previews are only made if the
//! plugin for them is found (`MESHROOM_PLUGINS_PATH`), with Blender.

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use av_sfm::similarity;
use common::{ONE, add_images, compute, noise, open, prepare, save_photo};
use meshroom_core::registry;
use nalgebra::Vector3;
use rayon::prelude::*;

const SIZE: (usize, usize) = (900, 600);
const FOCAL_MM: f64 = 35.0;
const FRAMES: usize = 48;
const NAME: &str = "test-camera-tracking";

/// How far the wall comes forward; the cameras look along +Z.
fn wall(x: f64, y: f64) -> f64 {
    -0.9 * noise(Vector3::new(x, y, 0.0) * 1.1, 1) - 0.12 * noise(Vector3::new(x, y, 0.0) * 5.0, 2)
}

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

/// Where the camera is in a frame. It always looks at the same place.
fn center(frame: usize) -> Vector3<f64> {
    let t = frame as f64 / (FRAMES - 1) as f64;
    Vector3::new(
        -1.6 + 3.2 * t,
        0.4 * (4.0 * t).sin(),
        -4.0 + 0.5 * (3.0 * t).cos(),
    )
}

/// Films it, and writes the masks.
fn film(work: &Path) -> Vec<PathBuf> {
    let (width, height) = SIZE;
    let focal = FOCAL_MM / 36.0 * width as f64;
    let take = |frame: usize| {
        let eye = center(frame);
        let forward = -eye.normalize();
        let right = Vector3::y().cross(&forward).normalize();
        let down = forward.cross(&right);
        let ball = Vector3::new(1.2 - 0.05 * frame as f64, 0.3, -1.8);
        let pixels: Vec<([f64; 3], bool)> = (0..width * height)
            .into_par_iter()
            .map(|k| {
                let x = ((k % width) as f64 - width as f64 / 2.0) / focal;
                let y = ((k / width) as f64 - height as f64 / 2.0) / focal;
                let ray = (forward + right * x + down * y).normalize();
                let nearest = (ball - eye).dot(&ray);
                let inside = 0.3f64.powi(2) - (eye + ray * nearest - ball).norm_squared();
                if inside > 0.0 {
                    let hit = eye + ray * (nearest - inside.sqrt()) - ball;
                    return (spots(&hit, 200), false);
                }
                let mut far = 0.0;
                for _ in 0..400 {
                    let point = eye + ray * far;
                    let above = wall(point.x, point.y) - point.z;
                    if above < 5e-4 {
                        break;
                    }
                    far += 0.5 * above;
                }
                (spots(&(eye + ray * far), 100), true)
            })
            .collect();
        let stem = format!("film_{:04}", frame + 1);
        let bytes: Vec<u8> = (pixels.iter())
            .flat_map(|p| p.0.map(|v| (v * 255.0).round() as u8))
            .collect();
        let path = work.join("images").join(format!("{stem}.jpg"));
        save_photo(&path, &bytes, SIZE, FOCAL_MM, (1, 100));
        let mask: Vec<u8> = pixels.iter().map(|p| if p.1 { 255 } else { 0 }).collect();
        image::GrayImage::from_raw(width as u32, height as u32, mask)
            .unwrap()
            .save(work.join("masks").join(format!("{stem}.png")))
            .unwrap();
        path
    };
    (0..FRAMES).map(take).collect()
}

/// The template with the film, and its masks in place of the segmentation, which needs networks
/// to download. All images are matched with each other, which needs no vocabulary tree.
fn compute_template(work: &Path, images: &[PathBuf]) -> HashMap<String, PathBuf> {
    let (mut project, context) = open(NAME, "cameraTrackingWithoutCalibration.mgt");
    add_images(&mut project, &context, NAME, "CameraInit_1", images);
    let mut removed = vec!["ImageSegmentationSam3_1"];
    let preview = registry().get("ScenePreview").is_some();
    if !preview {
        println!("no previews: their plugin was not found");
        removed.push("ScenePreview_1");
    }
    for node in removed {
        project.remove_node(registry(), node).unwrap();
    }
    let masks = work.join("masks").to_str().unwrap().to_owned();
    let mut set = |node, path, value| project.set(registry(), node, path, value).unwrap();
    set("FeatureExtraction_1", "masksFolder", masks.clone().into());
    set("FeatureExtraction_1", "maskExtension", "png".into());
    set(
        "KeyframeSelection_1",
        "maskPaths",
        vec![masks.clone()].into(),
    );
    set(
        "KeyframeSelection_1",
        "selectionMethod.smartSelection.minNbOutFrames",
        10.into(),
    );
    if preview {
        set("ScenePreview_1", "masks", masks.into());
    }
    set("ImageMatchingMultiSfM_1", "method", "Exhaustive".into());
    compute(NAME, &project, &context)
}

fn files(folder: &Path, end: &str) -> Vec<PathBuf> {
    let all = std::fs::read_dir(folder).unwrap().flatten();
    all.map(|file| file.path())
        .filter(|path| path.to_string_lossy().ends_with(end))
        .collect()
}

#[test]
#[ignore = "takes minutes and a GPU"]
fn the_template_follows_the_camera() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let work = prepare(NAME);
    std::fs::create_dir_all(work.join("masks")).unwrap();
    let images = film(&work);
    let folders = compute_template(&work, &images);

    let keyframes = files(&folders["KeyframeSelection_1"], "yframes.sfm");
    let keyframes = av_sfmdata::load(&keyframes[0]).unwrap().views.len();
    let sfm = files(&folders["SfMColorizing_2"], "Data.usda");
    let sfm = av_sfmdata::load(&sfm[0]).unwrap();
    let mut found = Vec::new();
    let mut truth = Vec::new();
    for view in sfm.views.values() {
        let Some((_, pose)) = sfm.camera(view) else {
            println!("{} has no camera", view.image.path);
            continue;
        };
        let stem = Path::new(&view.image.path).file_stem().unwrap();
        let number: usize = stem.to_str().unwrap()[5..].parse().unwrap();
        found.push(pose.center);
        truth.push(center(number - 1));
    }
    let to_wall = similarity::fit(&found, &truth, true).unwrap();
    let worst = (found.iter().zip(&truth))
        .map(|(f, t)| (to_wall.apply(*f) - t).norm())
        .fold(0.0, f64::max);
    println!(
        "{keyframes} keyframes; {} cameras of {FRAMES}, at most {worst:.4} off at a distance of \
         4; {} landmarks",
        found.len(),
        sfm.landmarks.len()
    );

    let mesh = files(&folders["MeshDecimate_1"], ".obj");
    let mesh = av_mesh::Mesh::read(&mesh[0]).unwrap();
    let off: Vec<f64> = (mesh.points.iter())
        .map(|point| to_wall.apply(*point))
        // The border, and what is hardly seen, is rough.
        .filter(|p| p.x.abs() < 1.5 && p.y.abs() < 0.9)
        .map(|p| (p.z - wall(p.x, p.y)).abs())
        .collect();
    let near = off.iter().filter(|&&d| d < 0.04).count() as f64 / off.len() as f64;
    println!(
        "{} vertices in the middle, {near:.3} within 0.04 of the wall",
        off.len()
    );

    if let Some(folder) = folders.get("ScenePreview_1") {
        assert_eq!(files(folder, "_preview.jpg").len(), FRAMES);
    }
    assert_eq!(files(&folders["ExportImages_2"], ".exr").len(), FRAMES);
    assert!(!files(&folders["ExportDistortion_1"], ".nk").is_empty());
    assert_eq!(found.len(), FRAMES);
    assert!((5..FRAMES).contains(&keyframes) && worst < 0.03 && near > 0.9);
}
