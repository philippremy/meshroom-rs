//! Computes Meshroom's templates for camera tracking, without and with a calibration, through its
//! engine, from a made-up film, and compares the cameras and the mesh with what was filmed: a wall
//! with a relief, in front of which a ball moves that a mask hides. With a calibration the film,
//! and pictures of a checkerboard, are taken through a lens that distorts. The templates for a camera
//! that only turns get a film of something far away.
//!
//! Takes minutes and a GPU, so it is only run when asked for:
//! `cargo test --release -p alicevision --test camera_tracking -- --ignored --nocapture`. Needs
//! the port built with the same profile, with its links. The previews are only made if the
//! plugin for them is found (`MESHROOM_PLUGINS_PATH`), with Blender. The template with depths needs
//! the plugin that estimates them and its model, whose folder `DA3_METRIC_MODEL_PATH` names.

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use av_camera::{Undistortion, UndistortionKind};
use av_sfm::similarity;
use common::{ONE, add_images, compute, noise, open, prepare, save_photo};
use meshroom_core::registry;
use nalgebra::{Matrix3, Rotation3, Vector2, Vector3};
use rayon::prelude::*;

const SIZE: (usize, usize) = (900, 600);
const FOCAL_MM: f64 = 35.0;
const FRAMES: usize = 48;
const NAME: &str = "test-camera-tracking";
const LENS_NAME: &str = "test-lens";
const NODAL_NAME: &str = "test-nodal-tracking";
const NODAL_FRAMES: usize = 24;

/// Names the folder of the model that estimates depths.
const DEPTH_MODEL: &str = "DA3_METRIC_MODEL_PATH";

/// A lens that bends lines by some 30 pixels at the corners.
fn lens() -> Undistortion {
    let mut lens = Undistortion::new(UndistortionKind::Anamorphic4, SIZE.0 as u32, SIZE.1 as u32);
    lens.params[..6].copy_from_slice(&[-0.10, -0.09, 0.01, -0.01, 0.01, 0.012]);
    lens
}

/// Where in the camera plane a pixel looks.
fn look(lens: Option<&Undistortion>, pixel: Vector2<f64>) -> Vector2<f64> {
    let pixel = lens.map_or(pixel, |lens| lens.undistort(pixel));
    let middle = Vector2::new(SIZE.0 as f64, SIZE.1 as f64) * 0.5;
    (pixel - middle) / (FOCAL_MM / 36.0 * SIZE.0 as f64)
}

/// Takes pictures of a checkerboard through a lens.
fn take_grids(work: &Path, lens: &Undistortion) -> Vec<PathBuf> {
    const SQUARES: Vector2<f64> = Vector2::new(18.0, 13.0);
    let places = [
        ([0.05, -0.05, 0.02], [0.0, 0.0, 16.0]),
        ([-0.35, 0.1, -0.05], [0.3, 0.2, 16.0]),
        ([0.1, 0.4, 0.05], [-0.3, 0.1, 15.0]),
        ([0.3, -0.3, 0.8], [0.1, 0.0, 15.0]),
    ];
    let take = |(number, (turn, position)): (usize, ([f64; 3], [f64; 3]))| {
        // From the camera to the board, whose plane is where the last coordinate is 0.
        let back = Rotation3::new(Vector3::from(turn)).inverse();
        let eye = back * -Vector3::from(position);
        let shade = |x: f64, y: f64| {
            let p = look(Some(lens), Vector2::new(x, y));
            let ray = back * Vector3::new(p.x, p.y, 1.0);
            let hit = (eye - ray * (eye.z / ray.z)).xy() + SQUARES * 0.5;
            let inside = hit.x >= 0.0 && hit.y >= 0.0 && hit.x < SQUARES.x && hit.y < SQUARES.y;
            let is_dark = inside && (hit.x as usize + hit.y as usize).is_multiple_of(2);
            if is_dark { 30.0 } else { 220.0 }
        };
        let pixels: Vec<u8> = (0..SIZE.0 * SIZE.1)
            .into_par_iter()
            .flat_map_iter(|k| {
                let (x, y) = ((k % SIZE.0) as f64, (k / SIZE.0) as f64);
                let part = |n: usize| (n as f64 + 0.5) / 4.0;
                let sum: f64 = (0..16)
                    .map(|n| shade(x + part(n % 4), y + part(n / 4)))
                    .sum();
                [(sum / 16.0).round() as u8; 3]
            })
            .collect();
        let path = work.join("grids").join(format!("grid_{number}.jpg"));
        save_photo(&path, &pixels, SIZE, FOCAL_MM, (1, 100));
        path
    };
    places.into_iter().enumerate().map(take).collect()
}

