//! Camera RAW files, developed as upstream does by default (`LibRawWhiteBalancing`): balanced
//! for the camera's white, demosaiced, and converted to linear light with sRGB's primaries,
//! without any exposure correction and not turned as their metadata says.
//!
//! Upstream uses LibRaw. This uses rawler, which is under the LGPL-2.1 and so only there with
//! the feature `lgpl`; without it, every file is refused.

use std::path::Path;

use crate::{Error, ImageSpec, RgbImage};

/// Linear colors from 0 to 1, row by row from the top.
pub(crate) struct Developed {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f32; 3]>,
}

/// The picture the camera stored in a RAW file, if there is one: quick to read, but it can be
/// smaller than the image, or show a little more or less of it. Not turned as the metadata
/// says.
pub fn read_raw_preview(path: &Path) -> Result<Option<RgbImage>, Error> {
    imp::preview(path)
}

pub(crate) fn spec(path: &Path) -> Result<ImageSpec, Error> {
    imp::spec(path)
}

/// How a RAW file is developed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawOptions {
    /// What the light is multiplied by, from 0.25 to 8. What gets brighter than white is cut.
    pub exposure: f32,
    /// Makes the image so bright that a hundredth of its pixels is white.
    pub auto_bright: bool,
}

impl Default for RawOptions {
    fn default() -> Self {
        Self {
            exposure: 1.0,
            auto_bright: false,
        }
    }
}

pub(crate) fn develop(path: &Path, options: RawOptions) -> Result<Developed, Error> {
    let options = RawOptions {
        exposure: options.exposure.clamp(0.25, 8.0),
        ..options
    };
    let mut image = imp::develop(path, options)?;
    if options.auto_bright {
        brighten(&mut image.pixels);
    }
    Ok(image)
}

/// LibRaw's automatic brightness: the brightest of the three levels that a hundredth of the
/// pixels exceed, each in one color, becomes white.
fn brighten(pixels: &mut [[f32; 3]]) {
    use rayon::prelude::*;

    const LEVELS: usize = 0x2000;
    let level = |v: f32| ((v * 65535.0) as usize >> 3).min(LEVELS - 1);
    let most = (pixels.len() as f64 * 0.01) as u64;
    let white = (0..3)
        .map(|c| {
            let mut histogram = vec![0u64; LEVELS];
            pixels.iter().for_each(|p| histogram[level(p[c])] += 1);
            let mut total = 0;
            (33..LEVELS)
                .rev()
                .find(|&k| {
                    total += histogram[k];
                    total > most
                })
                .unwrap_or(32)
        })
        .max()
        .unwrap_or(LEVELS);
    let scale = 65535.0 / (white * 8) as f32;
    (pixels.par_iter_mut().flatten()).for_each(|v| *v = (*v * scale).min(1.0));
}

#[cfg(not(feature = "lgpl"))]
mod imp {
    use super::*;

    fn refuse<T>(path: &Path) -> Result<T, Error> {
        Err(Error::Raw {
            path: path.to_owned(),
            message: "this build leaves out the RAW decoder (the feature `lgpl`)".to_owned(),
        })
    }

    pub fn preview(path: &Path) -> Result<Option<RgbImage>, Error> {
        refuse(path)
    }

    pub fn spec(path: &Path) -> Result<ImageSpec, Error> {
        refuse(path)
    }

    pub fn develop(path: &Path, _: RawOptions) -> Result<Developed, Error> {
        refuse(path)
    }
}

#[cfg(feature = "lgpl")]
#[path = "raw/lgpl.rs"]
mod imp;
