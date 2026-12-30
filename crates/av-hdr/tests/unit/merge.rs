use super::*;
use crate::Function;

fn options(reference: usize, reference_exposure: f64) -> MergeOptions {
    MergeOptions {
        min_significant: 0.05,
        max_significant: 0.995,
        reference,
        reference_exposure,
        light_masks: true,
    }
}

#[test]
fn light_is_recovered() {
    // From much too dark to much too bright.
    let light: Vec<[f32; 3]> = (0..200)
        .map(|i| [0.8, 1.0, 1.2].map(|c| c * 1.05f32.powi(i - 80)))
        .collect();
    let exposures = [0.01, 0.1, 1.0];
    let images: Vec<Vec<[f32; 3]>> = exposures
        .iter()
        .map(|&e| {
            light
                .iter()
                .map(|p| p.map(|v| (v * e as f32).min(1.0)))
                .collect()
        })
        .collect();
    let images: Vec<&Pixels> = images.iter().map(Vec::as_slice).collect();
    let weight = Curve::weight(Function::Gaussian, 1024);
    let response = Curve::linear(1024);
    for reference in 0..3 {
        let options = options(reference, exposures[reference]);
        let merged = merge(&images, &exposures, &weight, &response, &options);
        for (found, light) in merged.radiance.iter().zip(&light) {
            for c in 0..3 {
                // Saturated even in the first image. Elsewhere, a saturated image still counts
                // a little: up to 7 % here.
                if light[c] > 90.0 {
                    continue;
                }
                let expected = light[c] * exposures[reference] as f32;
                assert!(
                    (found[c] / expected - 1.0).abs() < 8e-2,
                    "{reference} {} {expected}",
                    found[c]
                );
            }
        }
        let masks = merged.masks.unwrap();
        assert_eq!(masks.low[0], [1.0; 3]);
        assert_eq!(masks.high[0], [0.0; 3]);
        assert_eq!(masks.high[199], [1.0; 3]);
        assert_eq!(masks.no_mid[100], [0.0; 3]);
    }
}

#[test]
fn a_gap_between_the_images_is_masked() {
    let images: [&Pixels; 2] = [&[[0.01, 0.2, 1.0]], &[[1.0, 1.0, 1.0]]];
    let weight = Curve::weight(Function::Gaussian, 1024);
    let response = Curve::linear(1024);
    let merged = merge(&images, &[0.01, 1.0], &weight, &response, &options(0, 0.01));
    let masks = merged.masks.unwrap();
    assert_eq!(masks.no_mid, [[1.0, 0.0, 0.0]]);
    assert_eq!(masks.high, [[0.0, 0.0, 1.0]]);
}

#[test]
fn highlights_are_corrected() {
    let (width, height) = (5, 4);
    let mut darkest = vec![[0.2; 3]; width * height];
    darkest[0] = [1.0; 3];
    darkest[width * height - 1] = [1.0; 3];
    let mut radiance = vec![[1.0; 3]; width * height];
    let highlights = Highlights {
        factor: 1.0,
        lux: 100.0,
    };
    correct_highlights(&mut radiance, &darkest, (width, height), 1.0, highlights);
    assert!(radiance[0][0] > 30.0 && radiance[0][0] < 250.0);
    // The corners are treated alike.
    assert!((radiance[0][0] - radiance[width * height - 1][0]).abs() < 1e-3);
    assert!((radiance[2 * width + 2][0] - 1.0).abs() < 1e-3);
    for size in [(1, 1), (1, 7), (7, 1)] {
        assert_eq!(
            blur(&[1.0; 7][..size.0 * size.1], size.0, size.1).len(),
            size.0 * size.1
        );
    }
}
