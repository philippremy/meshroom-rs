//! Pixels, as upstream's `readImage` returns them in the sRGB working color space.
//!
//! As upstream, this applies neither the orientation nor the color profile of a file.

use std::path::Path;

use image::{DynamicImage, ImageFormat, ImageReader};

use crate::{ColorConfig, Error, is_raw, linear};

/// Upstream's weights of red, green and blue (Rec. 709).
const WEIGHTS: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// TIFF's `ExtraSamples` tag, and its value for an alpha that the colors are not multiplied by.
const EXTRA_SAMPLES: exif::Tag = exif::Tag(exif::Context::Tiff, 338);
const UNASSOCIATED_ALPHA: u32 = 2;

/// A gray image with values from 0 to 1, row by row from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct GrayImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<f32>,
}

/// How upstream multiplies the colors of a file by its alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Alpha {
    /// The colors are already multiplied.
    Associated,
    /// PNG and WebP: in the stored integers, rounding.
    Stored,
    /// TIFF: after the conversion to float.
    Converted,
}

/// Reads an image as gray values. `colors` is only needed for linear images.
pub fn read_gray(path: &Path, colors: &ColorConfig) -> Result<GrayImage, Error> {
    if is_raw(path) {
        return Err(Error::Raw(path.to_owned()));
    }
    if is_exr(path)? {
        return linear::read_gray(path, colors);
    }
    let (image, alpha) = decode(path)?;
    gray(image, alpha).ok_or_else(|| Error::TwoChannels(path.to_owned()))
}

/// The pixels of a mask image that are not black.
#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    /// Row by row from the top.
    pub set: Vec<bool>,
}

/// Reads a mask as upstream does: converted to linear color space and rounded to 8 bits,
/// so that very dark pixels count as black.
pub fn read_mask(path: &Path, colors: &ColorConfig) -> Result<Mask, Error> {
    if is_raw(path) {
        return Err(Error::Raw(path.to_owned()));
    }
    // Whether an 8-bit value of a linear gray rounds to more than zero.
    let visible = |linear: f32| linear * 255.0 + 0.5 >= 1.0;
    if is_exr(path)? {
        let image = linear::read_gray(path, colors)?;
        return Ok(Mask {
            width: image.width,
            height: image.height,
            set: image
                .pixels
                .iter()
                .map(|&v| visible(to_linear(v)))
                .collect(),
        });
    }
    let (image, alpha) = decode(path)?;
    let channels = image.color().channel_count();
    if channels == 2 {
        return Err(Error::TwoChannels(path.to_owned()));
    }
    let set = image
        .to_rgba32f()
        .pixels()
        .map(|pixel| {
            let [r, g, b, a] = pixel.0;
            let a = if channels == 4 && alpha != Alpha::Associated {
                a
            } else {
                1.0
            };
            let linear = [r, g, b].map(|v| to_linear(v * a));
            visible(if channels == 1 {
                linear[0]
            } else {
                weigh(linear)
            })
        })
        .collect();
    Ok(Mask {
        width: image.width() as usize,
        height: image.height() as usize,
        set,
    })
}

/// The inverse of the sRGB transfer function.
fn to_linear(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn is_exr(path: &Path) -> Result<bool, Error> {
    let reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|source| Error::io(path, source))?;
    Ok(reader.format() == Some(ImageFormat::OpenExr))
}

/// Decodes any format but EXR, and says how its colors relate to its alpha.
fn decode(path: &Path) -> Result<(DynamicImage, Alpha), Error> {
    let mut reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|source| Error::io(path, source))?;
    let format = reader.format();
    // Panoramas and large TIFFs exceed the default limit.
    reader.no_limits();
    let image = reader.decode().map_err(|source| Error::Decode {
        path: path.to_owned(),
        source,
    })?;
    let alpha = match format {
        Some(ImageFormat::Png | ImageFormat::WebP) => Alpha::Stored,
        Some(ImageFormat::Tiff) if image.color().has_alpha() && unassociated(path)? => {
            Alpha::Converted
        }
        _ => Alpha::Associated,
    };
    Ok((image, alpha))
}

