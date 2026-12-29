//! Computes Meshroom's template for tracking a camera against a laser scan through its engine, from
//! a made-up film of a wall with a relief, a mesh of that wall and where the camera was in one frame.
//! The cameras found are to be where they were, in the mesh's frame and size, without any alignment.
//! Before the wall a ball moves, which a mask hides.
//!
//! `cargo test --release -p alicevision --test lidar_tracking -- --ignored --nocapture`, with the
//! port built with the same profile, with its links.

#[allow(dead_code, reason = "each test uses a part of it")]
mod common;

use std::path::{Path, PathBuf};

use av_mesh::{Mesh, MeshFormat};
use common::{add_images, compute, noise, open, prepare, save_photo};
use meshroom_core::registry;
use nalgebra::{Matrix3, Vector3};
use rayon::prelude::*;

const SIZE: (usize, usize) = (900, 600);
const FOCAL_MM: f64 = 35.0;
const FRAMES: usize = 24;
/// The frame whose camera is given, counted from 1.
const KNOWN: usize = 10;
const NAME: &str = "test-lidar-tracking";

/// How far the wall comes forward; the cameras look along +Z.
fn wall(x: f64, y: f64) -> f64 {
    -0.9 * noise(Vector3::new(x, y, 0.0) * 1.1, 1) - 0.12 * noise(Vector3::new(x, y, 0.0) * 5.0, 2)
}

fn paint(point: Vector3<f64>, seed: u64) -> u8 {
    let gray: f64 = [(7.0, 0.5), (22.0, 0.6), (50.0, 0.5)]
        .iter()
        .enumerate()
        .map(|(k, &(scale, contrast))| (noise(point * scale, seed + k as u64) - 0.5) * contrast)
        .sum();
    ((0.5 + gray).clamp(0.02, 0.98) * 255.0) as u8
}

/// Where the camera is in a frame, counted from 0, and its axes in the world.
fn camera(frame: usize) -> (Vector3<f64>, Matrix3<f64>) {
    let t = frame as f64 / (FRAMES - 1) as f64;
    let eye = Vector3::new(
        -1.2 + 2.4 * t,
        0.4 * (4.0 * t).sin(),
        -4.0 + 0.5 * (3.0 * t).cos(),
    );
    let forward = (Vector3::new(0.3 * t, 0.0, 0.0) - eye).normalize();
    let right = Vector3::y().cross(&forward).normalize();
    let axes = Matrix3::from_columns(&[right, forward.cross(&right), forward]);
    (eye, axes)
}

fn film(work: &Path) -> Vec<PathBuf> {
    let (width, height) = SIZE;
    let focal = FOCAL_MM / 36.0 * width as f64;
    let take = |frame: usize| {
        let (eye, axes) = camera(frame);
        let ball = Vector3::new(1.2 - 0.1 * frame as f64, 0.3, -1.8);
        let shade = |k: usize| {
            let x = (k % width) as f64 - width as f64 / 2.0;
            let y = (k / width) as f64 - height as f64 / 2.0;
            let ray = (axes * Vector3::new(x / focal, y / focal, 1.0)).normalize();
            let nearest = (ball - eye).dot(&ray);
            let inside = 0.3f64.powi(2) - (eye + ray * nearest - ball).norm_squared();
            if inside > 0.0 {
                let hit = eye + ray * (nearest - inside.sqrt()) - ball;
                return (paint(hit, 200), 0.0);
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
            (paint(eye + ray * far, 100), 1.0)
        };
        let pixels: Vec<(u8, f32)> = (0..width * height).into_par_iter().map(shade).collect();
        let stem = format!("film_{:04}", frame + 1);
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.0; 3]).collect();
        let path = work.join("images").join(format!("{stem}.jpg"));
        save_photo(&path, &bytes, SIZE, FOCAL_MM, (1, 100));
        let mask: Vec<f32> = pixels.iter().map(|p| p.1).collect();
        // A second folder hides the top rows, to have two to put together.
        let second: Vec<f32> = (0..mask.len()).map(|k| f32::from(k >= 9 * width)).collect();
        for (folder, mask) in [("ball", mask), ("top", second)] {
            let path = work.join(folder).join(format!("{stem}.exr"));
            let storage = av_image::Storage::Half;
            av_image::write_exr_channel(&path, SIZE, &mask, storage, &Default::default()).unwrap();
        }
        path
    };
    (0..FRAMES).map(take).collect()
}

/// The wall as a scan would have it: a point every 2 cm.
fn scan(path: &Path) {
    const ACROSS: u32 = 500;
    const DOWN: u32 = 400;
    let points = (0..ACROSS * DOWN).map(|k| {
        let x = f64::from(k % ACROSS) * 0.02 - 5.0;
        let y = f64::from(k / ACROSS) * 0.02 - 4.0;
        Vector3::new(x, y, wall(x, y))
    });
    let triangles = (0..ACROSS * (DOWN - 1))
        .filter(|k| k % ACROSS != ACROSS - 1)
        .flat_map(|k| [[k, k + 1, k + ACROSS], [k + 1, k + ACROSS + 1, k + ACROSS]]);
    let mesh = Mesh {
        points: points.collect(),
        triangles: triangles.collect(),
    };
    mesh.write(path, MeshFormat::Obj, Default::default())
        .unwrap();
}

