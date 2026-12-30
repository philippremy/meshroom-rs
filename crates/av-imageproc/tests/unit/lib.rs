use super::*;
use av_camera::{CameraModel, DistortionKind};

fn camera(width: u32, height: u32) -> Intrinsic {
    let kind = Some(DistortionKind::RadialK3);
    let mut camera = Intrinsic::new(CameraModel::Pinhole, kind, None, width, height);
    camera.scale = Vector2::new(100.0, 150.0);
    if let Some(distortion) = &mut camera.distortion {
        distortion.params = vec![-0.1, 0.0, 0.0];
    }
    camera
}

fn info(metadata: &[(&str, &str)]) -> ImageInfo {
    let mut image = ImageInfo::default();
    for (name, value) in metadata {
        put(&mut image, name, value);
    }
    image
}

fn resize(scale: f64) -> Resize {
    Resize {
        scale,
        max_width: None,
        max_height: None,
        square: None,
    }
}

#[test]
fn sizes_are_rounded_down_and_kept_within_the_limits() {
    let of = |resize: Resize, size, ratio| resize.of(size, ratio).1;
    // 0.29 * 100 is a little less than 29 to a computer.
    assert_eq!(of(resize(0.29), (100, 1001), 1.5), (29, 290));
    let most = |max_width, max_height| Resize {
        max_width,
        max_height,
        ..resize(1.0)
    };
    assert_eq!(of(most(Some(1920), None), (6016, 4016), 1.0), (1920, 1281));
    assert_eq!(of(most(Some(9000), Some(100)), (400, 200), 1.0), (200, 100));
    let squared = |square| Resize {
        max_width: Some(300),
        square: Some(square),
        ..resize(1.0)
    };
    assert_eq!(of(squared(Square::ByWidth), (200, 100), 2.0), (300, 75));
    assert_eq!(of(squared(Square::ByHeight), (200, 100), 2.0), (200, 50));
}

#[test]
fn the_outcome_is_what_becomes_of_the_pixels() {
    let steps = Steps {
        undistort: true,
        resize: Some(Resize {
            square: Some(Square::ByWidth),
            ..resize(0.5)
        }),
        reorient: true,
        ..Steps::default()
    };
    let image = info(&[("Orientation", "6"), ("PixelAspectRatio", "1.5")]);
    let camera = camera(60, 40);
    let outcome = steps.outcome(&image, Some(&camera), (60, 40));
    let pixels = vec![[0.5, 0.5, 0.5, 1.0]; 60 * 40];
    let (pixels, size) = steps.process(pixels, (60, 40), &image, Some(&camera));
    assert_eq!(size, (20, 45));
    assert_eq!(pixels.len(), 20 * 45);
    assert_eq!((outcome.image.width, outcome.image.height), (20, 45));
    assert_eq!(outcome.image.metadata["Orientation"], "1");
    assert_eq!(outcome.image.metadata["PixelAspectRatio"], "1");
    assert!(!outcome.lens_left_behind);
    let camera = outcome.camera.unwrap();
    assert_eq!((camera.width, camera.height), (20, 45));
    assert_eq!(camera.scale, Vector2::new(75.0, 75.0));
    assert!(!camera.has_distortion());
}

#[test]
fn exposures_are_made_equal_only_if_known() {
    let steps = Steps {
        exposure: Some(0.02),
        ..Steps::default()
    };
    let run = |image: &ImageInfo| steps.process(vec![[0.1; 4]], (1, 1), image, None).0[0];
    let known = info(&[("ExposureTime", "0.01"), ("FNumber", "1"), ("ISO", "100")]);
    let [r, _, _, a] = run(&known);
    assert!((r - 0.2).abs() < 1e-6 && a == 0.1);
    assert_eq!(run(&info(&[])), [0.1; 4]);
}

#[test]
fn the_corners_get_brighter_and_colors_meet() {
    let mut image = info(&[
        ("AliceVision:VignParamFocX", "1"),
        ("AliceVision:VignParamFocY", "1"),
        ("AliceVision:VignParamCenterX", "0.5"),
        ("AliceVision:VignParamCenterY", "0.5"),
        ("AliceVision:VignParam1", "-0.3"),
        ("AliceVision:VignParam2", "0"),
    ]);
    (image.width, image.height) = (40, 40);
    let steps = Steps {
        vignetting: true,
        chromatic_aberration: true,
        ..Steps::default()
    };
    let flat = vec![[0.5, 0.5, 0.5, 1.0]; 1600];
    // A parameter is missing.
    assert_eq!(steps.process(flat.clone(), (40, 40), &image, None).0, flat);
    put(&mut image, "AliceVision:VignParam3", "0");
    let (bright, _) = steps.process(flat.clone(), (40, 40), &image, None);
    let expected = 0.5 / (1.0 - 0.3 * 0.5);
    assert!((bright[0][0] - expected).abs() < 1e-2, "{:?}", bright[0]);
    assert_eq!(bright[20 * 40 + 20], [0.5, 0.5, 0.5, 1.0]);

    // Red is a tenth larger than green.
    for (name, value) in [
        ("CAGreenFocX", "1"),
        ("CAGreenFocY", "1"),
        ("CAGreenCenterX", "0.5"),
        ("CAGreenCenterY", "0.5"),
        ("CARedGreenScaleFactor", "1.1"),
        ("CABlueGreenScaleFactor", "1"),
    ] {
        put(&mut image, &format!("AliceVision:{name}"), value);
    }
    for color in ["Red", "Blue"] {
        for k in 1..=3 {
            put(
                &mut image,
                &format!("AliceVision:CA{color}GreenParam{k}"),
                "0",
            );
        }
    }
    let ramp: Vec<Pixel> = (0..1600)
        .map(|k| {
            let x = (k % 40) as f32 - 20.0;
            [x / 1.1, x, x, 1.0]
        })
        .collect();
    let lens = ChromaticAberration::of(&image).unwrap();
    let found = lens.remove(&ramp, (40, 40));
    for x in 5..35 {
        let [r, g, b, a] = found[20 * 40 + x];
        assert!((r - g).abs() < 1e-4 && (b - g).abs() < 1e-4 && a == 1.0);
    }
}