/// Whether a TIFF file says that its colors are not multiplied by its alpha.
fn unassociated(path: &Path) -> Result<bool, Error> {
    let file = std::fs::File::open(path).map_err(|source| Error::io(path, source))?;
    let exif = exif::Reader::new()
        .continue_on_error(true)
        .read_from_container(&mut std::io::BufReader::new(file))
        .or_else(|error| error.distill_partial_result(|_| {}));
    Ok(exif.ok().is_some_and(|exif| {
        exif.get_field(EXTRA_SAMPLES, exif::In::PRIMARY)
            .and_then(|field| field.value.get_uint(0))
            == Some(UNASSOCIATED_ALPHA)
    }))
}

/// The gray values of a decoded image, or `None` for gray with alpha, which upstream refuses.
fn gray(image: DynamicImage, alpha: Alpha) -> Option<GrayImage> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let pixels = match image {
        DynamicImage::ImageLuma8(image) => luma(image.as_raw(), u8::MAX.into()),
        DynamicImage::ImageLuma16(image) => luma(image.as_raw(), u16::MAX.into()),
        DynamicImage::ImageRgb8(image) => rgb(image.as_raw(), u8::MAX.into()),
        DynamicImage::ImageRgb16(image) => rgb(image.as_raw(), u16::MAX.into()),
        DynamicImage::ImageRgb32F(image) => rgb(image.as_raw(), 1.0),
        DynamicImage::ImageRgba8(image) => rgba(image.as_raw(), u8::MAX.into(), alpha),
        DynamicImage::ImageRgba16(image) => rgba(image.as_raw(), u16::MAX.into(), alpha),
        DynamicImage::ImageRgba32F(image) => rgba(image.as_raw(), 1.0, alpha),
        _ => return None,
    };
    Some(GrayImage {
        width,
        height,
        pixels,
    })
}

// Upstream converts an integer sample by multiplying with the reciprocal of its maximum, and its
// arm64 build fuses the multiplications and additions of the weighted sum. Both are reproduced
// here so that the values are equal to the last bit.

fn luma<T: Copy + Into<f32>>(samples: &[T], max: f32) -> Vec<f32> {
    let unit = 1.0 / max;
    samples.iter().map(|&v| v.into() * unit).collect()
}

pub(crate) fn weigh([r, g, b]: [f32; 3]) -> f32 {
    b.mul_add(WEIGHTS[2], g.mul_add(WEIGHTS[1], r * WEIGHTS[0]))
}

fn rgb<T: Copy + Into<f32>>(samples: &[T], max: f32) -> Vec<f32> {
    let unit = 1.0 / max;
    samples
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| weigh(p.map(|v| v.into() * unit)))
        .collect()
}

fn rgba<T: Copy + Into<f32>>(samples: &[T], max: f32, alpha: Alpha) -> Vec<f32> {
    let unit = 1.0 / max;
    samples
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let a = p[3].into() * unit;
            weigh([0, 1, 2].map(|c| {
                let value = p[c].into() * unit;
                match alpha {
                    Alpha::Associated => value,
                    Alpha::Stored => (value * a).mul_add(max, 0.5).floor() * unit,
                    Alpha::Converted => value * a,
                }
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use image::{GrayAlphaImage, GrayImage as Luma, Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    fn first(image: impl Into<DynamicImage>, alpha: Alpha) -> f32 {
        gray(image.into(), alpha).unwrap().pixels[0]
    }

    #[test]
    fn weighs_colors_and_keeps_gray() {
        let red = RgbImage::from_pixel(1, 1, Rgb([255, 0, 0]));
        assert_eq!(first(red, Alpha::Associated), WEIGHTS[0]);
        let level = Luma::from_pixel(1, 1, image::Luma([51]));
        assert_eq!(first(level, Alpha::Associated), 51.0 * (1.0 / 255.0));
    }

    #[test]
    fn multiplies_colors_by_alpha_as_the_format_requires() {
        let pixel = || RgbaImage::from_pixel(1, 1, Rgba([101, 101, 101, 100]));
        let unit = 1.0f32 / 255.0;
        let level = |value: f32| weigh([value; 3]);
        assert_eq!(first(pixel(), Alpha::Associated), level(101.0 * unit));
        // 101 * 100 / 255 = 39.6, which the stored integers round to 40.
        assert_eq!(first(pixel(), Alpha::Stored), level(40.0 * unit));
        assert_eq!(
            first(pixel(), Alpha::Converted),
            level((101.0 * unit) * (100.0 * unit))
        );
    }

    #[test]
    fn refuses_gray_with_alpha() {
        let image = DynamicImage::from(GrayAlphaImage::new(1, 1));
        assert_eq!(gray(image, Alpha::Associated), None);
    }
}
