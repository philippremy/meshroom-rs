//! An overview of the pictures of a panorama, laid out as they were taken.

use av_image::RgbImage;
use rayon::prelude::*;

/// Between the pictures, and around them.
const SPACE: usize = 10;

/// How a picture has to be turned to be upright.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    None,
    /// By a quarter, clockwise.
    Right,
    Half,
    Left,
}

impl Turn {
    /// Of the EXIF orientation. Mirrored ones are left as they are.
    pub fn from_exif(orientation: Option<i32>) -> Self {
        match orientation {
            Some(3) => Self::Half,
            Some(6) => Self::Right,
            Some(8) => Self::Left,
            _ => Self::None,
        }
    }
}

pub struct Picture<T> {
    pub image: T,
    pub width: usize,
    pub height: usize,
    pub turn: Turn,
}

impl<T> Picture<T> {
    /// The width and height once upright, scaled.
    fn size(&self, scale: f64) -> (usize, usize) {
        let scaled = |size: usize| ((size as f64 * scale) as usize).max(1);
        let (width, height) = (scaled(self.width), scaled(self.height));
        match self.turn {
            Turn::Left | Turn::Right => (height, width),
            Turn::None | Turn::Half => (width, height),
        }
    }
}

/// Lays out rows of pictures, each centred, with none larger than `largest` on either side.
/// `read` gives a picture's pixels. `None` if there are none.
pub fn build<T: Sync, E: Send>(
    rows: &[Vec<Picture<T>>],
    largest: usize,
    read: impl Fn(&T) -> Result<RgbImage, E> + Sync,
) -> Result<Option<RgbImage>, E> {
    let sides = rows.iter().flatten().map(|p| p.width.max(p.height));
    let Some(side) = sides.max().filter(|&side| side > 0) else {
        return Ok(None);
    };
    let scale = largest as f64 / side as f64;
    let measure = |row: &[Picture<T>]| {
        let sizes = row.iter().map(|p| p.size(scale));
        sizes.fold((SPACE, 0), |(width, height), (w, h)| {
            (width + w + SPACE, height.max(h))
        })
    };
    let measured: Vec<_> = rows.iter().map(|row| measure(row)).collect();
    let width = measured.iter().map(|m| m.0).max().unwrap_or(0);
    let height = SPACE + measured.iter().map(|m| m.1 + SPACE).sum::<usize>();

    let mut places = Vec::new();
    let mut top = SPACE;
    for (row, (row_width, row_height)) in rows.iter().zip(measured) {
        let mut left = (width - row_width) / 2 + SPACE;
        for picture in row {
            places.push((picture, left, top));
            left += picture.size(scale).0 + SPACE;
        }
        top += row_height + SPACE;
    }
    // A few at a time, as each is read in full.
    let mut sheet = vec![[0u8; 3]; width * height];
    for places in places.chunks(rayon::current_num_threads().clamp(1, 8)) {
        let small: Vec<RgbImage> = places
            .par_iter()
            .map(|(picture, ..)| Ok(shrink(&read(&picture.image)?, picture, scale)))
            .collect::<Result<_, E>>()?;
        for (small, (_, left, top)) in small.iter().zip(places) {
            for (y, line) in small.pixels.chunks(small.width).enumerate() {
                let at = (top + y) * width + left;
                sheet[at..at + small.width].copy_from_slice(line);
            }
        }
    }
    Ok(Some(RgbImage {
        width,
        height,
        pixels: sheet,
    }))
}

/// The picture upright, at the size it has on the sheet, by its nearest pixels.
fn shrink<T>(image: &RgbImage, picture: &Picture<T>, scale: f64) -> RgbImage {
    let (width, height) = picture.size(scale);
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            // Between 0 and 1, in the upright picture and then in the stored one.
            let u = (x as f64 + 0.5) / width as f64;
            let v = (y as f64 + 0.5) / height as f64;
            let (u, v) = match picture.turn {
                Turn::None => (u, v),
                Turn::Right => (v, 1.0 - u),
                Turn::Half => (1.0 - u, 1.0 - v),
                Turn::Left => (1.0 - v, u),
            };
            let column = ((u * image.width as f64) as usize).min(image.width - 1);
            let row = ((v * image.height as f64) as usize).min(image.height - 1);
            pixels.push(image.pixels[row * image.width + column]);
        }
    }
    RgbImage {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_upright_and_in_rows() {
        // Red above, blue below; left half darker.
        let image = |_: &()| {
            let pixels = (0..40 * 20)
                .map(|k| {
                    let (x, y) = (k % 40, k / 40);
                    let light = if x < 20 { 100 } else { 200 };
                    if y < 10 { [light, 0, 0] } else { [0, 0, light] }
                })
                .collect();
            Ok::<_, std::convert::Infallible>(RgbImage {
                width: 40,
                height: 20,
                pixels,
            })
        };
        let picture = |turn| Picture {
            image: (),
            width: 40,
            height: 20,
            turn,
        };
        let rows = [
            vec![picture(Turn::None), picture(Turn::Right)],
            vec![picture(Turn::Left)],
        ];
        let sheet = build(&rows, 40, image).unwrap().unwrap();
        assert_eq!((sheet.width, sheet.height), (90, 110));
        let at = |x: usize, y: usize| sheet.pixels[y * 90 + x];
        assert_eq!((at(12, 12), at(48, 28)), ([100, 0, 0], [0, 0, 200]));
        // Turned clockwise, what was at the left is above, and what was above at the right.
        assert_eq!((at(78, 12), at(62, 48)), ([100, 0, 0], [0, 0, 200]));
        // The other way, what was above is at the left and what was at the right above.
        assert_eq!((at(36, 62), at(52, 98)), ([200, 0, 0], [0, 0, 100]));
        assert_eq!(at(5, 5), [0, 0, 0]);
        assert!(build(&[], 40, image).unwrap().is_none());
    }
}
