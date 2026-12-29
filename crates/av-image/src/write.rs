//! Writing images, so far those of one channel as depth maps are: EXR, with attributes in the
//! header.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use exr::block::writer::ChunksWriter;
use exr::block::{BlockIndex, UncompressedBlock};
use exr::image::write::layers::WritableLayers;
use exr::math::Vec2;
use exr::meta::attribute::IntegerBounds;
use exr::meta::attribute::{AttributeValue, Text};
use exr::meta::header::standard_names;
use exr::prelude::{
    AnyChannel, AnyChannels, Blocks, Compression, Encoding, FlatSamples, Image, Layer,
    LayerAttributes, LineOrder, f16,
};
use rayon::prelude::*;

use crate::pixels::to_srgb;
use crate::{Error, Packing};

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

/// Where the part of an image that is stored lies in the image's whole, the display window:
/// both in pixels of the image, from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Windows {
    /// The position of the stored part's first pixel.
    pub data_origin: (i32, i32),
    /// The position of the whole's first pixel, and its size.
    pub display_origin: (i32, i32),
    pub display_size: (usize, usize),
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
            | "acesImageContainerFlag"
            | "Exif:LensSpecification" => continue,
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
        Look::default(),
        None,
    )
}

/// Writes an image of whole numbers, such as which view each pixel is taken from, in one
/// channel, `Y`.
pub fn write_exr_labels(
    path: &Path,
    (width, height): (usize, usize),
    values: Vec<u32>,
) -> Result<(), Error> {
    assert_eq!(values.len(), width * height);
    let channels = vec![("Y", FlatSamples::U32(values))];
    write_exr_channels(
        path,
        (width, height),
        channels,
        &BTreeMap::new(),
        Look::default(),
        None,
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
        Look::default(),
        None,
    )
}

/// Writes an image of four channels, `R`, `G`, `B` and `A`, from pixels row by row. With
/// `windows`, the stored part may be only a piece of the image, or reach beyond it.
pub fn write_exr_rgba(
    path: &Path,
    (width, height): (usize, usize),
    pixels: &[[f32; 4]],
    storage: Storage,
    attributes: &BTreeMap<String, Attribute>,
    windows: Option<Windows>,
) -> Result<(), Error> {
    let look = Look {
        windows,
        ..Look::default()
    };
    write_exr_pixels(path, (width, height), pixels, 4, storage, attributes, look)
}

/// What of a file is not its samples.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    pub windows: Option<Windows>,
    pub packing: Packing,
    pub pixel_aspect_ratio: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            windows: None,
            packing: Packing::Zips,
            pixel_aspect_ratio: 1.0,
        }
    }
}

/// Writes an image of the first 1, 3 or 4 of each pixel's values: `Y`, or `R`, `G`, `B` and
/// `A`.
pub(crate) fn write_exr_pixels(
    path: &Path,
    (width, height): (usize, usize),
    pixels: &[[f32; 4]],
    count: usize,
    storage: Storage,
    attributes: &BTreeMap<String, Attribute>,
    look: Look,
) -> Result<(), Error> {
    assert_eq!(pixels.len(), width * height);
    // The samples are made a line at a time while the file is written; the channels given
    // here only say what they are. The file lists them by name: A, B, G, R.
    let placeholder = |name| {
        (
            name,
            match storage {
                Storage::Float => FlatSamples::F32(Vec::new()),
                Storage::Half => FlatSamples::F16(Vec::new()),
            },
        )
    };
    let lines = move |y: usize, line: &mut Vec<u8>| {
        let row = &pixels[y * width..(y + 1) * width];
        for k in (0..count).rev() {
            match storage {
                Storage::Float => line.extend(row.iter().flat_map(|p| p[k].to_ne_bytes())),
                Storage::Half => {
                    line.extend(row.iter().flat_map(|p| f16::from_f32(p[k]).to_ne_bytes()));
                }
            }
        }
    };
    write_exr_channels(
        path,
        (width, height),
        match count {
            1 => vec![placeholder("Y")],
            _ => (["R", "G", "B", "A"].into_iter().take(count))
                .map(placeholder)
                .collect(),
        },
        attributes,
        look,
        Some(&lines),
    )
}

/// Makes the bytes of the line `y` of an image: the samples of each channel in turn.
type LineSource<'a> = dyn Fn(usize, &mut Vec<u8>) + Sync + 'a;

