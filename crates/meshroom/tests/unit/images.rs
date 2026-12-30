use super::*;

#[test]
fn turned_and_made_small() {
    // Its own folder: the others' tests run at the same time.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/images");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("wide.png");
    image::RgbaImage::from_pixel(400, 100, image::Rgba([10, 20, 30, 255]))
        .save(&path)
        .unwrap();
    let (picture, size) = decode(&path, 64).unwrap();
    assert_eq!(size, [400, 100]);
    assert_eq!(picture.resolution(), [64, 16]);
    assert!(decode(&dir.join("missing.jpg"), 64).is_err());
    assert!(decode(&dir.join("missing.CR2"), 64).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Turned as the file says. Only macOS is sure to read such photos.
#[cfg(target_os = "macos")]
#[test]
fn heic_photos_are_shown_upright() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../av-image/tests/data/turned.heic");
    let (picture, size) = decode(&path, 48).unwrap();
    assert_eq!((picture.resolution(), size), ([32, 48], [64, 96]));
    // What is stored at the lower left, blue, is at the upper left.
    let [r, g, b, _] = picture.pixels()[32 * 12 + 8].to_array();
    assert!(b > 200 && r < 60 && g < 60, "{r} {g} {b}");
}
