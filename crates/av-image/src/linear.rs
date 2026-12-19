//! EXR pixels, converted to the sRGB working color space as upstream's `readImage` does it.

use std::path::Path;

use exr::prelude::{FlatSamples, ReadChannels, ReadLayers, read};

use crate::pixels::{byte, weigh};
use crate::{ColorConfig, Error, GrayImage, RgbImage, metadata};

/// The pixels of an EXR file in sRGB, as red, green, blue and alpha.
struct Srgb {
    width: usize,
    height: usize,
    /// The file has one channel, held in the first three.
    gray: bool,
    pixels: Vec<[f32; 4]>,
}

/// Reads an EXR image as gray values: the data window of its first part.
pub(crate) fn read_gray(path: &Path, colors: &ColorConfig) -> Result<GrayImage, Error> {
    let image = read_srgb(path, colors)?;
    Ok(GrayImage {
        width: image.width,
        height: image.height,
        pixels: image
            .pixels
            .iter()
            .map(
                |&[r, g, b, _]| {
                    if image.gray { r } else { weigh([r, g, b]) }
                },
            )
            .collect(),
    })
}

/// Reads an EXR image in 8-bit color.
pub(crate) fn read_rgb(path: &Path, colors: &ColorConfig) -> Result<RgbImage, Error> {
    let image = read_srgb(path, colors)?;
    Ok(RgbImage {
        width: image.width,
        height: image.height,
        pixels: image
            .pixels
            .iter()
            .map(|&[r, g, b, _]| [r, g, b].map(byte))
            .collect(),
    })
}

fn read_srgb(path: &Path, colors: &ColorConfig) -> Result<Srgb, Error> {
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
    let channels = &layer.channel_data.list;
    let find = |name: &str| {
        channels
            .iter()
            .find(|c| c.name.to_string().eq_ignore_ascii_case(name))
    };
    // The channels in the order R, G, B, A, or the only one.
    let chosen = match (find("R"), find("G"), find("B")) {
        (Some(r), Some(g), Some(b)) => [Some(r), Some(g), Some(b), find("A")]
            .into_iter()
            .flatten()
            .collect(),
        _ if channels.len() == 1 => vec![&channels[0]],
        _ if channels.len() == 2 => return Err(Error::TwoChannels(path.to_owned())),
        _ => return Err(Error::Channels(path.to_owned())),
    };
    if chosen
        .iter()
        .any(|c| c.sampling.0 != 1 || c.sampling.1 != 1)
    {
        return Err(Error::Channels(path.to_owned()));
    }
    let gray = chosen.len() == 1;

    let mut pixels = vec![[0.0f32; 4]; width * height];
    for (index, channel) in chosen.iter().enumerate() {
        let targets = pixels.iter_mut();
        match &channel.sample_data {
            FlatSamples::F16(v) => targets.zip(v).for_each(|(p, v)| p[index] = v.to_f32()),
            FlatSamples::F32(v) => targets.zip(v).for_each(|(p, v)| p[index] = *v),
            FlatSamples::U32(v) => {
                let unit = 1.0 / u32::MAX as f32;
                targets
                    .zip(v)
                    .for_each(|(p, v)| p[index] = *v as f32 * unit);
            }
        }
    }
    if gray {
        pixels.iter_mut().for_each(|p| *p = [p[0], p[0], p[0], 0.0]);
    }

    let attributes = metadata::read(path)?.metadata;
    let named = |key: &str| {
        attributes
            .iter()
            .find(|(name, _)| name.contains(key))
            .map(|(_, value)| value.as_str())
    };
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let space = source_space(
        named("AliceVision:ColorSpace").or_else(|| named(":workPlateColourSpace")),
        file_name,
        |name| colors.has(name),
    );
    if !space.eq_ignore_ascii_case("srgb") {
        // As OpenImageIO, convert colors that are not multiplied by their alpha.
        let alpha: Option<Vec<f32>> = (chosen.len() == 4).then(|| {
            let divisor = |a: f32| if a >= f32::MIN_POSITIVE { a } else { 1.0 };
            pixels.iter().map(|p| divisor(p[3])).collect()
        });
        if let Some(alpha) = &alpha {
            for (p, a) in pixels.iter_mut().zip(alpha) {
                p[..3].iter_mut().for_each(|v| *v /= a);
            }
        }
        colors.to_srgb(path, space, width, height, &mut pixels)?;
        if let Some(alpha) = &alpha {
            for (p, a) in pixels.iter_mut().zip(alpha) {
                p[..3].iter_mut().for_each(|v| *v *= a);
            }
        }
    }

    Ok(Srgb {
        width,
        height,
        gray,
        pixels,
    })
}

/// The color space of an EXR file: what its attributes name, else what its file name says, else
/// linear. A name that `known` rejects counts as linear.
fn source_space<'a>(
    attribute: Option<&'a str>,
    file_name: &str,
    known: impl Fn(&str) -> bool,
) -> &'a str {
    // The file rules of AliceVision's configuration.
    let by_name = || {
        let stem = file_name
            .strip_suffix(".exr")
            .or_else(|| file_name.strip_suffix(".EXR"))?;
        if stem.contains("acescg") || stem.contains("ACEScg") {
            Some("acescg")
        } else if stem.contains("aces") || stem.contains("ACES") {
            Some("aces2065-1")
        } else {
            None
        }
    };
    attribute
        .or_else(by_name)
        .filter(|name| name.eq_ignore_ascii_case("linear") || known(name))
        .unwrap_or("linear")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_color_space_from_the_attribute_then_the_file_name() {
        let any = |_: &str| true;
        assert_eq!(source_space(None, "image.exr", any), "linear");
        assert_eq!(source_space(None, "shot_ACEScg_1.exr", any), "acescg");
        assert_eq!(source_space(None, "aces.EXR", any), "aces2065-1");
        assert_eq!(source_space(None, "aces.Exr", any), "linear");
        assert_eq!(source_space(Some("sRGB"), "aces.exr", any), "sRGB");
        assert_eq!(
            source_space(Some("unheard of"), "a.exr", |_| false),
            "linear"
        );
    }
}
