//! Maps of one value per pixel: depth, similarity and the like, as `depthMapEstimation` writes
//! them.

use std::path::Path;

use exr::prelude::{FlatSamples, ReadChannels, ReadLayers, read};

use crate::Error;

/// An image of one channel.
#[derive(Debug, Clone, PartialEq)]
pub struct Map {
    pub width: usize,
    pub height: usize,
    /// Row by row from the top.
    pub values: Vec<f32>,
}

/// Reads an EXR image of one channel, of any name, as it is stored.
pub fn read_exr_map(path: &Path) -> Result<Map, Error> {
    let (width, height, samples) = read_channel(path)?;
    let values = match samples {
        FlatSamples::F16(v) => v.iter().map(|v| v.to_f32()).collect(),
        FlatSamples::F32(v) => v,
        FlatSamples::U32(v) => v.iter().map(|&v| v as f32 / u32::MAX as f32).collect(),
    };
    Ok(Map {
        width,
        height,
        values,
    })
}

/// Reads an EXR image of one channel of whole numbers: its width, height and values.
pub fn read_exr_labels(path: &Path) -> Result<(usize, usize, Vec<u32>), Error> {
    match read_channel(path)? {
        (width, height, FlatSamples::U32(values)) => Ok((width, height, values)),
        _ => Err(Error::NotLabels(path.to_owned())),
    }
}

fn read_channel(path: &Path) -> Result<(usize, usize, FlatSamples), Error> {
    let image = read()
        .no_deep_data()
        .largest_resolution_level()
        .all_channels()
        .first_valid_layer()
        .all_attributes()
        .from_file(path)
        .map_err(|source| Error::Exr {
            path: path.to_owned(),
            source,
        })?;
    let layer = image.layer_data;
    let (width, height) = (layer.size.width(), layer.size.height());
    let mut channels = layer.channel_data.list.into_iter();
    let (Some(channel), None) = (channels.next(), channels.next()) else {
        return Err(Error::Channels(path.to_owned()));
    };
    if channel.sampling.0 != 1 || channel.sampling.1 != 1 {
        return Err(Error::Channels(path.to_owned()));
    }
    Ok((width, height, channel.sample_data))
}

/// Writes an 8-bit gray PNG, row by row from the top.
pub fn write_png_gray(
    path: &Path,
    (width, height): (usize, usize),
    values: &[u8],
) -> Result<(), Error> {
    assert_eq!(values.len(), width * height);
    image::GrayImage::from_raw(width as u32, height as u32, values.to_vec())
        .expect("the buffer has the size of the image")
        .save(path)
        .map_err(|source| Error::Decode {
            path: path.to_owned(),
            source,
        })
}

/// An image of one channel of 8-bit values.
#[derive(Debug, Clone, PartialEq)]
pub struct Map8 {
    pub width: usize,
    pub height: usize,
    pub values: Vec<u8>,
}

/// Reads a PNG as gray values, as they are stored.
pub fn read_png_gray(path: &Path) -> Result<Map8, Error> {
    let image = image::open(path)
        .map_err(|source| Error::Decode {
            path: path.to_owned(),
            source,
        })?
        .into_luma8();
    Ok(Map8 {
        width: image.width() as usize,
        height: image.height() as usize,
        values: image.into_raw(),
    })
}

impl Map {
    /// The image blurred with the kernel OpenImageIO makes for `make_kernel("gaussian", size,
    /// size)` and applies with `convolve`: a square of odd size around each pixel, weights from
    /// a Gaussian that ends at half the size, summed in single precision, and edges repeated.
    pub fn gaussian(&self, size: f32) -> Map {
        use rayon::prelude::*;

        // The kernel: its width is the size rounded up to odd.
        let width = (size.ceil() as i32).max(1) | 1;
        let radius = width / 2;
        let inverse = 2.0 / size;
        let mut kernel = Vec::with_capacity((width * width) as usize);
        for y in -radius..=radius {
            for x in -radius..=radius {
                kernel.push(gauss(x as f32 * inverse) * gauss(y as f32 * inverse));
            }
        }
        // The kernel is normalised when it is made, and again when it is used.
        let sum = kernel.iter().fold(0.0f32, |s, k| s + k);
        if sum != 0.0 {
            kernel.iter_mut().for_each(|k| *k /= sum);
        }
        let scale = 1.0 / kernel.iter().fold(0.0f32, |s, k| s + k);

        let (w, h) = (self.width as i32, self.height as i32);
        let mut values = vec![0.0f32; self.values.len()];
        values
            .par_chunks_mut(self.width.max(1))
            .enumerate()
            .for_each(|(y, row)| {
                for (x, out) in row.iter_mut().enumerate() {
                    let mut sum = 0.0f32;
                    let mut k = kernel.iter();
                    for ky in -radius..=radius {
                        let sy = (y as i32 + ky).clamp(0, h - 1) as usize;
                        for kx in -radius..=radius {
                            let sx = (x as i32 + kx).clamp(0, w - 1) as usize;
                            sum += k.next().copied().unwrap_or(0.0)
                                * self.values[sy * self.width + sx];
                        }
                    }
                    *out = scale * sum;
                }
            });
        Map {
            width: self.width,
            height: self.height,
            values,
        }
    }
}

/// OpenImageIO's `gaussian` filter, which ends at a distance of 1.
pub(crate) fn gauss(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        fast_exp(-2.0 * (x * x))
    } else {
        0.0
    }
}

/// OpenImageIO's `fast_exp` for floats, a polynomial of `2^x`. The constants are written as
/// there.
#[allow(clippy::excessive_precision)]
fn fast_exp(x: f32) -> f32 {
    let x = x * (1.0 / std::f64::consts::LN_2) as f32;
    let x = x.clamp(-126.0, 126.0);
    let m = x as i32;
    let x = x - m as f32;
    let x = 1.0 - (1.0 - x);
    let mut r = 1.33336498402e-3f32;
    for c in [
        9.810352697968e-3f32,
        5.551834031939e-2,
        0.2401793301105,
        0.693144857883,
        1.0,
    ] {
        r = x * r + c;
    }
    f32::from_bits(r.to_bits().wrapping_add((m as u32) << 23))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fast_exponential_is_close() {
        for x in [-3.0f32, -0.5, 0.0, 0.7, 2.0] {
            let got = fast_exp(x);
            assert!(
                (got - x.exp()).abs() <= 1e-5 * x.exp().max(1.0),
                "{x}: {got}"
            );
        }
    }

    #[test]
    fn blurring_keeps_a_constant_image() {
        let map = Map {
            width: 7,
            height: 5,
            values: vec![0.25; 35],
        };
        let blurred = map.gaussian(10.0);
        assert!(blurred.values.iter().all(|v| (v - 0.25).abs() < 1e-6));
    }
}
