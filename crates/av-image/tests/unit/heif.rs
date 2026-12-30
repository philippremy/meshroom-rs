use std::path::PathBuf;

use super::*;

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

/// `None` if the system lacks what it needs for this, as a bare Linux does.
fn decoded(name: &str) -> Option<DynamicImage> {
    match decode(&data(name)) {
        Ok(image) => Some(image),
        Err(Error::Heif { message, .. })
            if ["Install libheif", "Microsoft Store"]
                .iter()
                .any(|part| message.contains(part)) =>
        {
            println!("skipped: {message}");
            None
        }
        Err(error) => panic!("{error}"),
    }
}

/// The middles of the four differently colored quarters, in rows.
fn quarters(image: &DynamicImage) -> [[f32; 4]; 4] {
    let image = image.to_rgba32f();
    [(24, 16), (72, 16), (24, 48), (72, 48)].map(|(x, y)| image.get_pixel(x, y).0)
}

const COLORS: [[f32; 3]; 4] = [[0.8, 0.1, 0.1], [0.1, 0.7, 0.1], [0.1, 0.1, 0.9], [0.9; 3]];

fn are_near(found: [[f32; 4]; 4], alpha: [f32; 4]) {
    for ((pixel, color), alpha) in found.iter().zip(COLORS).zip(alpha) {
        for (value, expected) in pixel.iter().zip(color.map(|c| c * alpha)) {
            assert!((value - expected).abs() < 0.03, "{found:?}");
        }
        assert!((pixel[3] - alpha).abs() < 0.01, "{found:?}");
    }
}

/// The pixels are as stored, and the metadata tells how to turn them.
#[test]
fn a_turned_photo() {
    let path = data("turned.heic");
    let spec = crate::read_spec(&path).unwrap();
    assert_eq!((spec.width, spec.height), (96, 64));
    assert_eq!(spec.metadata["Orientation"], "6");
    assert_eq!(crate::dimensions(&path).unwrap(), (96, 64));
    if let Some(image) = decoded("turned.heic") {
        assert!(matches!(image, DynamicImage::ImageRgb8(_)));
        are_near(quarters(&image), [1.0; 4]);
    }
}

#[test]
fn colors_are_multiplied_by_alpha() {
    if let Some(image) = decoded("alpha.heic") {
        are_near(quarters(&image), [1.0, 0.0, 128.0 / 255.0, 0.0]);
    }
}

#[test]
fn more_than_8_bits_stay() {
    if let Some(image) = decoded("deep.heic") {
        assert!(matches!(image, DynamicImage::ImageRgb16(_)));
        are_near(quarters(&image), [1.0; 4]);
    }
}

/// Turns and mirrors one after the other give the same as the orientation they amount to.
#[test]
fn turns_add_up() {
    let stored =
        DynamicImage::ImageLuma8(image::GrayImage::from_raw(3, 2, (0..6).collect()).unwrap());
    // Each number is a step: 0 to 3 for `irot`, 4 and 5 for `imir`.
    for steps in 0..216 {
        let mut turn = Turn::default();
        let mut expected = stored.clone();
        for step in [steps / 36, steps / 6 % 6, steps % 6] {
            (turn, expected) = match step {
                0 => (turn.rotated(0), expected),
                1 => (turn.rotated(1), expected.rotate270()),
                2 => (turn.rotated(2), expected.rotate180()),
                3 => (turn.rotated(3), expected.rotate90()),
                4 => (turn.mirrored(true), expected.flipv()),
                _ => (turn.mirrored(false), expected.fliph()),
            };
        }
        let mut turned = stored.clone();
        turned.apply_orientation(turn.orientation());
        assert_eq!(turned, expected, "{steps}");
    }
}

#[test]
fn damaged_descriptions_are_refused() {
    let content = description(&data("turned.heic")).unwrap().unwrap();
    assert!(parse(&content).is_some());
    for length in 0..content.len() {
        // Must not panic; the properties are complete before the end.
        let _ = parse(&content[..length]);
    }
    assert!(parse(&content[..content.len() / 2]).is_none());
    for at in 0..content.len() {
        let mut damaged = content.clone();
        damaged[at] ^= 0xff;
        let _ = parse(&damaged);
    }
}
