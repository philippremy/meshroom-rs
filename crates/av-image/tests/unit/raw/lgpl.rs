use super::*;

/// A TIFF field's type, its number of values and their bytes.
type Field = (u16, usize, Vec<u8>);

/// A DNG of 32x24 pixels with a black level of 100 and a white level of 1100, cropped to
/// 24x16 from (4, 4). `value` gives what the scene is at a row and column, for a
/// camera whose colors are sRGB's but for its white, (0.5, 1, 0.8), and whose filters are a
/// square of these colors.
fn dng(filters: &[u8], value: impl Fn(usize, usize) -> f32) -> Vec<u8> {
    let side = filters.len().isqrt();
    const NEUTRAL: [f32; 3] = [0.5, 1.0, 0.8];
    let short = |v: &[u16]| (3, v.len(), v.iter().flat_map(|n| n.to_le_bytes()).collect());
    let long = |v: u32| (4, 1, v.to_le_bytes().to_vec());
    let text = |s: &str| (2, s.len() + 1, [s.as_bytes(), &[0]].concat());
    let byte = |v: &[u8]| (1, v.len(), v.to_vec());
    let fraction = |kind: u16, v: &[f64]| {
        let parts = v.iter().flat_map(|n| [(n * 1e6) as i32, 1_000_000]);
        (kind, v.len(), parts.flat_map(i32::to_le_bytes).collect())
    };
    // sRGB's inverse matrix: XYZ to the camera.
    let matrix = [
        3.240_454, -1.537_138, -0.498_531, -0.969_266, 1.876_010, 0.041_556, 0.055_643, -0.204_025,
        1.057_225,
    ];
    let mut tags: Vec<(u16, Field)> = vec![
        (254, long(0)),
        (256, long(32)),
        (257, long(24)),
        (258, short(&[16])),
        (259, short(&[1])),
        (262, short(&[32803])),
        (271, text("Test")),
        (272, text("Camera")),
        (273, long(0)),
        (274, short(&[6])),
        (277, short(&[1])),
        (278, long(24)),
        (279, long(32 * 24 * 2)),
        (33421, short(&[side as u16; 2])),
        (33422, byte(filters)),
        (50706, byte(&[1, 4, 0, 0])),
        (50714, short(&[100])),
        (50717, short(&[1100])),
        (50719, short(&[4, 4])),
        (50720, short(&[24, 16])),
        (50721, fraction(10, &matrix)),
        (50728, fraction(5, &NEUTRAL.map(f64::from))),
        (50778, short(&[21])),
    ];
    let start = 8 + 2 + tags.len() * 12 + 4;
    let extra: usize = (tags.iter())
        .map(|(_, (_, _, data))| {
            if data.len() > 4 {
                data.len().next_multiple_of(2)
            } else {
                0
            }
        })
        .sum();
    tags[8].1 = long((start + extra) as u32);
    let mut file = b"II*\0\x08\0\0\0".to_vec();
    file.extend((tags.len() as u16).to_le_bytes());
    let mut rest = Vec::new();
    for (tag, (kind, count, mut data)) in tags {
        file.extend(tag.to_le_bytes());
        file.extend(kind.to_le_bytes());
        file.extend((count as u32).to_le_bytes());
        if data.len() > 4 {
            file.extend(((start + rest.len()) as u32).to_le_bytes());
            data.resize(data.len().next_multiple_of(2), 0);
            rest.extend(data);
        } else {
            data.resize(4, 0);
            file.extend(data);
        }
    }
    file.extend([0; 4]);
    file.extend(rest);
    for row in 0..24 {
        for column in 0..32 {
            let color = usize::from(filters[row % side * side + column % side]);
            let light = (value(row, column) * NEUTRAL[color]).min(1.0);
            file.extend(((100.0 + 1000.0 * light).round() as u16).to_le_bytes());
        }
    }
    file
}

const BAYER: &[u8] = &[0, 1, 1, 2];
#[rustfmt::skip]
const X_TRANS: &[u8] = &[
    1, 1, 0, 1, 1, 2,
    1, 1, 2, 1, 1, 0,
    2, 0, 1, 0, 2, 1,
    1, 1, 2, 1, 1, 0,
    1, 1, 0, 1, 1, 2,
    0, 2, 1, 2, 0, 1,
];

#[test]
fn developed_and_described() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-raw");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("test.dng");
    for filters in [BAYER, X_TRANS] {
        // Grey above, and below brighter than the sensor can take.
        std::fs::write(
            &path,
            dng(filters, |row, _| if row < 12 { 0.25 } else { 4.0 }),
        )
        .unwrap();

        let spec = spec(&path).unwrap();
        assert_eq!((spec.width, spec.height), (24, 16));
        assert_eq!(spec.metadata["Make"], "Test");
        assert_eq!(spec.metadata["Model"], "Camera");
        assert_eq!(spec.metadata["Orientation"], "6");

        // Balanced, so that grey is grey and what is clipped is white. Not turned.
        let image = develop(&path, RawOptions::default()).unwrap();
        assert_eq!((image.width, image.height), (24, 16));
        assert_eq!(image.pixels.len(), 24 * 16);
        for (row, expected) in [(0, 0.25), (4, 0.25), (12, 1.0), (15, 1.0)] {
            for pixel in &image.pixels[row * 24..][..24] {
                assert!(
                    pixel.iter().all(|v| (v - expected).abs() < 2e-3),
                    "{pixel:?} in row {row}"
                );
            }
        }
    }
    std::fs::write(&path, b"not an image, whatever its name says").unwrap();
    assert!(matches!(
        develop(&path, RawOptions::default()),
        Err(Error::Raw { .. })
    ));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn smallest_gain_is_one() {
    let daylight = [2.0, 1.0, 1.5, f32::NAN];
    assert_eq!(
        balance([4.0, 2.0, 3.0, f32::NAN], daylight),
        [2.0, 1.0, 1.5, 1.0]
    );
    assert_eq!(balance([f32::NAN; 4], daylight), [2.0, 1.0, 1.5, 1.0]);
    assert_eq!(
        balance([0.5, 1.0, 2.0, 1.0], daylight),
        [1.0, 2.0, 4.0, 2.0]
    );
}
