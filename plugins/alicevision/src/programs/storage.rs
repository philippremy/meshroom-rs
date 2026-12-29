//! `--storageDataType` and the options for the compression: how an EXR file is stored.

use av_image::{Packing, Storage};
use rayon::prelude::*;

/// Half precision's largest value.
const HALF_MAX: f32 = 65504.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageType {
    Float,
    Half,
    /// Half, with what does not fit cut to its range.
    HalfFinite,
    /// Half if everything fits.
    Auto,
}

impl StorageType {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name.to_ascii_lowercase().as_str() {
            "float" => Ok(Self::Float),
            "half" => Ok(Self::Half),
            "halffinite" => Ok(Self::HalfFinite),
            "auto" => Ok(Self::Auto),
            _ => Err("expected float, half, halfFinite or auto".to_owned()),
        }
    }

    /// Upstream's name for it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Float => "float",
            Self::Half => "half",
            Self::HalfFinite => "halfFinite",
            Self::Auto => "auto",
        }
    }

    /// How to store an image that is written before all of it is known, so without knowing
    /// whether everything fits.
    pub fn in_strips(self) -> Storage {
        match self {
            Self::Float | Self::Auto => Storage::Float,
            Self::Half | Self::HalfFinite => Storage::Half,
        }
    }

    /// Makes the values fit, and says how to store them.
    pub fn prepare(self, values: &mut [f32]) -> Storage {
        match self {
            Self::Float => Storage::Float,
            Self::Half => Storage::Half,
            Self::HalfFinite => {
                values
                    .par_iter_mut()
                    .for_each(|v| *v = v.clamp(-HALF_MAX, HALF_MAX));
                Storage::Half
            }
            Self::Auto => {
                if values.par_iter().any(|v| v.abs() > HALF_MAX) {
                    Storage::Float
                } else {
                    Storage::Half
                }
            }
        }
    }
}

/// Upstream's names of the ways to compress an EXR file.
pub const PACKINGS: [&str; 11] = [
    "none", "auto", "rle", "zip", "zips", "piz", "pxr24", "b44", "b44a", "dwaa", "dwab",
];

/// The way with this name, with a level for those that lose something. `None` for `auto`.
pub fn packing(name: &str, level: u32) -> Option<Packing> {
    Some(match name.to_ascii_lowercase().as_str() {
        "none" => Packing::None,
        "rle" => Packing::Rle,
        "zip" => Packing::Zip,
        "zips" => Packing::Zips,
        "piz" => Packing::Piz,
        "pxr24" => Packing::Pxr24,
        "b44" => Packing::B44,
        "b44a" => Packing::B44a,
        "dwaa" => Packing::Dwaa(level),
        "dwab" => Packing::Dwab(level),
        _ => return None,
    })
}