fn samples(values: impl Iterator<Item = f32>, storage: Storage) -> FlatSamples {
    match storage {
        Storage::Float => FlatSamples::F32(values.collect()),
        Storage::Half => FlatSamples::F16(values.map(f16::from_f32).collect()),
    }
}

/// The layer of an image with these channels and attributes.
pub(crate) fn layer(
    (width, height): (usize, usize),
    channels: Vec<(&str, FlatSamples)>,
    attributes: &BTreeMap<String, Attribute>,
    windows: Option<Windows>,
    compression: Compression,
) -> Layer<AnyChannels<FlatSamples>> {
    // EXR's texts are bytes; OpenImageIO puts UTF-8 there.
    let text = |s: &str| Text::from_slice_unchecked(s.as_bytes());
    let mut header = LayerAttributes::default();
    if let Some(windows) = windows {
        header.layer_position = Vec2(windows.data_origin.0, windows.data_origin.1);
    }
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
    Layer::new(
        (width, height),
        header,
        Encoding {
            compression,
            blocks: Blocks::ScanLines,
            line_order: LineOrder::Increasing,
        },
        AnyChannels::sort(
            channels
                .into_iter()
                .map(|(name, samples)| AnyChannel::new(name, samples))
                .collect(),
        ),
    )
}

/// Where a file is written until it is complete.
pub(crate) fn temporary(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}.{}.exr", std::process::id()))
}