/// The camera of the known frame as 3DEqualizer writes it: y up, looking along -z.
fn lineup(path: &Path) {
    let (eye, axes) = camera(KNOWN - 1);
    let flip = Matrix3::from_diagonal(&Vector3::new(1.0, -1.0, -1.0));
    let r = flip * axes * flip;
    let at = flip * eye;
    // Of `Ry Rx Rz`.
    let text = format!(
        r#"[{{"frame_no": {}, "tx": {}, "ty": {}, "tz": {}, "rx": {}, "ry": {}, "rz": {}}}]"#,
        KNOWN - 1,
        at.x,
        at.y,
        at.z,
        (-r[(1, 2)]).asin().to_degrees(),
        r[(0, 2)].atan2(r[(2, 2)]).to_degrees(),
        r[(1, 0)].atan2(r[(1, 1)]).to_degrees(),
    );
    std::fs::write(path, text).unwrap();
}

fn file(folder: &Path, end: &str) -> PathBuf {
    let all = std::fs::read_dir(folder).unwrap().flatten();
    all.map(|file| file.path())
        .find(|path| path.to_string_lossy().ends_with(end))
        .unwrap_or_else(|| panic!("no {end} in {}", folder.display()))
}

#[test]
#[ignore = "takes minutes"]
fn the_template_follows_the_camera_in_the_scan() {
    let work = prepare(NAME);
    for folder in ["ball", "top"] {
        std::fs::create_dir_all(work.join(folder)).unwrap();
    }
    let images = film(&work);
    let (mesh, poses) = (work.join("scan.obj"), work.join("poses.json"));
    scan(&mesh);
    lineup(&poses);

    let (mut project, context) = open(NAME, "cameraTrackingLidar.mgt");
    add_images(&mut project, &context, NAME, "CameraInit_1", &images);
    // Those whose plugins or models are not here. Nodes of an unknown kind first: they cannot be
    // unlinked from others.
    for node in [
        "ScenePreview_1",
        "ScenePreview_2",
        "ScenePreview_3",
        "VideoSegmentationSam3_1",
        "ImageSegmentationSam3_1",
    ] {
        project.remove_node(registry(), node).unwrap();
    }
    let mut set = |node, path, value| project.set(registry(), node, path, value).unwrap();
    let text = |path: &Path| path.to_str().unwrap().to_owned();
    set("Lidarmesh_1", "inputFile", text(&mesh).into());
    set("SfMPoseInjecting_1", "posesFilename", text(&poses).into());
    set("SfMPoseInjecting_1", "offset", 1.into());
    let known = format!("frameId == {KNOWN}");
    set("SfMFilter_1", "expression", known.into());
    let masks = vec![text(&work.join("ball")), text(&work.join("top"))];
    set("MaskProcessing_1", "inputs", masks.into());
    set(
        "KeyframeSelection_1",
        "selectionMethod.smartSelection.minNbOutFrames",
        10.into(),
    );
    set("ImageMatchingMultiSfM_1", "method", "Exhaustive".into());
    let folders = compute(NAME, &project, &context);

    let mut worst = [0.0f64; 3];
    for (k, node) in ["SfMExpanding_4", "SfMExpanding_2", "SfMExpanding_3"]
        .iter()
        .enumerate()
    {
        let sfm = av_sfmdata::load(&file(&folders[*node], "Expanded.usda")).unwrap();
        let mut count = 0;
        for view in sfm.views.values() {
            let Some((_, pose)) = sfm.camera(view) else {
                continue;
            };
            let stem = Path::new(&view.image.path).file_stem().unwrap();
            let number: usize = stem.to_str().unwrap()[5..].parse().unwrap();
            worst[k] = worst[k].max((pose.center - camera(number - 1).0).norm());
            count += 1;
        }
        let on_mesh = sfm
            .landmarks
            .values()
            .filter(|l| l.reference_view.is_some());
        println!(
            "{node}: {count} cameras of {}, at most {:.4} off at a distance of 4; {} landmarks, \
             {} of them on the mesh; focal length {:.2} of {:.2}",
            sfm.views.len(),
            worst[k],
            sfm.landmarks.len(),
            on_mesh.count(),
            sfm.intrinsics.values().next().unwrap().scale.x,
            FOCAL_MM / 36.0 * SIZE.0 as f64,
        );
        assert_eq!(count, if k == 0 { sfm.views.len() } else { FRAMES });
    }
    assert!(worst[1] < 0.03 && worst[2] < 0.03);
    let split = &folders["SfMSplitReconstructed_1"];
    for (name, count) in [
        ("sfmReconstructed.usda", 1),
        ("sfmNonReconstructed.usda", FRAMES - 1),
    ] {
        let half = av_sfmdata::load(&split.join(name)).unwrap();
        assert_eq!(half.views.len(), count);
    }
}
