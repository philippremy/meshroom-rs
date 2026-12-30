//! Images the right way up, as networks have to see them.

use std::collections::BTreeMap;

/// How the camera was held, as EXIF numbers it: from 1, the right way up, to 8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Orientation(u8);

impl Orientation {
    pub fn new(number: i32) -> Self {
        let number = u8::try_from(number).ok();
        Self(number.filter(|n| (1..=8).contains(n)).unwrap_or(1))
    }

    /// What an image's metadata says, or the right way up.
    pub fn of(metadata: &BTreeMap<String, String>) -> Self {
        let number = ["Orientation", "Exif:Orientation"]
            .iter()
            .find_map(|name| metadata.get(*name)?.trim().parse().ok());
        Self::new(number.unwrap_or(1))
    }

    /// The width and height of an image of this size once it is turned, one way or the other.
    pub fn turned(self, (width, height): (usize, usize)) -> (usize, usize) {
        if self.0 >= 5 {
            (height, width)
        } else {
            (width, height)
        }
    }

    /// Which pixel of a stored image of `size` is seen at `x`, `y` when it is shown the right
    /// way up.
    fn stored(self, (x, y): (usize, usize), (width, height): (usize, usize)) -> (usize, usize) {
        match self.0 {
            2 => (width - 1 - x, y),
            3 => (width - 1 - x, height - 1 - y),
            4 => (x, height - 1 - y),
            5 => (y, x),
            6 => (y, height - 1 - x),
            7 => (width - 1 - y, height - 1 - x),
            8 => (width - 1 - y, x),
            _ => (x, y),
        }
    }

    /// Turns an image, stored with this `size`, the right way up.
    pub fn upright<T: Copy>(self, stored: &[T], size: (usize, usize)) -> Vec<T> {
        let width = self.turned(size).0.max(1);
        let pixel = |i: usize| {
            let (x, y) = self.stored((i % width, i / width), size);
            stored[y * size.0 + x]
        };
        (0..stored.len()).map(pixel).collect()
    }

    /// Turns an image from the right way up to how it is stored, with this `size`.
    pub fn as_stored<T: Copy>(self, upright: &[T], size: (usize, usize)) -> Vec<T> {
        let width = self.turned(size).0.max(1);
        let mut out = upright.to_vec();
        for (i, &value) in upright.iter().enumerate() {
            let (x, y) = self.stored((i % width, i / width), size);
            out[y * size.0 + x] = value;
        }
        out
    }
}

#[cfg(test)]
#[path = "../tests/unit/orientation.rs"]
mod tests;
