//! Merging the images of a group: upstream's `hdrMerge.cpp`.

use rayon::prelude::*;

use crate::{Curve, Pixels};

#[derive(Clone, Copy, Debug)]
pub struct MergeOptions {
    /// Darker values say too little to be merged,
    pub min_significant: f64,
    /// and brighter ones may be saturated.
    pub max_significant: f64,
    /// Which image the result gets the exposure of, and that exposure.
    pub reference: usize,
    pub reference_exposure: f64,
    pub light_masks: bool,
}

/// 1 where all images are too dark, all are too bright, or none is in between; 0 elsewhere. For
/// each channel.
#[derive(Clone, Debug, PartialEq)]
pub struct LightMasks {
    pub low: Vec<[f32; 3]>,
    pub high: Vec<[f32; 3]>,
    pub no_mid: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Merged {
    pub radiance: Vec<[f32; 3]>,
    pub masks: Option<LightMasks>,
}

/// Merges at least two images of the same size, given by rising exposure.
pub fn merge(
    images: &[&Pixels],
    exposures: &[f64],
    weight: &Curve,
    response: &Curve,
    options: &MergeOptions,
) -> Merged {
    let count = images.len();
    assert!(count >= 2 && exposures.len() == count && options.reference < count);
    assert!(images.iter().all(|i| i.len() == images[0].len()));
    let last = count - 1;
    // Nothing is darker in another image than in the first, or brighter than in the last.
    let mut shortest = weight.clone();
    shortest.freeze_second_part();
    let mut longest = weight.clone();
    longest.freeze_first_part();
    let limit = |value: f64| [0, 1, 2].map(|c| response.at(value as f32, c));
    let darkest = limit(options.min_significant);
    let brightest = limit(options.max_significant);
    // Upstream keeps it in single precision.
    let target = f64::from(options.reference_exposure as f32);

    let radiance = (0..images[0].len())
        .into_par_iter()
        .with_min_len(4096)
        .map(|pixel| {
            std::array::from_fn(|c| {
                let value = |e: usize| images[e][pixel][c];
                // Down to an image that is too dark, and from there up to one too bright.
                let mut first = options.reference;
                while first > 0 && (first == last || response.at(value(first), c) > darkest[c]) {
                    first -= 1;
                }
                let mut end = first + 1;
                while end < last && response.at(value(end), c) < brightest[c] {
                    end += 1;
                }
                let (mut sum, mut total) = (0.0, 0.0);
                for (e, exposure) in exposures.iter().enumerate().take(end + 1).skip(first) {
                    let weight = match e {
                        0 => &shortest,
                        _ if e == last => &longest,
                        _ => weight,
                    };
                    let w = f64::from(weight.at(value(e), c).max(0.001));
                    sum += w * (f64::from(response.at(value(e), c)) / exposure);
                    total += w;
                }
                (target * (sum / total)) as f32
            })
        })
        .collect();

    let masks = options.light_masks.then(|| {
        let mask = |test: &(dyn Fn(usize, f64) -> bool + Sync)| -> Vec<[f32; 3]> {
            (0..images[0].len())
                .into_par_iter()
                .with_min_len(4096)
                .map(|pixel| {
                    std::array::from_fn(|c| {
                        let all = (0..count).all(|e| test(e, f64::from(images[e][pixel][c])));
                        f32::from(u8::from(all))
                    })
                })
                .collect()
        };
        let (min, max) = (options.min_significant, options.max_significant);
        LightMasks {
            low: mask(&|_, v| v < min),
            high: mask(&|_, v| v > max),
            no_mid: mask(&|e, v| (v < min && e < last) || (v > max && e > 0)),
        }
    });
    Merged { radiance, masks }
}

/// What light to assume where even the shortest exposure is saturated.
#[derive(Clone, Copy, Debug)]
pub struct Highlights {
    /// From 0, no correction, to 1.
    pub factor: f32,
    pub lux: f32,
}

/// Brightens what is saturated in the image with the shortest exposure, `darkest`, towards the
/// light given. `exposure` is the reference's.
pub fn correct_highlights(
    radiance: &mut Pixels,
    darkest: &Pixels,
    (width, height): (usize, usize),
    exposure: f64,
    highlights: Highlights,
) {
    // An exposure of 1 (ISO 100, 1 s, f/1) is that of 2.5 lux.
    let target = (f64::from(highlights.lux * exposure as f32) * 2.5) as f32;
    let saturation: Vec<f32> = darkest
        .par_iter()
        .map(|color| {
            let sum: f32 = color
                .iter()
                .map(|v| 1.0 / (1.0 + (10.0 * ((0.95 - v) / 0.08)).exp()))
                .sum();
            sum / 3.0
        })
        .collect();
    let saturation = blur(&saturation, width, height);
    radiance
        .par_iter_mut()
        .zip(&saturation)
        .for_each(|(color, &saturation)| {
            let part = f64::from(highlights.factor * saturation);
            for value in color {
                if target > *value {
                    *value = (part * f64::from(target) + (1.0 - part) * f64::from(*value)) as f32;
                }
            }
        });
}

/// A Gaussian of deviation 1 cut to 3 x 3 pixels; the image is mirrored at its border.
fn blur(values: &[f32], width: usize, height: usize) -> Vec<f32> {
    let side = (-0.5f64).exp();
    let middle = (1.0 / (1.0 + 2.0 * side)) as f32;
    let side = (side / (1.0 + 2.0 * side)) as f32;
    let neighbours = |i: usize, size: usize| {
        let before = if i > 0 { i - 1 } else { 1.min(size - 1) };
        let after = if i + 1 < size {
            i + 1
        } else {
            i.saturating_sub(1)
        };
        (before, after)
    };
    let mut rows = vec![0.0; values.len()];
    rows.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let (above, below) = neighbours(y, height);
        for (x, value) in row.iter_mut().enumerate() {
            let at = |y: usize| values[y * width + x];
            *value = side * at(above) + middle * at(y) + side * at(below);
        }
    });
    let mut blurred = vec![0.0; values.len()];
    blurred
        .par_chunks_mut(width)
        .zip(rows.par_chunks(width))
        .for_each(|(out, row)| {
            for (x, value) in out.iter_mut().enumerate() {
                let (before, after) = neighbours(x, width);
                *value = side * row[before] + middle * row[x] + side * row[after];
            }
        });
    blurred
}

#[cfg(test)]
mod tests {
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
}
