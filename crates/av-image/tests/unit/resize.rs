use super::*;

#[test]
fn a_flat_image_stays_flat() {
    let pixels = vec![0.25; 40 * 24 * 2];
    let (out, width, height) = downscale(&pixels, 40, 24, 2, 8);
    assert_eq!((width, height, out.len()), (5, 3, 30));
    assert!(out.iter().all(|v| (v - 0.25).abs() < 1e-6));
}

#[test]
fn a_gaussian_keeps_a_flat_image_flat_and_blurs_a_step() {
    let pixels = vec![0.25; 40 * 24];
    let (out, width, height) = downscale_with(&pixels, 40, 24, 1, 4, Filter::Gaussian);
    assert_eq!((width, height), (10, 6));
    assert!(out.iter().all(|v| (v - 0.25).abs() < 1e-6));
    // A step between two columns of new pixels is spread over both.
    let step: Vec<f32> = (0..40 * 8)
        .map(|i| if i % 40 < 20 { 0.0 } else { 1.0 })
        .collect();
    let (out, width, _) = downscale_with(&step, 40, 8, 1, 4, Filter::Gaussian);
    let row = &out[..width];
    assert!(row[4] > 0.0 && row[4] < 0.5 && row[5] > 0.5 && row[5] < 1.0);
    assert!((row[4] + row[5] - 1.0).abs() < 1e-5);
}

#[test]
fn a_factor_of_one_copies() {
    let pixels: Vec<f32> = (0..12).map(|v| v as f32).collect();
    assert_eq!(downscale(&pixels, 4, 3, 1, 1).0, pixels);
}
