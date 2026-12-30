use super::*;

fn ramp() -> Vec<[f32; 4]> {
    // 4x3 image whose red value is the column and green the row.
    (0..12)
        .map(|k| [(k % 4) as f32, (k / 4) as f32, 0.0, 1.0])
        .collect()
}

#[test]
fn a_pixel_centre_gives_the_pixel() {
    let image = ramp();
    assert_eq!(sample_linear(&image, 4, 3, 2.0, 3.0), [3.0, 2.0, 0.0, 1.0]);
}

#[test]
fn between_pixels_the_values_are_interpolated() {
    let image = ramp();
    let got = sample_linear(&image, 4, 3, 0.25, 1.5);
    assert!((got[0] - 1.5).abs() < 1e-6 && (got[1] - 0.25).abs() < 1e-6);
}

#[test]
fn the_edge_takes_the_pixels_that_are_left() {
    let image = ramp();
    // Half a pixel past the last column: only that column's pixels remain, scaled up.
    let got = sample_linear(&image, 4, 3, 1.0, 3.5);
    assert!((got[0] - 3.0).abs() < 1e-6);
    // Positions just before the first column count as inside; further out they do not.
    assert!(contains(4, 3, 1.0, -0.5));
    assert!(!contains(4, 3, 1.0, -1.5));
    assert!(!contains(4, 3, 1.0, 4.0));
}

#[test]
fn a_map_that_shrinks_the_image_averages() {
    // Every second source pixel in both directions, over a 4x4 white and black pattern.
    let source: Vec<[f32; 4]> = (0..16)
        .map(|k| {
            let v = if (k % 4 + k / 4) % 2 == 0 { 1.0 } else { 0.0 };
            [v, v, v, 1.0]
        })
        .collect();
    let map: Vec<[f64; 2]> = (0..4)
        .map(|k| [f64::from(k % 2) * 2.0 + 1.0, f64::from(k / 2) * 2.0 + 1.0])
        .collect();
    let got = remap(&source, (4, 4), &map, (2, 2), [0.0; 4]);
    // Each output pixel is the mean of a box two pixels wide: neither black nor white.
    assert!(got.iter().all(|p| p[0] > 0.2 && p[0] < 0.8), "{got:?}");
}

#[test]
fn a_position_outside_gets_the_fill() {
    let image = ramp();
    let got = remap(&image, (4, 3), &[[10.0, 1.0]], (1, 1), [0.0, 0.0, 0.0, 0.0]);
    assert_eq!(got[0], [0.0; 4]);
}
