//! Finding checkerboards in images: distorted, blurred, partly hidden, of any size.
//!
//! Corners are the strongest responses of a Hessian filter on the image at several sizes, kept if
//! black and white alternate around them. Boards grow from pairs of neighbours, corner by corner,
//! while their rows and columns stay even, and boards that share corners are merged.
//!
//! Positions are in pixels from the image's corner, so the middle of the first pixel is at 0.5.
//!
//! After Geiger et al., "Automatic camera and range sensor calibration using a single shot", with
//! corner filters by Chen, Liu, Abdulrahman, Bok and ROCHADE.

mod board;
mod corners;
mod draw;
mod file;
mod grow;
mod merge;
mod nested;

use av_image::{Filter, RgbImage, resize_with};
use nalgebra::Vector2;

pub use board::Board;
pub use file::Error;

/// A corner where four squares meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub position: Vector2<f64>,
    /// The unit directions of the two edges that cross there, zero if they were not found.
    pub directions: [Vector2<f64>; 2],
    /// The size of the image it was found in, relative to the full one: the larger, the better
    /// it is.
    pub scale: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// How many times to halve the image, counting the full size.
    pub levels: usize,
    /// How many corners two nested boards must share to be joined.
    pub consensus: usize,
    /// In pixels, how far around it a corner's response must be the strongest.
    pub peak_radius: usize,
    /// Whether boards of growing squares are nested around the middle of the image.
    pub nested: bool,
    /// Whether to grow a board from every corner, not only from those in no board yet.
    pub all_seeds: bool,
    /// Whether to look in an image twice the size.
    pub double_size: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            levels: 2,
            consensus: 5,
            peak_radius: 7,
            nested: false,
            all_seeds: true,
            double_size: false,
        }
    }
}

/// What was found in an image.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checkerboards {
    pub corners: Vec<Corner>,
    pub boards: Vec<Board>,
}

impl Checkerboards {
    /// The boards in an image whose pixels are `aspect` times as wide as high.
    pub fn detect(image: &RgbImage, aspect: f64, settings: &Settings) -> Self {
        if aspect == 1.0 && !settings.double_size {
            return Self::detect_square(image, settings);
        }
        // The detector wants square pixels.
        let factor = if settings.double_size { 2.0 } else { 1.0 };
        let width = (image.width as f64 * factor) as usize;
        let height = (image.height as f64 * factor / aspect) as usize;
        let resized = resize(image, width, height);
        let mut found = Self::detect_square(&resized, settings);
        let back = Vector2::new(
            image.width as f64 / width as f64,
            image.height as f64 / height as f64,
        );
        for corner in &mut found.corners {
            corner.position.component_mul_assign(&back);
        }
        found
    }

    fn detect_square(image: &RgbImage, settings: &Settings) -> Self {
        let gray = corners::Gray::of(image);
        let corners = corners::find(&gray, settings.levels, settings.peak_radius);
        tracing::debug!("found {} corners", corners.len());

        let boards = grow::grow(&corners, settings.all_seeds);
        tracing::debug!("built {} checkerboards", boards.len());
        let mut boards = merge::merge(boards, &corners);
        tracing::debug!("{} checkerboards after merging", boards.len());
        boards.retain(|board| merge::is_plausible(board, &corners));
        // Only now, as without them a board that is none may look like one.
        for board in &mut boards {
            *board = merge::without_strangers(board, &corners);
        }
        boards.retain(|board| board.corners().count() >= grow::SMALLEST);
        tracing::debug!("{} checkerboards after filtering", boards.len());

        if settings.nested {
            let size = Vector2::new(image.width as f64, image.height as f64);
            boards = nested::group(boards, &corners, size, settings.consensus);
        }
        Self { corners, boards }
    }

    /// How good an image is for a calibration: the corners of its largest board, and the smaller
    /// part how well they were seen.
    pub fn score(&self) -> f64 {
        let score = |board: &Board| {
            let scales: Vec<f64> = (board.corners())
                .map(|(.., corner)| self.corners[corner as usize].scale)
                .collect();
            let count = scales.len() as f64;
            if scales.is_empty() {
                0.0
            } else {
                count + scales.iter().sum::<f64>() / count
            }
        };
        self.boards.iter().map(score).fold(0.0, f64::max)
    }
}

fn resize(image: &RgbImage, width: usize, height: usize) -> RgbImage {
    // As OpenImageIO chooses.
    let filter = if width > image.width || height > image.height {
        Filter::BlackmanHarris
    } else {
        Filter::Lanczos3
    };
    let values: Vec<f32> = (image.pixels.as_flattened().iter())
        .map(|&v| f32::from(v))
        .collect();
    let values = resize_with(&values, image.width, image.height, 3, width, height, filter);
    let bytes = |pixel: &[f32; 3]| pixel.map(|v| (v + 0.5).clamp(0.0, 255.0) as u8);
    RgbImage {
        width,
        height,
        pixels: values.as_chunks::<3>().0.iter().map(bytes).collect(),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checkerboard/mod.rs"]
mod tests;
