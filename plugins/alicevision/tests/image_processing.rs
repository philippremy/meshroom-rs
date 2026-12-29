//! Computes Meshroom's template that converts images, through its engine, in two chunks.
//!
//! Only run when asked for, as it needs the port built with the same profile, with its links:
//! `cargo test --release -p alicevision --test image_processing -- --ignored --nocapture`.

mod common;

use av_image::{ColorConfig, read_linear_rgba};
use common::{ONE, add_images, compute, open, prepare, save_photo};
use meshroom_core::registry;
use serde_json::json;

const NAME: &str = "test-image-processing";
/// More than one chunk has.
const COUNT: usize = 32;

#[test]
#[ignore = "needs the port's programs built"]
fn images_are_converted_in_chunks() {
    let _one = ONE.lock();
    let work = prepare(NAME);
    let (width, height) = (120, 80);
    let images: Vec<_> = (0..COUNT)
        .map(|k| {
            let path = work.join("images").join(format!("{k:02}.jpg"));
            // Each has a gray of its own.
            let pixels = vec![(40 + 5 * k) as u8; 3 * width * height];
            save_photo(&path, &pixels, (width, height), 50.0, (1, 100));
            path
        })
        .collect();
    let (mut project, context) = open(NAME, "rawImageConversion.mgt");
    add_images(&mut project, &context, NAME, "CameraInit_1", &images);
    for (option, value) in [
        ("scaleFactor", json!(0.5)),
        ("sharpenFilter.sharpenFilterEnabled", json!(true)),
        ("noiseFilter.noiseMethod", json!("gaussian")),
        ("exrCompressionMethod", json!("dwaa")),
        ("storageDataType", json!("half")),
    ] {
        (project.set(registry(), "ImageProcessing_1", option, value)).unwrap();
    }
    let folders = compute(NAME, &project, &context);

    let folder = &folders["ImageProcessing_1"];
    let scene = std::fs::read_dir(folder).unwrap().flatten();
    let scene = scene
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "sfm"))
        .unwrap();
    let scene = av_sfmdata::load(&scene).unwrap();
    assert_eq!(scene.views.len(), COUNT);
    assert_eq!(scene.intrinsics.len(), 1);
    let colors = ColorConfig::from_environment().unwrap();
    for view in scene.views.values() {
        let path = std::path::Path::new(&view.image.path);
        let image = read_linear_rgba(path, &colors).unwrap();
        assert_eq!((image.width, image.height), (60, 40));
        assert_eq!((view.image.width, view.image.height), (60, 40));
        let number: usize = path.file_stem().unwrap().to_str().unwrap().parse().unwrap();
        let encoded = (40 + 5 * number) as f32 / 255.0;
        let linear = ((encoded + 0.055) / 1.055).powf(2.4);
        let found = image.pixels[1000][1];
        assert!((found - linear).abs() < 0.01, "{number}: {found} {linear}");
    }
    let camera = scene.intrinsics.values().next().unwrap();
    assert_eq!((camera.width, camera.height), (60, 40));
}
