//! Images as Depth Anything 3 looks at them: small, the right way up, with sides that are
//! multiples of its patches.

use std::path::Path;

use anyhow::Result;
use av_image::{ColorConfig, Filter, color_space, read_rgba_in, read_spec, resize_with};
use plugin_neural::orientation::Orientation;
use rayon::prelude::*;

use crate::network::PATCH;

/// The mean and the spread of the images it was trained with: red, green and blue.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];

/// An image to estimate the depth of.
pub struct Picture {
    /// Its size as stored.
    pub size: (usize, usize),
    /// The size it was made smaller to, as stored.
    pub small: (usize, usize),
    pub orientation: Orientation,
    /// For [`crate::network::Network::depth`], the right way up.
    pub values: Vec<f32>,
}

/// The size an image is resized to, with `longest` pixels on its longer side, more or less.
/// `aspect` is how much wider than high its pixels are.
pub fn small_size(size: (usize, usize), aspect: f64, longest: usize) -> (usize, usize) {
    let (width, height) = (size.0 as f64 * aspect, size.1 as f64);
    let scale = longest as f64 / width.max(height);
    // As the reference does it: first to whole pixels, then to the nearest multiple.
    let side = |length: f64| {
        let pixels = (length * scale).round() as usize;
        ((pixels + PATCH / 2) / PATCH).max(1) * PATCH
    };
    (side(width), side(height))
}

/// Reads an image as the reference does: in sRGB, of 8 bits.
pub fn read(path: &Path, aspect: f64, longest: usize, colors: &ColorConfig) -> Result<Picture> {
    let image = read_rgba_in(path, color_space("sRGB").unwrap_or("sRGB"), colors)?;
    let orientation = Orientation::of(&read_spec(path)?.metadata);
    let size = (image.width, image.height);
    let bytes: Vec<f32> = (image.pixels.iter())
        .flat_map(|p| [p[0], p[1], p[2]])
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).round())
        .collect();
    drop(image);
    let small = small_size(size, aspect, longest);
    let pixels = if small.0 <= size.0 && small.1 <= size.1 {
        average(&bytes, size, small)
    } else {
        resize_with(
            &bytes,
            size.0,
            size.1,
            3,
            small.0,
            small.1,
            Filter::Triangle,
        )
    };
    let mut values = Vec::with_capacity(pixels.len());
    for channel in 0..3 {
        let plane: Vec<f32> = (pixels[channel..].iter().step_by(3))
            .map(|v| (v.round() / 255.0 - MEAN[channel]) / SPREAD[channel])
            .collect();
        values.extend(orientation.upright(&plane, small));
    }
    Ok(Picture {
        size,
        small,
        orientation,
        values,
    })
}

/// Makes an image of three channels smaller: each new pixel is the average of the area it
/// covers, as with OpenCV's `INTER_AREA`, which the reference uses.
fn average(pixels: &[f32], size: (usize, usize), small: (usize, usize)) -> Vec<f32> {
    let (rows, columns) = (areas(size.1, small.1), areas(size.0, small.0));
    let mut out = vec![0.0; small.0 * small.1 * 3];
    out.par_chunks_mut(small.0 * 3)
        .zip(&rows)
        .for_each(|(line, (top, heights))| {
            for (pixel, (left, widths)) in line.as_chunks_mut::<3>().0.iter_mut().zip(&columns) {
                for (y, height) in heights.iter().enumerate() {
                    let start = ((top + y) * size.0 + left) * 3;
                    let row = pixels[start..start + widths.len() * 3].as_chunks::<3>().0;
                    for (from, width) in row.iter().zip(widths) {
                        for (sum, value) in pixel.iter_mut().zip(from) {
                            *sum += value * height * width;
                        }
                    }
                }
            }
        });
    out
}

/// Of each of `to` new pixels in a line of `from`: the first old one, and how much of it that
/// one and those after it are.
fn areas(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = from as f64 / to as f64;
    let area = |i: usize| {
        let (start, end) = (i as f64 * scale, (i + 1) as f64 * scale);
        let first = start as usize;
        let last = (end.ceil() as usize).clamp(first + 1, from);
        let share = |at: usize| (end.min((at + 1) as f64) - start.max(at as f64)).max(0.0) / scale;
        (first, (first..last).map(|at| share(at) as f32).collect())
    };
    (0..to).map(area).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_are_multiples_of_patches() {
        assert_eq!(small_size((5712, 4284), 1.0, 504), (504, 378));
        assert_eq!(small_size((4284, 5712), 1.0, 504), (378, 504));
        // 283.5 rounds to 284, which is nearer to 280 than to 294.
        assert_eq!(small_size((1920, 1080), 1.0, 504), (504, 280));
        // Exactly between two, it is the larger, as in the reference.
        assert_eq!(small_size((504, 371), 1.0, 504), (504, 378));
        // An anamorphic image is seen as wide as it is.
        assert_eq!(small_size((1000, 1000), 2.0, 504), (504, 252));
        assert_eq!(small_size((10_000, 10), 1.0, 504), (504, 14));
    }

    #[test]
    fn new_pixels_are_averages_of_areas() {
        let line: Vec<f32> = (0..5).flat_map(|i| [i as f32, 1.0, 10.0]).collect();
        let small = average(&line, (5, 1), (2, 1));
        // 0, 1 and half of 2; half of 2, 3 and 4.
        let expected = [0.8, 1.0, 10.0, 3.2, 1.0, 10.0];
        for (a, b) in small.iter().zip(expected) {
            assert!((a - b).abs() < 1e-5, "{small:?}");
        }
        for (from, to) in [(5712, 378), (1080, 280), (7, 7)] {
            for (first, shares) in areas(from, to) {
                assert!(first + shares.len() <= from);
                assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-4);
            }
        }
    }
}
