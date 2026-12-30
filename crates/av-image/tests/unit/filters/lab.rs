use super::*;

#[test]
fn colors_come_back() {
    for rgb in [
        [0.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
        [0.002, 0.5, 0.9],
        [0.7, 0.01, 0.3],
    ] {
        let back = to_rgb(from_rgb(rgb));
        for (a, b) in rgb.iter().zip(back) {
            assert!((a - b).abs() < 1e-3, "{rgb:?} {back:?}");
        }
    }
    assert!((from_rgb([1.0; 3])[0] - 100.0).abs() < 1e-3);
}

#[test]
fn bytes_are_those_of_opencv() {
    for (rgb, lab, back) in BYTES {
        assert_eq!(from_bytes(rgb), lab, "{rgb:?}");
        assert_eq!(to_bytes(lab), back, "{lab:?}");
    }
}

/// Colors, OpenCV's bytes for them, and the colors it makes of those again.
const BYTES: [([u8; 3], [u8; 3], [u8; 3]); 10] = [
    ([0, 0, 0], [0, 128, 128], [0, 0, 0]),
    ([255, 255, 255], [255, 128, 128], [254, 254, 254]),
    ([255, 0, 0], [136, 208, 195], [254, 0, 0]),
    ([0, 255, 0], [224, 42, 211], [0, 254, 0]),
    ([0, 0, 255], [82, 207, 20], [0, 0, 254]),
    ([1, 2, 3], [17, 126, 122], [0, 2, 3]),
    ([171, 206, 5], [225, 101, 209], [172, 207, 5]),
    ([161, 73, 250], [179, 171, 84], [163, 72, 248]),
    ([11, 0, 12], [28, 162, 105], [10, 0, 12]),
    ([249, 45, 229], [177, 196, 88], [251, 44, 229]),
];
