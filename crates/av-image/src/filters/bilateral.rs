//! OpenCV's `bilateralFilter` for three channels.

use rayon::prelude::*;

use super::{Pixel, Size, mirrored};

/// Smooths the colors of an image but not its edges: each pixel becomes the mean of those in a
/// circle around it, weighted by how near they are and how alike their colors. The diameter
/// follows from `space` if it is 0. Without a positive `space` and `color` nothing changes. A
/// pixel that is not a number becomes the mean of the others.
pub fn bilateral(
    pixels: &[Pixel],
    (width, height): Size,
    diameter: usize,
    space: f64,
    color: f64,
) -> Vec<Pixel> {
    const NONE: f64 = 1e-6;
    /// How many weights by color are computed beforehand, for all three channels.
    const BINS: usize = 3 << 12;

    let finite = || pixels.par_iter().flat_map_iter(|p| p[..3].iter().copied());
    let low = finite().reduce(|| f32::INFINITY, f32::min);
    let high = finite().reduce(|| f32::NEG_INFINITY, f32::max);
    let range = f64::from(high) - f64::from(low);
    // Also if there are no numbers.
    let varied = range >= f64::from(f32::EPSILON) && range.is_finite();
    if space <= NONE || color <= NONE || !varied {
        return pixels.to_vec();
    }
    let radius = match diameter {
        0 => (space * 1.5).round_ties_even() as isize,
        d => (d / 2) as isize,
    }
    .max(1);

    let scale = BINS as f32 / (range as f32 * 3.0);
    let by_color: Vec<f32> = (0..BINS + 2)
        .map(|i| {
            let difference = f64::from(i as f32 / scale);
            (difference * difference * (-0.5 / (color * color))).exp() as f32
        })
        .collect();
    let around: Vec<(isize, isize, f32)> = (-radius..=radius)
        .flat_map(|y| (-radius..=radius).map(move |x| (y, x)))
        .filter_map(|(y, x)| {
            let square = (x * x + y * y) as f64;
            let counts = square.sqrt() <= radius as f64 && square > 0.0;
            counts.then(|| (y, x, (square * (-0.5 / (space * space))).exp() as f32))
        })
        .collect();
    let columns: Vec<usize> = (-radius..width as isize + radius)
        .map(|x| mirrored(x, width))
        .collect();

    let mut out = pixels.to_vec();
    (out.par_chunks_mut(width.max(1)).enumerate()).for_each(|(y, line)| {
        let rows: Vec<&[Pixel]> = (-radius..=radius)
            .map(|j| &pixels[mirrored(y as isize + j, height) * width..][..width])
            .collect();
        for (x, out) in line.iter_mut().enumerate() {
            let [r, g, b, alpha] = *out;
            let broken = r.is_nan() || g.is_nan() || b.is_nan();
            let mut sum = if broken { [0.0; 3] } else { [r, g, b] };
            let mut total = if broken { 0.0f32 } else { 1.0 };
            for &(j, i, near) in &around {
                let column = columns[(x as isize + radius + i) as usize];
                let p = &rows[(j + radius) as usize][column];
                if p[..3].iter().any(|v| v.is_nan()) {
                    continue;
                }
                let alike = if broken {
                    1.0
                } else {
                    let difference = (p[0] - r).abs() + (p[1] - g).abs() + (p[2] - b).abs();
                    let at = (difference * scale).min(BINS as f32);
                    let bin = at as usize;
                    let (a, b) = (by_color[bin], by_color[bin + 1]);
                    a + (at - bin as f32) * (b - a)
                };
                let weight = near * alike;
                total += weight;
                for (sum, v) in sum.iter_mut().zip(p) {
                    *sum += v * weight;
                }
            }
            *out = [sum[0] / total, sum[1] / total, sum[2] / total, alpha];
        }
    });
    out
}
