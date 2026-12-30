//! Filters for images of red, green, blue and alpha, as `imageProcessing` applies them. Those
//! here are OpenImageIO's, those in the modules OpenCV's.

mod bilateral;
mod clahe;
mod lab;
mod non_local_means;

pub use bilateral::bilateral;
pub use clahe::equalize_histogram;
pub use non_local_means::{NonLocalMeans, non_local_means};

use rayon::prelude::*;

use crate::fill::fill_holes_rgba;
use crate::map::gauss;

pub type Pixel = [f32; 4];
/// Width and height.
pub type Size = (usize, usize);

/// Replaces infinite values and those that are not numbers by the mean of the finite ones of
/// the eight pixels around. Returns how many pixels had any.
pub fn fix_non_finite(pixels: &mut [Pixel], (width, height): Size) -> usize {
    // One after the other, for one that is replaced counts for the next.
    let broken: Vec<usize> = (pixels.par_iter().enumerate())
        .filter(|(_, p)| p.iter().any(|v| !v.is_finite()))
        .map(|(i, _)| i)
        .collect();
    for &i in &broken {
        let (x, y) = (i % width, i / width);
        for c in 0..4 {
            if pixels[i][c].is_finite() {
                continue;
            }
            let (mut sum, mut count) = (0.0f32, 0u32);
            for row in y.saturating_sub(1)..(y + 2).min(height) {
                for column in x.saturating_sub(1)..(x + 2).min(width) {
                    let v = pixels[row * width + column][c];
                    if v.is_finite() {
                        sum += v;
                        count += 1;
                    }
                }
            }
            pixels[i][c] = if count > 0 { sum / count as f32 } else { 0.0 };
        }
    }
    broken.len()
}

/// Raises the contrast of the colors around the middle by a sigmoid that keeps 0 and 1.
pub fn contrast(pixels: &mut [Pixel], contrast: f32) {
    // What the sigmoid approaches there, where it cannot be computed.
    if contrast.abs() < 1e-4 {
        return;
    }
    const MIDDLE: f32 = 0.5;
    let sigmoid = |v: f32| 1.0 / (1.0 + (contrast * (MIDDLE - v)).exp());
    let low = sigmoid(0.0);
    let range = sigmoid(1.0) - low;
    pixels.par_iter_mut().for_each(|p| {
        for v in &mut p[..3] {
            *v = (sigmoid(*v) - low) / range;
        }
    });
}

/// Each value becomes the median of a square around it, as far as that lies in the image.
pub fn median(pixels: &[Pixel], (width, height): Size, side: usize) -> Vec<Pixel> {
    let side = side.max(1);
    let half = (side / 2).max(1);
    let range = |at: usize, size: usize| at.saturating_sub(half)..(at + side - half).min(size);
    let mut out = vec![[0.0; 4]; pixels.len()];
    (out.par_chunks_mut(width.max(1)).enumerate()).for_each(|(y, line)| {
        let mut values = Vec::with_capacity(side * side);
        for (x, out) in line.iter_mut().enumerate() {
            for (c, out) in out.iter_mut().enumerate() {
                values.clear();
                for row in range(y, height) {
                    let row = &pixels[row * width..][..width];
                    values.extend(row[range(x, width)].iter().map(|p| p[c]));
                }
                let middle = values.len() / 2;
                if middle < values.len() {
                    *out = *(values.select_nth_unstable_by(middle, f32::total_cmp).1);
                }
            }
        }
    });
    out
}

/// Adds to each value `contrast` times what it differs from the image blurred with a Gaussian
/// of this width, where that is more than `threshold`.
pub fn sharpen(
    pixels: &[Pixel],
    size: Size,
    width: f32,
    contrast: f32,
    threshold: f32,
) -> Vec<Pixel> {
    // The Gaussian ends at half its width, and the kernel has an odd size.
    let radius = (width.ceil().max(1.0) as i32 | 1) / 2;
    let line: Vec<f32> = (-radius..=radius)
        .map(|x| gauss(x as f32 * (2.0 / width)))
        .collect();
    let normalized = |mut kernel: Vec<f32>| {
        let sum: f32 = kernel.iter().sum();
        kernel.iter_mut().for_each(|k| *k /= sum);
        kernel
    };
    let count = line.len();
    let mut blurred = if width > 3.0 {
        let line = normalized(line);
        let columns = convolve(pixels, size, &line, 1);
        convolve(&columns, size, &line, count)
    } else {
        let square = (line.iter().flat_map(|y| line.iter().map(move |x| x * y))).collect();
        convolve(pixels, size, &normalized(square), count)
    };
    (blurred.par_iter_mut().zip(pixels)).for_each(|(blurred, p)| {
        for (out, &v) in blurred.iter_mut().zip(p) {
            let difference = v - *out;
            *out = if difference.abs() > threshold {
                v + contrast * difference
            } else {
                v
            };
        }
    });
    blurred
}

/// The sum of the pixels around each, weighted by a kernel with rows of `across` values. Past
/// the border are the pixels at the border.
fn convolve(pixels: &[Pixel], (width, height): Size, kernel: &[f32], across: usize) -> Vec<Pixel> {
    let down = kernel.len() / across;
    let mut out = vec![[0.0f32; 4]; pixels.len()];
    (out.par_chunks_mut(width.max(1)).enumerate()).for_each(|(y, line)| {
        for (j, weights) in kernel.chunks(across).enumerate() {
            let row = (y + j).saturating_sub(down / 2).min(height - 1);
            let row = &pixels[row * width..][..width];
            for (x, out) in line.iter_mut().enumerate() {
                for (i, &weight) in weights.iter().enumerate() {
                    let column = (x + i).saturating_sub(across / 2).min(width - 1);
                    for (sum, &v) in out.iter_mut().zip(&row[column]) {
                        *sum = weight.mul_add(v, *sum);
                    }
                }
            }
        }
    });
    out
}

