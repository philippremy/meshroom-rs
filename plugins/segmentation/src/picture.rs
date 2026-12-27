//! Images as SAM 3 looks at them: a square, the right way up.

use std::path::Path;

use anyhow::Result;
use av_image::{ColorConfig, Filter, color_space, read_rgba_in, read_spec, resize_with};

use crate::sam3::IMAGE_SIDE;

/// How the camera was held, as EXIF numbers it: from 1, the right way up, to 8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Orientation(u8);

impl Orientation {
    pub fn new(number: i32) -> Self {
        Self(
            u8::try_from(number)
                .ok()
                .filter(|n| (1..=8).contains(n))
                .unwrap_or(1),
        )
    }

    /// Which pixel of a stored square image of side `n` is seen at `x`, `y` when it is shown
    /// the right way up.
    fn stored(self, (x, y): (usize, usize), n: usize) -> (usize, usize) {
        let (left, up) = (n - 1 - x, n - 1 - y);
        match self.0 {
            2 => (left, y),
            3 => (left, up),
            4 => (x, up),
            5 => (y, x),
            6 => (y, left),
            7 => (up, left),
            8 => (up, x),
            _ => (x, y),
        }
    }

    /// Turns a stored square image of side `n` the right way up.
    pub fn upright<T: Copy>(self, stored: &[T], n: usize) -> Vec<T> {
        let pixel = |i: usize| {
            let (x, y) = self.stored((i % n, i / n), n);
            stored[y * n + x]
        };
        (0..n * n).map(pixel).collect()
    }

    /// Turns a square image of side `n` from the right way up to how it is stored.
    pub fn as_stored<T: Copy>(self, upright: &[T], n: usize) -> Vec<T> {
        let mut out = upright.to_vec();
        for (i, &value) in upright.iter().enumerate() {
            let (x, y) = self.stored((i % n, i / n), n);
            out[y * n + x] = value;
        }
        out
    }
}

/// An image to segment.
pub struct Picture {
    /// Its size as stored.
    pub size: (usize, usize),
    pub orientation: Orientation,
    /// For [`crate::sam3::Sam3::image`].
    pub values: Vec<f32>,
}

/// Reads an image as upstream gives it to the model: in sRGB, of 8 bits, stretched to a square.
///
/// Being square, it is turned after it was made small, and pixels that are not square need
/// nothing of their own.
pub fn read(path: &Path, colors: &ColorConfig) -> Result<Picture> {
    let image = read_rgba_in(path, color_space("sRGB").unwrap_or("sRGB"), colors)?;
    let metadata = read_spec(path)?.metadata;
    let orientation = ["Orientation", "Exif:Orientation"]
        .iter()
        .find_map(|name| metadata.get(*name)?.trim().parse().ok());
    let orientation = Orientation::new(orientation.unwrap_or(1));
    // Cut to 8 bits, as upstream does.
    let bytes: Vec<f32> = (image.pixels.iter())
        .flat_map(|p| [p[0], p[1], p[2]])
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).floor())
        .collect();
    let (width, height) = (image.width, image.height);
    drop(image);
    let side = IMAGE_SIDE;
    let small = resize_with(&bytes, width, height, 3, side, side, Filter::Triangle);
    let mut values = Vec::with_capacity(3 * side * side);
    for channel in 0..3 {
        let plane: Vec<f32> = (small[channel..].iter().step_by(3))
            .map(|v| v.round().clamp(0.0, 255.0) / 255.0 * 2.0 - 1.0)
            .collect();
        values.extend(orientation.upright(&plane, side));
    }
    Ok(Picture {
        size: (width, height),
        orientation,
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_turned_and_back() {
        // Stored as    a b    and to be turned clockwise (6): c a, d b.
        //              c d
        let stored = ['a', 'b', 'c', 'd'];
        assert_eq!(
            Orientation::new(6).upright(&stored, 2),
            ['c', 'a', 'd', 'b']
        );
        assert_eq!(
            Orientation::new(8).upright(&stored, 2),
            ['b', 'd', 'a', 'c']
        );
        assert_eq!(
            Orientation::new(3).upright(&stored, 2),
            ['d', 'c', 'b', 'a']
        );
        let image: Vec<usize> = (0..25).collect();
        for number in 0..10 {
            let orientation = Orientation::new(number);
            let upright = orientation.upright(&image, 5);
            assert_eq!(orientation.as_stored(&upright, 5), image, "{number}");
        }
    }
}
