//! Writing images, so far those of one channel as depth maps are: EXR, with attributes in the
//! header.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use exr::meta::attribute::{AttributeValue, Text};
use exr::meta::header::standard_names;
use exr::prelude::{
    AnyChannel, AnyChannels, Blocks, Compression, Encoding, FlatSamples, Image, Layer,
    LayerAttributes, LineOrder, WritableImage, f16,
};

use crate::Error;

/// The value of one header attribute.
#[derive(Debug, Clone, PartialEq)]
pub enum Attribute {
    Text(String),
    Int(i32),
    Float(f32),
    /// A vector of 3, or a 3x3 or 4x4 matrix row by row, in double precision.
    Doubles(Vec<f64>),
}

/// How the values are stored.
#[derive(Debug, Clone, Copy)]
pub enum Storage {
    Float,
    Half,
}

/// The attributes OpenImageIO puts into an EXR header for an image's metadata, which holds
/// everything as text: some names are changed, and it drops those EXR wants as numbers.
pub fn exr_attributes(metadata: &BTreeMap<String, String>) -> BTreeMap<String, Attribute> {
    /// Prefixes that name a file format other than EXR, whose metadata stays behind.
    const FORMATS: [&str; 18] = [
        "bmp", "cineon", "dpx", "fits", "gif", "heif", "hdr", "jpeg", "jpeg2000", "jpg", "png",
        "psd", "raw", "targa", "tga", "tif", "tiff", "webp",
    ];
    let mut attributes = BTreeMap::new();
    for (name, value) in metadata {
        let renamed = match name.as_str() {
            "DateTime" => "capDate",
            "ImageDescription" | "description" => "comments",
            "Copyright" => "owner",
            // Numbers to EXR, which a text does not become; and names it keeps to itself.
            "worldtocamera"
            | "worldtoNDC"
            | "worldtoscreen"
            | "PixelAspectRatio"
            | "XResolution"
            | "ExposureTime"
            | "FNumber"
            | "YResolution"
            | "planarconfig"
            | "type"
            | "tiles"
            | "chunkCount"
            | "maxSamplesPerPixel"
            | "channels"
            | "compression"
            | "Compression"
            | "dataWindow"
            | "displayWindow"
            | "lineOrder"
            | "pixelAspectRatio"
            | "screenWindowCenter"
            | "screenWindowWidth"
            | "acesImageContainerFlag" => continue,
            _ => name,
        };
        let prefix = renamed.split_once(':').map(|(prefix, _)| prefix);
        if value.is_empty()
            || prefix.is_some_and(|p| {
                p.eq_ignore_ascii_case("oiio")
                    || p.eq_ignore_ascii_case("ICCProfile")
                    || FORMATS.iter().any(|f| p.eq_ignore_ascii_case(f))
            })
        {
            continue;
        }
        // Some readers take an EXR's `version` for a number.
        let value = match value.parse() {
            Ok(number) if renamed == "version" => Attribute::Int(number),
            _ => Attribute::Text(value.clone()),
        };
        attributes.insert(renamed.to_owned(), value);
    }
    attributes
}

/// Writes an image of one channel, `Y`, row by row from the top, zip compressed by scan line.
/// The file takes its name only when complete.
pub fn write_exr_channel(
    path: &Path,
    (width, height): (usize, usize),
    values: &[f32],
    storage: Storage,
    attributes: &BTreeMap<String, Attribute>,
) -> Result<(), Error> {
    assert_eq!(values.len(), width * height);
    write_exr_channels(
        path,
        (width, height),
        vec![("Y", samples(values.iter().copied(), storage))],
        attributes,
    )
}

/// Writes an image of three channels, `R`, `G` and `B`, from values row by row, three per pixel.
pub fn write_exr_rgb(
    path: &Path,
    (width, height): (usize, usize),
    values: &[f32],
    storage: Storage,
    attributes: &BTreeMap<String, Attribute>,
) -> Result<(), Error> {
    assert_eq!(values.len(), width * height * 3);
    let channel = |k: usize| samples(values.iter().skip(k).step_by(3).copied(), storage);
    write_exr_channels(
        path,
        (width, height),
        vec![("R", channel(0)), ("G", channel(1)), ("B", channel(2))],
        attributes,
    )
}

fn samples(values: impl Iterator<Item = f32>, storage: Storage) -> FlatSamples {
    match storage {
        Storage::Float => FlatSamples::F32(values.collect()),
        Storage::Half => FlatSamples::F16(values.map(f16::from_f32).collect()),
    }
}

fn write_exr_channels(
    path: &Path,
    (width, height): (usize, usize),
    channels: Vec<(&str, FlatSamples)>,
    attributes: &BTreeMap<String, Attribute>,
) -> Result<(), Error> {
    // EXR's texts are bytes; OpenImageIO puts UTF-8 there.
    let text = |s: &str| Text::from_slice_unchecked(s.as_bytes());
    let mut header = LayerAttributes::default();
    for (name, value) in attributes {
        let value = match value {
            Attribute::Text(s) => AttributeValue::Text(text(s)),
            Attribute::Int(n) => AttributeValue::I32(*n),
            Attribute::Float(n) => AttributeValue::F32(*n),
            Attribute::Doubles(numbers) => AttributeValue::Custom {
                kind: text(match numbers.len() {
                    3 => "v3d",
                    9 => "m33d",
                    16 => "m44d",
                    count => panic!("no attribute of {count} doubles"),
                }),
                bytes: numbers.iter().flat_map(|n| n.to_le_bytes()).collect(),
            },
        };
        // The standard names that hold text have fields of their own. The others cannot be
        // given as custom attributes, and OpenImageIO drops those it gets as text, too.
        match (name.as_str(), value) {
            ("capDate", AttributeValue::Text(value)) => header.capture_date = Some(value),
            ("owner", AttributeValue::Text(value)) => header.owner = Some(value),
            ("comments", AttributeValue::Text(value)) => header.comments = Some(value),
            (name, _) if standard_names::ALL.contains(&name.as_bytes()) => {}
            (name, value) => {
                header.other.insert(text(name), value);
            }
        }
    }
    let layer = Layer::new(
        (width, height),
        header,
        Encoding {
            compression: Compression::ZIP1,
            blocks: Blocks::ScanLines,
            line_order: LineOrder::Increasing,
        },
        AnyChannels::sort(
            channels
                .into_iter()
                .map(|(name, samples)| AnyChannel::new(name, samples))
                .collect(),
        ),
    );

    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let temporary = path.with_file_name(format!("{stem}.{}.exr", std::process::id()));
    let written = Image::from_layer(layer)
        .write()
        .to_file(&temporary)
        .map_err(|source| Error::Write {
            path: path.to_owned(),
            source,
        })
        .and_then(|()| {
            fs::rename(&temporary, path).map_err(|error| Error::Write {
                path: path.to_owned(),
                source: error.into(),
            })
        });
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_becomes_attributes_as_openimageio_names_them() {
        let metadata = [
            ("DateTime", "2017:07:18 15:31:37"),
            ("Exif:FocalLength", "3.99"),
            ("XResolution", "72"),
            ("jpeg:subsampling", "4:2:0"),
            ("version", "7"),
            ("Software", ""),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .into();
        let got = exr_attributes(&metadata);
        let text = |s: &str| Attribute::Text(s.to_owned());
        assert_eq!(
            got.into_iter().collect::<Vec<_>>(),
            [
                ("Exif:FocalLength".to_owned(), text("3.99")),
                ("capDate".to_owned(), text("2017:07:18 15:31:37")),
                ("version".to_owned(), Attribute::Int(7)),
            ]
        );
    }
}