fn write_exr_channels(
    path: &Path,
    size: (usize, usize),
    channels: Vec<(&str, FlatSamples)>,
    attributes: &BTreeMap<String, Attribute>,
    look: Look,
    lines: Option<&LineSource>,
) -> Result<(), Error> {
    let compression = look.packing.compression();
    let layer = layer(size, channels, attributes, look.windows, compression);
    let temporary = temporary(path);
    let mut image = Image::from_layer(layer);
    image.attributes.pixel_aspect = look.pixel_aspect_ratio;
    if let Some(windows) = look.windows {
        image.attributes.display_window = IntegerBounds::new(
            Vec2(windows.display_origin.0, windows.display_origin.1),
            Vec2(windows.display_size.0, windows.display_size.1),
        );
    }
    let written = write_blocks(&image, &temporary, lines)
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

/// Writes an image of scan lines, like the library's own writer does, but
/// with the lines taken from the samples and compressed on all threads of the current rayon
/// pool: the library does it on threads of its own, and on one in effect, for it prepares
/// the lines one after the other.
fn write_blocks(
    image: &Image<Layer<AnyChannels<FlatSamples>>>,
    path: &Path,
    lines: Option<&LineSource>,
) -> exr::error::UnitResult {
    let layer = &image.layer_data;
    let (width, height) = (layer.size.width(), layer.size.height());
    let headers = layer.infer_headers(&image.attributes);
    let channels = &layer.channel_data.list;

    let file = fs::File::create(path)?;
    exr::block::write(
        std::io::BufWriter::new(file),
        headers,
        true,
        |meta, chunk_writer| {
            // Lines are compressed a batch at a time, which bounds what is held.
            const BATCH: usize = 256;
            let together = layer.encoding.compression.scan_lines_per_block();
            let finish = |y: usize, data: Vec<u8>| {
                UncompressedBlock {
                    index: BlockIndex {
                        layer: 0,
                        pixel_position: Vec2(0, y),
                        pixel_size: Vec2(width, together.min(height - y)),
                        level: Vec2(0, 0),
                    },
                    data,
                }
                .compress_to_chunk(&meta.headers)
            };
            for first in (0..height).step_by(BATCH) {
                let blocks: Vec<usize> = (first..(first + BATCH).min(height))
                    .step_by(together)
                    .collect();
                let chunks = (blocks.par_iter())
                    .map(|&top| {
                        let mut data = Vec::new();
                        for y in top..(top + together).min(height) {
                            if let Some(lines) = lines {
                                lines(y, &mut data);
                                continue;
                            }
                            for channel in channels {
                                let at = y * width..(y + 1) * width;
                                match &channel.sample_data {
                                    FlatSamples::F16(v) => {
                                        data.extend(v[at].iter().flat_map(|s| s.to_ne_bytes()));
                                    }
                                    FlatSamples::F32(v) => {
                                        data.extend(v[at].iter().flat_map(|s| s.to_ne_bytes()));
                                    }
                                    FlatSamples::U32(v) => {
                                        data.extend(v[at].iter().flat_map(|s| s.to_ne_bytes()));
                                    }
                                }
                            }
                        }
                        finish(top, data)
                    })
                    .collect::<exr::error::Result<Vec<_>>>()?;
                for (top, chunk) in blocks.into_iter().zip(chunks) {
                    chunk_writer.write_chunk(top / together, chunk)?;
                }
            }
            Ok(())
        },
    )
}

/// Writes an image of three channels of 8 bits, PNG or JPEG by the extension (quality 90, no
/// subsampling of the colours), from values between 0 and 1, three per pixel, row by row from
/// the top: each rounded to the nearest of 255 steps.
pub fn write_rgb8(
    path: &Path,
    (width, height): (usize, usize),
    values: &[f32],
) -> Result<(), Error> {
    assert_eq!(values.len(), width * height * 3);
    let bytes: Vec<u8> = values
        .iter()
        .map(|&v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
        .collect();
    let failed = |source| Error::Decode {
        path: path.to_owned(),
        source,
    };
    let is_jpeg = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    if is_jpeg {
        let file =
            std::fs::File::create(path).map_err(|e| failed(image::ImageError::IoError(e)))?;
        let mut encoder =
            image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 90);
        encoder
            .encode(
                &bytes,
                width as u32,
                height as u32,
                image::ExtendedColorType::Rgb8,
            )
            .map_err(failed)
    } else {
        image::RgbImage::from_raw(width as u32, height as u32, bytes)
            .expect("the buffer has the size of the image")
            .save(path)
            .map_err(failed)
    }
}

/// Writes an image of linear colors and an alpha channel as OpenImageIO does, by the extension:
/// `jpg` in sRGB with 8 bits (quality 90, no subsampling of the colors) and without the alpha,
/// `png` in sRGB with 16 bits, any other, such as `tif`, linear as it is. Without metadata.
pub fn write_rgba(
    path: &Path,
    (width, height): (usize, usize),
    pixels: &[[f32; 4]],
) -> Result<(), Error> {
    assert_eq!(pixels.len(), width * height);
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    if extension != "jpg" && extension != "png" {
        return write_plain(path, (width, height), pixels, 4, JPEG_QUALITY);
    }
    // The colors are taken to be multiplied by the alpha, but for one of 0.
    let encoded: Vec<[f32; 4]> = (pixels.par_iter())
        .map(|&[r, g, b, alpha]| {
            let scale = if alpha == 0.0 { 1.0 } else { alpha };
            let [r, g, b] = [r, g, b].map(|v| to_srgb(v / scale) * scale);
            [r, g, b, alpha]
        })
        .collect();
    write_plain(path, (width, height), &encoded, 4, JPEG_QUALITY)
}

const JPEG_QUALITY: u8 = 90;

/// Writes the first 1, 3 or 4 of each pixel's values as OpenImageIO does, by the extension:
/// JPEG with 8 bits and without an alpha, PNG with 16 bits, any other, such as TIFF, as they
/// are. Colors with an alpha are multiplied by it; PNG has them without. Without metadata.
pub(crate) fn write_plain(
    path: &Path,
    (width, height): (usize, usize),
    pixels: &[[f32; 4]],
    count: usize,
    jpeg_quality: u8,
) -> Result<(), Error> {
    use image::{ExtendedColorType, ImageError};

    assert_eq!(pixels.len(), width * height);
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    let own = format!("{}.{}", std::process::id(), extension.to_string_lossy());
    let temporary = path.with_extension(own);
    let steps = |v: f32, most: f32| v.clamp(0.0, 1.0) * most + 0.5;
    let (across, down) = (width as u32, height as u32);

    let written = if extension == "jpg" || extension == "jpeg" {
        let colors = count.min(3);
        let bytes: Vec<u8> = (pixels.par_iter())
            .flat_map_iter(|p| p[..colors].iter().map(|&v| steps(v, 255.0) as u8))
            .collect();
        let kind = if colors == 1 {
            ExtendedColorType::L8
        } else {
            ExtendedColorType::Rgb8
        };
        let file = fs::File::create(&temporary).map_err(ImageError::IoError);
        file.and_then(|file| {
            let file = std::io::BufWriter::new(file);
            image::codecs::jpeg::JpegEncoder::new_with_quality(file, jpeg_quality.clamp(1, 100))
                .encode(&bytes, across, down, kind)
        })
    } else if extension == "png" {
        let values: Vec<u16> = (pixels.par_iter())
            .flat_map_iter(|p| {
                let alpha = if count == 4 && p[3] != 0.0 { p[3] } else { 1.0 };
                let [r, g, b, a] = *p;
                let p = [r / alpha, g / alpha, b / alpha, a];
                p.into_iter().take(count).map(|v| steps(v, 65535.0) as u16)
            })
            .collect();
        let kind = match count {
            1 => ExtendedColorType::L16,
            3 => ExtendedColorType::Rgb16,
            _ => ExtendedColorType::Rgba16,
        };
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
        image::save_buffer(&temporary, &bytes, across, down, kind)
    } else {
        // `image` has no gray one in floats.
        let channels = count.max(3);
        let bytes: Vec<u8> = (pixels.iter())
            .flat_map(|p| {
                let p = if count == 1 { [p[0]; 4] } else { *p };
                p.into_iter().take(channels).flat_map(f32::to_ne_bytes)
            })
            .collect();
        let kind = if channels == 3 {
            ExtendedColorType::Rgb32F
        } else {
            ExtendedColorType::Rgba32F
        };
        image::save_buffer(&temporary, &bytes, across, down, kind)
    };
    let moved = written.and_then(|()| fs::rename(&temporary, path).map_err(ImageError::IoError));
    moved.map_err(|error| {
        let _ = fs::remove_file(&temporary);
        Error::Write {
            path: path.to_owned(),
            source: std::io::Error::other(error).into(),
        }
    })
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

    #[test]
    fn linear_colors_are_stored_as_each_format_has_them() {
        let dir = std::env::current_dir().unwrap().join("../../tmp/test-rgba");
        fs::create_dir_all(&dir).unwrap();
        // Half gray, the same at half the alpha, the same without any, and more than white.
        let gray = 0.214_041f32;
        let pixels = [(gray, 1.0), (gray / 2.0, 0.5), (gray, 0.0), (2.0, 1.0)]
            .map(|(color, alpha)| [color, color, color, alpha]);
        let open = |extension: &str, repeat: usize| {
            let path = dir.join(format!("colors.{extension}"));
            // Blocks of a color, which JPEG keeps.
            let row: Vec<_> = pixels.iter().flat_map(|&p| vec![p; repeat]).collect();
            write_rgba(&path, (4 * repeat, repeat), &row.repeat(repeat)).unwrap();
            image::open(&path).unwrap()
        };
        let png = open("png", 1).into_rgba16();
        let png: Vec<[u16; 4]> = png.pixels().map(|p| p.0).collect();
        assert!(png[..3].iter().all(|p| p[0].abs_diff(32768) < 3), "{png:?}");
        assert_eq!([png[0][3], png[1][3], png[2][3]], [65535, 32768, 0]);
        assert_eq!(png[3], [65535; 4]);
        let jpg = open("jpg", 16).into_rgb8();
        let jpg = [8, 24, 40, 56].map(|x| jpg.get_pixel(x, 8).0[0]);
        for (found, meant) in jpg.into_iter().zip([128u8, 64, 128, 255]) {
            assert!(found.abs_diff(meant) <= 1, "{jpg:?}");
        }
        let tif = open("tif", 1).into_rgba32f();
        assert_eq!(tif.as_raw().as_slice(), pixels.as_flattened());
    }

    #[test]
    fn rgba_with_windows_reads_back_as_written() {
        let dir = std::env::current_dir().unwrap().join("../../tmp/test-rgba");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("windows.exr");
        let pixels: Vec<[f32; 4]> = (0..12)
            .map(|i| [i as f32, 0.5, 2.0, if i % 2 == 0 { 1.0 } else { 0.0 }])
            .collect();
        let windows = Windows {
            data_origin: (0, 0),
            display_origin: (-2, -1),
            display_size: (3, 2),
        };
        write_exr_rgba(
            &path,
            (4, 3),
            &pixels,
            Storage::Half,
            &BTreeMap::new(),
            Some(windows),
        )
        .unwrap();
        let image = crate::read_linear_rgba(&path, &crate::ColorConfig::empty()).unwrap();
        assert_eq!((image.width, image.height), (4, 3));
        assert_eq!(image.pixels, pixels);
        std::fs::remove_file(&path).unwrap();
    }
}
