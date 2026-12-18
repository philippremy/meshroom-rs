//! `computeAutomaticContrastFactor`: how strong the gradients of an image typically are.

use rayon::prelude::*;

const BINS: usize = 300;
const PERCENTILE: f32 = 0.5;

/// The gradient magnitude that half of the pixels with a gradient stay below, to the
/// precision of a histogram. The image is smoothed first.
pub(super) fn contrast_factor(image: &[f32], width: usize, height: usize) -> f32 {
    if width < 3 || height < 3 {
        return 0.0;
    }
    let smoothed = convolve(image, width, height, &gaussian(), &gaussian());
    // Scharr's filters, not normalised.
    let difference = [-1.0, 0.0, 1.0];
    let smoothing = [3.0, 10.0, 3.0];
    let x = convolve(&smoothed, width, height, &difference, &smoothing);
    let y = convolve(&smoothed, width, height, &smoothing, &difference);
    let gradient: Vec<f32> = x
        .iter()
        .zip(&y)
        .map(|(&x, &y)| x.mul_add(x, y * y).sqrt())
        .collect();
    let largest = gradient.iter().copied().fold(0.0, f32::max);

    let mut histogram = [0usize; BINS];
    let mut count = 0usize;
    for row in gradient.chunks_exact(width).skip(1).take(height - 2) {
        for &value in &row[1..width - 1] {
            if value > 0.0 {
                let bin = (value / largest * BINS as f32).floor() as usize;
                histogram[bin.min(BINS - 1)] += 1;
                count += 1;
            }
        }
    }
    let wanted = (PERCENTILE * count as f32) as usize;
    let (mut bins, mut below) = (0, 0);
    while below < wanted && bins < BINS {
        below += histogram[bins];
        bins += 1;
    }
    if below < wanted {
        return 0.03;
    }
    largest * bins as f32 / BINS as f32
}

/// A Gaussian of standard deviation 1, at the width upstream picks for it.
fn gaussian() -> [f32; 5] {
    let mut kernel: [f64; 5] = std::array::from_fn(|i| {
        let distance = i as f64 - 2.0;
        (-distance * distance * 0.5).exp()
    });
    let inverse = 1.0 / kernel.iter().sum::<f64>();
    kernel.iter_mut().for_each(|v| *v *= inverse);
    kernel.map(|v| v as f32)
}

/// Correlates the columns with `vertical`, then the rows with `horizontal`, mirroring the
/// image at its borders without repeating the border pixels.
fn convolve(
    image: &[f32],
    width: usize,
    height: usize,
    horizontal: &[f32],
    vertical: &[f32],
) -> Vec<f32> {
    let mirrored = |i: isize, length: usize| {
        let last = length as isize - 1;
        let i = if i < 0 { -i } else { i };
        let i = if i > last { 2 * last - i } else { i };
        // Only images narrower than a filter need this.
        i.clamp(0, last) as usize
    };
    let mut columns = vec![0.0f32; width * height];
    columns
        .par_chunks_exact_mut(width)
        .enumerate()
        .for_each(|(y, out)| {
            let radius = (vertical.len() / 2) as isize;
            for (k, &weight) in vertical.iter().enumerate() {
                let source = mirrored(y as isize + k as isize - radius, height);
                for (out, &value) in out.iter_mut().zip(&image[source * width..][..width]) {
                    *out = value.mul_add(weight, *out);
                }
            }
        });
    let mut result = vec![0.0f32; width * height];
    result
        .par_chunks_exact_mut(width)
        .zip(columns.par_chunks_exact(width))
        .for_each(|(out, row)| {
            let radius = (horizontal.len() / 2) as isize;
            for (x, out) in out.iter_mut().enumerate() {
                for (k, &weight) in horizontal.iter().enumerate() {
                    let source = mirrored(x as isize + k as isize - radius, width);
                    *out = row[source].mul_add(weight, *out);
                }
            }
        });
    result
}
