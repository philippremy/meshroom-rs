//! Chooses keyframes of a video. Its frame k is gray by 20 + 7 k, with a white square at the top
//! right once it is upright (see `av-video`).
#![cfg(any(target_os = "macos", windows))]

use std::path::{Path, PathBuf};
use std::process::Command;

use av_image::{ColorConfig, read_linear_rgba, to_linear};
use av_sfmdata::SfmData;

fn select(name: &str, videos: usize, extension: &str) -> (PathBuf, Vec<SfmData>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let video = root.join("crates/av-video/tests/data/turned.mov");
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let scenes = ["keyframes.sfm", "frames.sfm"].map(|name| folder.join(name));
    let status = Command::new(env!("CARGO_BIN_EXE_alicevision"))
        .arg("keyframeSelection")
        .arg("--inputPaths")
        .args(vec![&video; videos])
        .args(["--sensorDbPath", "", "--useSmartSelection", "false"])
        .args(["--minFrameStep", "10", "--maxFrameStep", "0"])
        .args(["--outputExtension", extension, "--outputFolder"])
        .arg(&folder)
        .arg("--outputSfMDataKeyframes")
        .arg(&scenes[0])
        .arg("--outputSfMDataFrames")
        .arg(&scenes[1])
        .env(
            "ALICEVISION_OCIO",
            root.join("plugins/alicevision/data/config.ocio"),
        )
        .status()
        .unwrap();
    assert!(status.success());
    let scenes = scenes.map(|path| av_sfmdata::load(&path).unwrap());
    (folder, scenes.into())
}

fn numbers(scene: &SfmData) -> Vec<u32> {
    let mut numbers: Vec<u32> = scene.views.values().filter_map(|view| view.frame).collect();
    numbers.sort_unstable();
    numbers
}

#[test]
fn keyframes_of_a_video() {
    let (folder, scenes) = select("video", 1, "exr");
    assert_eq!(numbers(&scenes[0]), [0, 10, 20]);
    assert!(scenes[1].views.is_empty());
    assert_eq!(scenes[0].intrinsics.len(), 1);
    let ids: Vec<u32> = scenes[0].views.keys().copied().collect();
    for view in scenes[0].views.values() {
        assert_eq!((view.image.width, view.image.height), (64, 96));
        assert_eq!(
            (view.image.make(), view.image.model()),
            ("Apple", "iPhone 15 Pro")
        );
        let image = folder.join(format!("{:05}.exr", view.frame.unwrap()));
        assert_eq!(Path::new(&view.image.path), image);
        let pixels = read_linear_rgba(&image, &ColorConfig::from_environment().unwrap()).unwrap();
        let gray = to_linear((20 + 7 * view.frame.unwrap()) as f32 / 255.0);
        let at = |x: usize, y: usize| pixels.pixels[y * 64 + x][1];
        assert!(
            (at(20, 60) - gray).abs() < 0.01,
            "{} for {gray}",
            at(20, 60)
        );
        assert!(at(56, 8) > 0.95);
    }
    // The identifiers stay the same, though the files are new.
    let (_, again) = select("video", 1, "exr");
    assert_eq!(ids, again[0].views.keys().copied().collect::<Vec<_>>());
}

#[test]
fn keyframes_of_a_rig_of_videos() {
    let (folder, scenes) = select("videos", 2, "jpg");
    assert_eq!(numbers(&scenes[0]), [0, 0, 10, 10, 20, 20]);
    assert_eq!(scenes[0].rigs.len(), 1);
    assert_eq!(scenes[0].intrinsics.len(), 2);
    for camera in ["0", "1"] {
        assert!(folder.join("rig").join(camera).join("00020.jpg").is_file());
    }
}
