//! How images are written: `--storageDataType` and the options for the compression, and what is in the
//! header of an EXR file.

use std::collections::BTreeMap;

use av_image::{Attribute, Packing, Storage, exr_attributes};
use rayon::prelude::*;

/// The formats that can be written.
pub const EXTENSIONS: [&str; 6] = ["exr", "jpg", "jpeg", "png", "tif", "tiff"];
/// What JPEG files get without `--jpegCompress`: what OpenImageIO does if not told a quality.
pub const BEST_JPEG: u8 = 98;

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

/// The attributes of an EXR file for these metadata, and the pixel aspect ratio.
pub fn header(metadata: BTreeMap<String, String>) -> (BTreeMap<String, Attribute>, f32) {
    let ratio = match metadata.get("PixelAspectRatio") {
        None => 1.0,
        Some(text) => match text.trim().parse::<f32>() {
            Ok(ratio) if ratio.is_finite() && ratio > 0.0 => ratio,
            _ => {
                tracing::warn!("The pixel aspect ratio '{text}' is not valid and not written.");
                1.0
            }
        },
    };
    let metadata: BTreeMap<String, String> = metadata
        .into_iter()
        .map(|(name, value)| {
            // Other names like this would be taken for a part of a RAW file and dropped.
            if name.starts_with("raw") {
                (format!("AliceVision:{name}"), value)
            } else {
                (name, value)
            }
        })
        .collect();
    let mut attributes = exr_attributes(&metadata);
    // These are numbers in EXR files.
    for name in ["ExposureTime", "FNumber", "XResolution"] {
        if let Some(value) = metadata.get(name).and_then(|v| v.parse::<f32>().ok()) {
            attributes.insert(name.to_owned(), Attribute::Float(value));
        }
    }
    (attributes, ratio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_become_attributes() {
        let of = |pairs: &[(&str, &str)]| {
            header(
                pairs
                    .iter()
                    .map(|(a, b)| ((*a).into(), (*b).into()))
                    .collect(),
            )
        };
        let (attributes, ratio) = of(&[
            ("PixelAspectRatio", "1.5"),
            ("raw:flip", "3"),
            ("ExposureTime", "0.01"),
        ]);
        assert_eq!(ratio, 1.5);
        assert!(attributes.contains_key("AliceVision:raw:flip"));
        assert!(matches!(attributes["ExposureTime"], Attribute::Float(v) if v == 0.01));
        assert_eq!(of(&[("PixelAspectRatio", "wide")]).1, 1.0);
    }
}
