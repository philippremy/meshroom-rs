//! Images as SAM 3 looks at them: a square, the right way up.

use std::path::Path;

use anyhow::Result;
use av_image::{ColorConfig, Filter, color_space, read_rgba_in, read_spec, resize_with};
use plugin_neural::orientation::Orientation;

use crate::sam3::IMAGE_SIDE;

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
    let orientation = Orientation::of(&read_spec(path)?.metadata);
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
        values.extend(orientation.upright(&plane, (side, side)));
    }
    Ok(Picture {
        size: (width, height),
        orientation,
        values,
    })
}
