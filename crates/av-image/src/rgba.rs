//! Images as upstream's `readImage` returns them for a request of linear RGBA floats.

use std::path::Path;

use image::DynamicImage;

use crate::color::NO_CONVERSION;
use crate::linear::{read_stored, stored_space};
use crate::pixels::{Alpha, decode, is_exr};
use crate::{ColorConfig, Error, is_raw, metadata, raw};

/// An image of red, green, blue and alpha, row by row from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct RgbaImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f32; 4]>,
}

/// Reads an image of any readable format as linear red, green, blue and alpha, the way
/// upstream does for a request of that: converted from the color space the file says it is in
/// (sRGB if it does not say, except for EXR, which is linear), with gray repeated and an
/// opaque alpha added where the file has none. Orientation and color profiles are not applied.
pub fn read_linear_rgba(path: &Path, colors: &ColorConfig) -> Result<RgbaImage, Error> {
    read_rgba_in(path, "linear", colors)
}

/// The same in the color space `target`, a name `color_space` gives.
pub fn read_rgba_in(path: &Path, target: &str, colors: &ColorConfig) -> Result<RgbaImage, Error> {
    let convertible = |space: &str| {
        !space.eq_ignore_ascii_case(target) && !target.eq_ignore_ascii_case(NO_CONVERSION)
    };
    if is_raw(path) {
        let image = raw::develop(path)?;
        let mut pixels: Vec<[f32; 4]> = (image.pixels.iter())
            .map(|&[r, g, b]| [r, g, b, 1.0])
            .collect();
        if convertible("linear") {
            colors.convert(
                path,
                "linear",
                target,
                image.width,
                image.height,
                &mut pixels,
            )?;
        }
        return Ok(RgbaImage {
            width: image.width,
            height: image.height,
            pixels,
        });
    }
    let (width, height, mut pixels, has_alpha, space) = if is_exr(path)? {
        let stored = read_stored(path)?;
        let space = stored_space(path, |name| colors.has(name))?;
        let has_alpha = stored.channels == 4;
        let mut pixels = stored.pixels;
        if !has_alpha {
            pixels.iter_mut().for_each(|p| p[3] = 1.0);
        }
        (stored.width, stored.height, pixels, has_alpha, space)
    } else {
        let (image, alpha) = decode(path)?;
        let (width, height) = (image.width() as usize, image.height() as usize);
        let has_alpha = image.color().has_alpha();
        let pixels =
            rgba_values(image, alpha).ok_or_else(|| Error::TwoChannels(path.to_owned()))?;
        (width, height, pixels, has_alpha, file_space(path, colors)?)
    };

    if convertible(&space) {
        // As OpenImageIO, convert colors that are not multiplied by their alpha.
        let divisor = |a: f32| if a >= f32::MIN_POSITIVE { a } else { 1.0 };
        if has_alpha {
            for p in &mut pixels {
                let a = divisor(p[3]);
                p[..3].iter_mut().for_each(|v| *v /= a);
            }
        }
        colors.convert(path, &space, target, width, height, &mut pixels)?;
        if has_alpha {
            for p in &mut pixels {
                let a = divisor(p[3]);
                p[..3].iter_mut().for_each(|v| *v *= a);
            }
        }
    }
    Ok(RgbaImage {
        width,
        height,
        pixels,
    })
}

/// The color space a file other than EXR says its values are in: what its attributes name,
/// else sRGB. A name the configuration does not know counts as sRGB.
fn file_space(path: &Path, colors: &ColorConfig) -> Result<String, Error> {
    let attributes = metadata::read(path)?.metadata;
    let named = |key: &str| {
        attributes
            .iter()
            .find(|(name, _)| name.contains(key))
            .map(|(_, value)| value.as_str())
    };
    Ok(named("AliceVision:ColorSpace")
        .or_else(|| named(":workPlateColourSpace"))
        .or_else(|| named("oiio:ColorSpace"))
        .filter(|name| {
            name.eq_ignore_ascii_case("linear")
                || name.eq_ignore_ascii_case("srgb")
                || colors.has(name)
        })
        .unwrap_or("sRGB")
        .to_owned())
}

/// The values of a decoded image as red, green, blue and alpha from 0 to 1, with the colors
/// multiplied by alpha as upstream's reader does for the format. `None` for gray with alpha.
fn rgba_values(image: DynamicImage, alpha: Alpha) -> Option<Vec<[f32; 4]>> {
    // An integer sample is multiplied with the reciprocal of its maximum, as upstream does.
    fn integers<T: Copy + Into<f32>>(
        samples: &[T],
        max: f32,
        channels: usize,
        alpha: Alpha,
    ) -> Vec<[f32; 4]> {
        let unit = 1.0 / max;
        samples
            .chunks_exact(channels)
            .map(|p| {
                let value = |c: usize| p[c].into() * unit;
                match channels {
                    1 => [value(0), value(0), value(0), 1.0],
                    3 => [value(0), value(1), value(2), 1.0],
                    _ => {
                        let a = value(3);
                        let color = |c: usize| match alpha {
                            Alpha::Associated => value(c),
                            Alpha::Stored => (value(c) * a).mul_add(max, 0.5).floor() * unit,
                            Alpha::Converted => value(c) * a,
                        };
                        [color(0), color(1), color(2), a]
                    }
                }
            })
            .collect()
    }
    Some(match image {
        DynamicImage::ImageLuma8(i) => integers(i.as_raw(), 255.0, 1, alpha),
        DynamicImage::ImageLuma16(i) => integers(i.as_raw(), 65535.0, 1, alpha),
        DynamicImage::ImageRgb8(i) => integers(i.as_raw(), 255.0, 3, alpha),
        DynamicImage::ImageRgb16(i) => integers(i.as_raw(), 65535.0, 3, alpha),
        DynamicImage::ImageRgba8(i) => integers(i.as_raw(), 255.0, 4, alpha),
        DynamicImage::ImageRgba16(i) => integers(i.as_raw(), 65535.0, 4, alpha),
        DynamicImage::ImageRgb32F(i) => i
            .as_raw()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| [p[0], p[1], p[2], 1.0])
            .collect(),
        DynamicImage::ImageRgba32F(i) => i
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let a = p[3];
                let color = |c: usize| match alpha {
                    Alpha::Converted => p[c] * a,
                    _ => p[c],
                };
                [color(0), color(1), color(2), a]
            })
            .collect(),
        _ => return None,
    })
}
