//! Making images smaller, as upstream does it through OpenImageIO: a separable Lanczos filter of
//! three lobes, with the pixels past the border taken from the border.
//!
//! The arithmetic is OpenImageIO's, single precision and in its order, with the multiplications
//! and additions its build fuses also fused here.

use rayon::prelude::*;

/// An image of `channels` values per pixel, row by row from the top, downscaled by `factor`:
/// the new pixels and the new width and height, both rounded down.
pub fn downscale(
    pixels: &[f32],
    width: usize,
    height: usize,
    channels: usize,
    factor: usize,
) -> (Vec<f32>, usize, usize) {
    downscale_with(pixels, width, height, channels, factor, Filter::Lanczos3)
}

/// The filters OpenImageIO's resize is asked for by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// What it picks when making an image smaller and not asked for one.
    Lanczos3,
    /// `"gaussian"`, three pixels wide before the scale is taken into account.
    Gaussian,
    /// `"triangle"`, two pixels wide: linear interpolation, or a box blur of twice the width
    /// when making smaller.
    Triangle,
    /// What it picks when making an image larger and not asked for one, three pixels wide.
    BlackmanHarris,
}

impl Filter {
    /// Half the width of the filter, in new pixels.
    fn radius(self) -> f32 {
        match self {
            Self::Lanczos3 => 3.0,
            Self::Gaussian => 1.5,
            Self::Triangle => 1.0,
            Self::BlackmanHarris => 1.5,
        }
    }

    /// The weight at `x` new pixels from the centre; `scale` is how much wider than its usual
    /// width the filter is made, which is when the image is made larger.
    fn weight(self, x: f32, scale: f32) -> f32 {
        match self {
            Self::Lanczos3 => lanczos3(x / scale),
            Self::Gaussian => {
                let x = ((x / scale) * (2.0 / 3.0)).abs();
                if x < 1.0 { (-2.0 * (x * x)).exp() } else { 0.0 }
            }
            Self::Triangle => {
                let x = (x * (2.0 / (2.0 * scale))).abs();
                if x < 1.0 { 1.0 - x } else { 0.0 }
            }
            Self::BlackmanHarris => {
                let x = x * (2.0 / (3.0 * scale));
                if !(-1.0..=1.0).contains(&x) {
                    return 0.0;
                }
                let first = (std::f32::consts::TAU * ((x + 1.0) * 0.5)).cos();
                let second = 2.0 * first * first - 1.0;
                let third = first * (2.0 * second - 1.0);
                0.35875 - 0.48829 * first + 0.14128 * second - 0.01168 * third
            }
        }
    }
}

/// [`downscale`] with a filter of choice.
pub fn downscale_with(
    pixels: &[f32],
    width: usize,
    height: usize,
    channels: usize,
    factor: usize,
    filter: Filter,
) -> (Vec<f32>, usize, usize) {
    assert!(factor >= 1);
    if factor == 1 {
        assert_eq!(pixels.len(), width * height * channels);
        return (pixels.to_vec(), width, height);
    }
    let out = resize_with(
        pixels,
        width,
        height,
        channels,
        width / factor,
        height / factor,
        filter,
    );
    (out, width / factor, height / factor)
}

/// An image of `channels` values per pixel, row by row from the top, resized to a new size.
pub fn resize_with(
    pixels: &[f32],
    width: usize,
    height: usize,
    channels: usize,
    new_width: usize,
    new_height: usize,
    filter: Filter,
) -> Vec<f32> {
    assert_eq!(pixels.len(), width * height * channels);
    // The weights of one column are the same in every row.
    let columns = Taps::with_filter(width, new_width, filter);
    let rows = Taps::with_filter(height, new_height, filter);

    let mut out = vec![0.0f32; new_width * new_height * channels];
    out.par_chunks_mut((new_width * channels).max(1))
        .enumerate()
        .for_each(|(y, line)| {
            let (first_row, row_weights) = rows.at(y);
            for (x, pixel) in line.chunks_mut(channels).enumerate() {
                let (first_column, column_weights) = columns.at(x);
                for (j, &row_weight) in row_weights.iter().enumerate() {
                    if row_weight == 0.0 {
                        continue;
                    }
                    let row = clamp(first_row + j as isize, height);
                    for (i, &column_weight) in column_weights.iter().enumerate() {
                        let weight = row_weight * column_weight;
                        if weight == 0.0 {
                            continue;
                        }
                        let column = clamp(first_column + i as isize, width);
                        let source = (row * width + column) * channels;
                        for (sum, &value) in pixel.iter_mut().zip(&pixels[source..]) {
                            *sum = weight.mul_add(value, *sum);
                        }
                    }
                }
            }
        });
    out
}

fn clamp(index: isize, size: usize) -> usize {
    index.clamp(0, size as isize - 1) as usize
}

/// The source pixels that make each new pixel along one side, and their weights.
pub struct Taps {
    /// How many source pixels make each new one.
    pub count: usize,
    /// The first of them for each new pixel. It and those after may lie past the border.
    pub first: Vec<i32>,
    /// `count` weights for each new pixel, adding up to one.
    pub weights: Vec<f32>,
}

impl Taps {
    pub fn new(size: usize, new_size: usize) -> Self {
        Self::with_filter(size, new_size, Filter::Lanczos3)
    }

    pub fn with_filter(size: usize, new_size: usize, filter: Filter) -> Self {
        let ratio = new_size as f32 / size as f32;
        let scale = ratio.max(1.0);
        let radius = (filter.radius() * scale / ratio).ceil() as isize;
        let count = 2 * radius as usize + 1;
        let mut first = Vec::with_capacity(new_size);
        let mut weights = Vec::with_capacity(new_size * count);
        let new_pixel = 1.0 / new_size as f32;
        for x in 0..new_size {
            let centre = (x as f32 + 0.5) * new_pixel * size as f32;
            let floor = centre.floor();
            let fraction = centre - floor;
            first.push((floor as isize - radius) as i32);
            let start = weights.len();
            let mut total = 0.0f32;
            for i in 0..count as isize {
                let weight = filter.weight(ratio * ((i - radius) as f32 - (fraction - 0.5)), scale);
                weights.push(weight);
                total += weight;
            }
            if total != 0.0 {
                for weight in &mut weights[start..] {
                    *weight /= total;
                }
            }
        }
        Self {
            count,
            first,
            weights,
        }
    }

    fn at(&self, pixel: usize) -> (isize, &[f32]) {
        let weights = &self.weights[pixel * self.count..(pixel + 1) * self.count];
        (self.first[pixel] as isize, weights)
    }
}

fn lanczos3(x: f32) -> f32 {
    use std::f32::consts::PI;
    let x = x.abs();
    if x > 3.0 {
        return 0.0;
    }
    if x < 0.0001 {
        return 1.0;
    }
    // sin(x pi), by the triple angle, from sin(x pi / 3).
    let third = (x * (1.0 / 3.0) * PI).sin();
    let whole = (-4.0 * third).mul_add(third, 3.0) * third;
    3.0 / (x * x * (PI * PI)) * third * whole
}

#[cfg(test)]
mod tests {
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
}