/// Checks that a scene has the lens.
fn has_lens(scene: &Path, lens: &Undistortion) {
    let sfm = av_sfmdata::load(scene).unwrap();
    assert_eq!(sfm.intrinsics.len(), 1);
    let found = sfm.intrinsics.values().next().unwrap();
    let found = found.undistortion.as_ref().unwrap();
    let (width, height) = (SIZE.0 as f64, SIZE.1 as f64);
    let worst = (0..=100)
        .map(|k| {
            let p = Vector2::new(
                (k % 11) as f64 / 10.0 * width,
                (k / 11) as f64 / 9.0 * height,
            );
            (found.undistort(p) - lens.undistort(p)).norm()
        })
        .fold(0.0, f64::max);
    println!(
        "the lens is at most {worst:.3} pixels off: {:?}",
        found.params
    );
    assert!(worst < 0.5);
}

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

/// Where to a camera that only turns looks from in a frame: its axes, in the world.
fn turn(frame: usize) -> Matrix3<f64> {
    let t = frame as f64 / (NODAL_FRAMES - 1) as f64;
    let pitch = 0.1 * (5.0 * t).sin();
    *(Rotation3::from_axis_angle(&Vector3::y_axis(), 1.5 * t)
        * Rotation3::from_axis_angle(&Vector3::x_axis(), pitch))
    .matrix()
}

/// Films directions with a camera that only turns, and a ball that a mask hides.
fn film_turning(work: &Path, lens: Option<&Undistortion>) -> Vec<PathBuf> {
    let (width, height) = SIZE;
    let take = |frame: usize| {
        let axes = turn(frame);
        let angle = 0.3 + 0.04 * frame as f64;
        let ball = Vector3::new(angle.sin(), 0.1, angle.cos()).normalize();
        let shade = |k: usize| {
            let p = look(lens, Vector2::new((k % width) as f64, (k / width) as f64));
            let ray = (axes * Vector3::new(p.x, p.y, 1.0)).normalize();
            let off = ray - ball;
            if off.norm() < 0.08 {
                (spots(&(off * 4.0), 200), false)
            } else {
                (spots(&(ray * 4.0), 100), true)
            }
        };
        let pixels: Vec<_> = (0..width * height).into_par_iter().map(shade).collect();
        save_frame(work, frame, &pixels)
    };
    (0..NODAL_FRAMES).map(take).collect()
}

/// Writes a frame, whose pixels each say whether they are to be used, and its mask.
fn save_frame(work: &Path, frame: usize, pixels: &[([f64; 3], bool)]) -> PathBuf {
    let stem = format!("film_{:04}", frame + 1);
    let bytes: Vec<u8> = (pixels.iter())
        .flat_map(|p| p.0.map(|v| (v * 255.0).round() as u8))
        .collect();
    let path = work.join("images").join(format!("{stem}.jpg"));
    save_photo(&path, &bytes, SIZE, FOCAL_MM, (1, 100));
    let mask: Vec<u8> = pixels.iter().map(|p| if p.1 { 255 } else { 0 }).collect();
    image::GrayImage::from_raw(SIZE.0 as u32, SIZE.1 as u32, mask)
        .unwrap()
        .save(work.join("masks").join(format!("{stem}.png")))
        .unwrap();
    path
}