/// Gives the pixels without alpha the colors around them, and an alpha. Colors are multiplied
/// by their alpha first, so that those of invisible pixels do not count.
pub fn fill_holes(pixels: &mut [Pixel], (width, height): Size) {
    let mut values: Vec<f32> = (pixels.iter())
        .flat_map(|&[r, g, b, a]| [r * a, g * a, b * a, a])
        .collect();
    fill_holes_rgba(width, height, &mut values);
    pixels.copy_from_slice(values.as_chunks::<4>().0);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Noise {
    /// Adds numbers from `low` up to `high`.
    Uniform { low: f32, high: f32 },
    /// Adds numbers of a normal distribution.
    Gaussian { mean: f32, deviation: f32 },
    /// Changes a portion of the values, from 0 to 1, to `value`.
    Salt { value: f32, portion: f32 },
}

/// Adds noise to the colors: the same to all three, or to each its own. It depends only on the
/// place in the image, so it is the same for every image.
pub fn noise(pixels: &mut [Pixel], (width, _): Size, kind: Noise, same_for_all: bool) {
    (pixels.par_chunks_mut(width.max(1)).enumerate()).for_each(|(y, line)| {
        for (x, p) in line.iter_mut().enumerate() {
            for (c, v) in p[..3].iter_mut().enumerate() {
                let c = if same_for_all { 0 } else { c };
                let (x, y, c) = (x as u32, y as u32, c as u32);
                match kind {
                    Noise::Uniform { low, high } => {
                        let at = random(x, y, c, 0);
                        *v += (1.0 - at) * low + at * high;
                    }
                    Noise::Gaussian { mean, deviation } => {
                        *v += mean + deviation * random_normal(x, y, c);
                    }
                    Noise::Salt { value, portion } => {
                        if random(x, y, c, 0) < portion {
                            *v = value;
                        }
                    }
                }
            }
        }
    });
}

/// A number from 0 up to 1 made from a place, a channel and a seed.
fn random(x: u32, y: u32, channel: u32, seed: u32) -> f32 {
    const MASK: u32 = 0xfffff;
    let hash = jenkins(jenkins(x, y, 0), channel, seed) & MASK;
    hash as f32 * (1.0 / (MASK + 1) as f32)
}

/// The end of Bob Jenkins' hash "lookup3", which is in the public domain.
fn jenkins(mut a: u32, mut b: u32, mut c: u32) -> u32 {
    c = (c ^ b).wrapping_sub(b.rotate_left(14));
    a = (a ^ c).wrapping_sub(c.rotate_left(11));
    b = (b ^ a).wrapping_sub(a.rotate_left(25));
    c = (c ^ b).wrapping_sub(b.rotate_left(16));
    a = (a ^ c).wrapping_sub(c.rotate_left(4));
    b = (b ^ a).wrapping_sub(a.rotate_left(14));
    (c ^ b).wrapping_sub(b.rotate_left(24))
}

/// The same, normally distributed, by Marsaglia's polar method.
fn random_normal(x: u32, y: u32, channel: u32) -> f32 {
    for seed in 0.. {
        let at = |seed| (2.0 * f64::from(random(x, y, channel, seed)) - 1.0) as f32;
        let (u, v) = (at(seed), at(seed + 139));
        let square = u * u + v * v;
        if square <= 1.0 && square != 0.0 {
            let square = f64::from(square);
            return u * (-2.0 * square.ln() / square).sqrt() as f32;
        }
    }
    0.0
}

/// The image turned upright from this EXIF orientation, 1 to 8.
pub fn reorient(pixels: Vec<Pixel>, size: Size, orientation: i32) -> (Vec<Pixel>, Size) {
    let (width, height) = size;
    let (new_width, new_height) = if orientation >= 5 {
        (height, width)
    } else {
        size
    };
    // Which pixel comes to a place.
    let source: fn(usize, usize, usize, usize) -> (usize, usize) = match orientation {
        2 => |x, y, w, _| (w - 1 - x, y),
        3 => |x, y, w, h| (w - 1 - x, h - 1 - y),
        4 => |x, y, _, h| (x, h - 1 - y),
        5 => |x, y, _, _| (y, x),
        6 => |x, y, _, h| (y, h - 1 - x),
        7 => |x, y, w, h| (w - 1 - y, h - 1 - x),
        8 => |x, y, w, _| (w - 1 - y, x),
        _ => return (pixels, size),
    };
    let mut out = vec![[0.0; 4]; pixels.len()];
    (out.par_chunks_mut(new_width.max(1)).enumerate()).for_each(|(y, line)| {
        for (x, out) in line.iter_mut().enumerate() {
            let (column, row) = source(x, y, width, height);
            *out = pixels[row * width + column];
        }
    });
    (out, (new_width, new_height))
}

/// Where in a row of `size` values the one at `at` is, if past the border it is mirrored,
/// without repeating the value at the border: OpenCV's usual border.
fn mirrored(at: isize, size: usize) -> usize {
    let last = size as isize - 1;
    if last <= 0 {
        return 0;
    }
    let at = at.rem_euclid(2 * last);
    at.min(2 * last - at) as usize
}

#[cfg(test)]
#[path = "../tests/unit/filters.rs"]
mod tests;