/// Films it, and writes the masks.
fn film(work: &Path, lens: Option<&Undistortion>) -> Vec<PathBuf> {
    let (width, height) = SIZE;
    let take = |frame: usize| {
        let eye = center(frame);
        let forward = -eye.normalize();
        let right = Vector3::y().cross(&forward).normalize();
        let down = forward.cross(&right);
        let ball = Vector3::new(1.2 - 0.05 * frame as f64, 0.3, -1.8);
        let pixels: Vec<([f64; 3], bool)> = (0..width * height)
            .into_par_iter()
            .map(|k| {
                let p = look(lens, Vector2::new((k % width) as f64, (k / width) as f64));
                let ray = (forward + right * p.x + down * p.y).normalize();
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
        save_frame(work, frame, &pixels)
    };
    (0..FRAMES).map(take).collect()
}

/// The template with the film, and its masks in place of the segmentation, which needs networks
/// to download. All images are matched with each other, which needs no vocabulary tree. With
/// pictures of a checkerboard it is the template that has a calibration.
fn compute_template(
    work: &Path,
    images: &[PathBuf],
    grids: Option<&[PathBuf]>,
    depth_model: Option<String>,
) -> HashMap<String, PathBuf> {
    let template = match (grids, &depth_model) {
        (_, Some(_)) => "cameraTrackingDepth.mgt",
        (Some(_), None) => "cameraTracking.mgt",
        (None, None) => "cameraTrackingWithoutCalibration.mgt",
    };
    let (mut project, mut context) = open(NAME, template);
    if let Some(model) = depth_model {
        context.environment.insert(DEPTH_MODEL.into(), model);
    }
    add_images(&mut project, &context, NAME, "CameraInit_1", images);
    if let Some(grids) = grids {
        add_images(&mut project, &context, NAME, "CameraInit_2", grids);
    }
    let mut removed = vec!["ImageSegmentationSam3_1"];
    let preview = registry().get("ScenePreview").is_some();
    if !preview {
        println!("no previews: their plugin was not found");
        // First: a node of an unknown kind cannot be unlinked from another.
        removed.insert(0, "ScenePreview_1");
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
    follow(None, None);
}

#[test]
#[ignore = "takes minutes and a GPU"]
fn the_template_with_a_calibration_follows_the_camera() {
    follow(Some(&lens()), None);
}

#[test]
#[ignore = "takes minutes, a GPU, the depth estimation plugin and its model"]
fn the_template_with_depths_follows_the_camera() {
    let model = std::env::var(DEPTH_MODEL).ok();
    if model.is_none() || registry().get("DepthAnything3").is_none() {
        println!("skipped: no depth estimation plugin or model");
        return;
    }
    follow(Some(&lens()), model);
}

#[test]
#[ignore = "needs the port's programs built"]
fn the_template_calibrates_a_lens() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let work = prepare(LENS_NAME);
    std::fs::create_dir_all(work.join("grids")).unwrap();
    let lens = lens();
    let grids = take_grids(&work, &lens);
    let (mut project, context) = open(LENS_NAME, "distortionCalibration.mgt");
    add_images(&mut project, &context, LENS_NAME, "CameraInit_1", &grids);
    let folders = compute(LENS_NAME, &project, &context);
    has_lens(
        &files(&folders["DistortionCalibration_1"], ".sfm")[0],
        &lens,
    );
    let drawn = files(&folders["CheckerboardDetection_1"], ".png");
    assert_eq!(drawn.len(), grids.len());
    let exported = &folders["ExportDistortion_1"];
    assert!(!files(exported, ".nk").is_empty() && !files(exported, ".exr").is_empty());
}

#[test]
#[ignore = "takes a minute"]
fn the_nodal_template_follows_the_camera() {
    follow_turning(None);
}

#[test]
#[ignore = "takes a minute"]
fn the_nodal_template_with_a_calibration_follows_the_camera() {
    follow_turning(Some(&lens()));
}

fn follow_turning(lens: Option<&Undistortion>) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let work = prepare(NODAL_NAME);
    for folder in ["masks", "grids"] {
        std::fs::create_dir_all(work.join(folder)).unwrap();
    }
    let images = film_turning(&work, lens);
    let template = match lens {
        Some(_) => "nodalCameraTracking.mgt",
        None => "nodalCameraTrackingWithoutCalibration.mgt",
    };
    let (mut project, context) = open(NODAL_NAME, template);
    add_images(&mut project, &context, NODAL_NAME, "CameraInit_1", &images);
    if let Some(lens) = lens {
        let grids = take_grids(&work, lens);
        add_images(&mut project, &context, NODAL_NAME, "CameraInit_2", &grids);
    }
    let preview = registry().get("ScenePreview").is_some();
    let mut removed = vec!["ImageSegmentationSam3_1"];
    if !preview {
        println!("no previews: their plugin was not found");
        // First: a node of an unknown kind cannot be unlinked from another.
        removed.insert(0, "ScenePreview_1");
    }
    for node in removed {
        project.remove_node(registry(), node).unwrap();
    }
    let masks = work.join("masks").to_str().unwrap().to_owned();
    let mut set = |node, path, value| project.set(registry(), node, path, value).unwrap();
    set("FeatureExtraction_1", "masksFolder", masks.clone().into());
    set("FeatureExtraction_1", "maskExtension", "png".into());
    if preview {
        set("ScenePreview_1", "masks", masks.into());
    }
    set("ImageMatching_1", "method", "Exhaustive".into());
    if lens.is_none() {
        // It came by way of the segmentation.
        let images = "{CameraInit_1.output}";
        set("FeatureExtraction_1", "input", images.into());
    }
    let folders = compute(NODAL_NAME, &project, &context);

    let sfm = av_sfmdata::load(&files(&folders["NodalSfM_1"], "sfm.usda")[0]).unwrap();
    let mut cameras: Vec<(usize, Matrix3<f64>)> = Vec::new();
    for view in sfm.views.values() {
        let (_, pose) = sfm.camera(view).expect("every view has a camera");
        assert_eq!(pose.center, Vector3::zeros());
        let stem = Path::new(&view.image.path).file_stem().unwrap();
        let number: usize = stem.to_str().unwrap()[5..].parse().unwrap();
        cameras.push((number - 1, pose.rotation));
    }
    cameras.sort_by_key(|camera| camera.0);
    let to_world = |(frame, rotation): &(usize, Matrix3<f64>)| turn(*frame) * rotation;
    let first = to_world(&cameras[0]);
    let worst = (cameras.iter())
        .map(|camera| Rotation3::from_matrix(&(first.transpose() * to_world(camera))).angle())
        .fold(0.0, f64::max)
        .to_degrees();
    let camera = sfm.intrinsics.values().next().unwrap();
    println!(
        "{} cameras of {NODAL_FRAMES}, turned at most {worst:.4} degrees from the first; focal \
         length {:.2} of {:.2}; {} landmarks",
        cameras.len(),
        camera.scale.x,
        FOCAL_MM / 36.0 * SIZE.0 as f64,
        sfm.landmarks.len()
    );
    if let Some(folder) = folders.get("ScenePreview_1") {
        assert_eq!(files(folder, "_preview.jpg").len(), NODAL_FRAMES);
    }
    assert_eq!(
        files(&folders["ExportImages_1"], ".jpg").len(),
        NODAL_FRAMES
    );
    assert!(!files(&folders["ExportDistortion_1"], ".nk").is_empty());
    assert_eq!(cameras.len(), NODAL_FRAMES);
    assert!(worst < 0.1 && sfm.landmarks.len() > 500);
}

fn follow(lens: Option<&Undistortion>, depth_model: Option<String>) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let work = prepare(NAME);
    for folder in ["masks", "grids"] {
        std::fs::create_dir_all(work.join(folder)).unwrap();
    }
    let images = film(&work, lens);
    let grids = lens.map(|lens| take_grids(&work, lens));
    let folders = compute_template(&work, &images, grids.as_deref(), depth_model);
    if let Some(lens) = lens {
        has_lens(&files(&folders["DistortionCalibration_1"], ".sfm")[0], lens);
    }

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
