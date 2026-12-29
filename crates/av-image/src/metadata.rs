//! The size and metadata of an image, under upstream's names.
//!
//! Upstream stores what OpenImageIO reports, and reads focal lengths and more back from that,
//! so names and number formats follow it. Read are: EXIF (JPEG, PNG, TIFF, WebP), the
//! resolution of JPEG, PNG and TIFF files, and the attributes of EXR files. Not read are XMP,
//! IPTC, maker notes, colour profiles and text comments.

pub(crate) mod exif_tags;
pub(crate) mod format;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use exr::meta::MetaData;
use exr::meta::attribute::AttributeValue;
use imagesize::ImageType;

use crate::{Error, heif, raw};
use format::{general, list};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImageSpec {
    /// In pixels, as stored: an orientation in the metadata is not applied.
    pub width: u64,
    pub height: u64,
    pub metadata: BTreeMap<String, String>,
}

/// Extensions of camera RAW files.
const RAW_EXTENSIONS: &[&str] = &[
    "3fr", "ari", "arw", "bay", "bmq", "cap", "cine", "cr2", "cr3", "crw", "cs1", "dc2", "dcr",
    "dng", "dsc", "erf", "fff", "iiq", "k25", "kdc", "mdc", "mef", "mos", "mrw", "nef", "nrw",
    "obm", "orf", "pef", "ptx", "pxn", "r3d", "raf", "raw", "rdc", "rw2", "rwl", "rwz", "sr2",
    "srf", "srw", "sti", "x3f",
];

/// Extensions of the image formats that are read.
const EXTENSIONS: &[&str] = &[
    "exr", "heic", "heif", "jfi", "jfif", "jif", "jpe", "jpeg", "jpg", "png", "tif", "tiff", "tx",
    "webp",
];

/// Extensions of image formats that upstream reads and this does not.
const UNREAD_EXTENSIONS: &[&str] = &[
    "bmp", "dpx", "gif", "hdr", "j2k", "jp2", "pbm", "pgm", "pnm", "ppm", "psd", "tga",
];

fn extension_of(path: &Path) -> Option<String> {
    Some(path.extension()?.to_str()?.to_ascii_lowercase())
}

pub fn is_raw(path: &Path) -> bool {
    extension_of(path).is_some_and(|e| RAW_EXTENSIONS.contains(&e.as_str()))
}

/// Whether the file name is one of a HEIF photo.
pub fn is_heif(path: &Path) -> bool {
    extension_of(path).is_some_and(|e| e == "heic" || e == "heif")
}

/// Whether the file name is one of an image, readable or not.
pub fn is_image(path: &Path) -> bool {
    is_raw(path) || extension_of(path).is_some_and(|e| EXTENSIONS.contains(&e.as_str()))
}

/// Whether the file name is one of an image in a format that is not read.
pub fn is_unread_image(path: &Path) -> bool {
    extension_of(path).is_some_and(|e| UNREAD_EXTENSIONS.contains(&e.as_str()))
}

/// Reads the size and metadata of an image, without its pixels.
pub fn read(path: &Path) -> Result<ImageSpec, Error> {
    // Many RAW formats look like TIFF, with a thumbnail as the first image.
    if is_raw(path) {
        return raw::spec(path);
    }
    let io_error = |source: io::Error| Error::io(path, source);
    let mut file = BufReader::new(File::open(path).map_err(io_error)?);
    let mut start = [0; 16];
    file.read_exact(&mut start).map_err(io_error)?;
    if heif::is_heif(&start) {
        let header = heif::header(path)?;
        let mut metadata = BTreeMap::new();
        file.rewind().map_err(io_error)?;
        add_exif(path, &mut file, &mut metadata);
        let orientation = header.orientation.to_exif().to_string();
        metadata.insert("Orientation".into(), orientation);
        return Ok(ImageSpec {
            width: header.width.into(),
            height: header.height.into(),
            metadata,
        });
    }
    let format = imagesize::image_type(&start).map_err(|e| Error::size(path, e))?;
    file.rewind().map_err(io_error)?;

    if format == ImageType::Exr {
        return exr_spec(path);
    }
    let (width, height) = crate::dimensions(path)?;
    let mut metadata = BTreeMap::new();
    match format {
        ImageType::Jpeg => {
            add_exif(path, &mut file, &mut metadata);
            file.rewind().map_err(io_error)?;
            let density = jfif_density(&mut file).map_err(io_error)?;
            jpeg_resolution(density, &mut metadata);
        }
        ImageType::Png => {
            file.rewind().map_err(io_error)?;
            png_resolution(&mut file, &mut metadata).map_err(io_error)?;
            file.rewind().map_err(io_error)?;
            // What the resolution chunk says takes precedence over EXIF.
            add_exif(path, &mut file, &mut metadata);
        }
        ImageType::Tiff => {
            add_exif(path, &mut file, &mut metadata);
            tiff_resolution(&mut metadata);
        }
        ImageType::Webp => add_exif(path, &mut file, &mut metadata),
        _ => return Err(Error::Unsupported(path.to_owned())),
    }
    Ok(ImageSpec {
        width,
        height,
        metadata,
    })
}

/// Adds what can be read of the EXIF block, if there is one.
fn add_exif(path: &Path, file: &mut (impl BufRead + Seek), into: &mut BTreeMap<String, String>) {
    let mut reader = exif::Reader::new();
    reader.continue_on_error(true);
    let result = reader.read_from_container(file).or_else(|error| {
        error.distill_partial_result(|errors| {
            for error in errors {
                tracing::debug!("{}: {error}", path.display());
            }
        })
    });
    match result {
        Ok(exif) => exif_tags::add(&exif, into),
        Err(exif::Error::NotFound(_)) => {}
        Err(error) => tracing::warn!("{}: unreadable EXIF data: {error}", path.display()),
    }
}

/// The unit and pixel densities of a JFIF header.
#[derive(Clone, Copy)]
struct Density {
    unit: u8,
    x: u16,
    y: u16,
}

/// What a JPEG file without such a header counts as having.
const NO_DENSITY: Density = Density {
    unit: 0,
    x: 1,
    y: 1,
};

fn jfif_density(file: &mut (impl Read + Seek)) -> io::Result<Density> {
    // Past the start of image marker.
    file.seek(SeekFrom::Start(2))?;
    loop {
        let mut head = [0; 4];
        if file.read_exact(&mut head).is_err() {
            return Ok(NO_DENSITY);
        }
        let [0xff, marker, high, low] = head else {
            return Ok(NO_DENSITY);
        };
        // The compressed image follows the start of scan marker.
        let length = u64::from(u16::from_be_bytes([high, low]));
        if marker == 0xda || length < 2 {
            return Ok(NO_DENSITY);
        }
        let mut skip = length - 2;
        if marker == 0xe0 && skip >= 12 {
            let mut data = [0; 12];
            file.read_exact(&mut data)?;
            skip -= 12;
            if data.starts_with(b"JFIF\0") {
                return Ok(Density {
                    unit: data[7],
                    x: u16::from_be_bytes([data[8], data[9]]),
                    y: u16::from_be_bytes([data[10], data[11]]),
                });
            }
        }
        file.seek(SeekFrom::Current(skip as i64))?;
    }
}

fn number(metadata: &BTreeMap<String, String>, key: &str) -> f32 {
    metadata
        .get(key)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

fn set(metadata: &mut BTreeMap<String, String>, key: &str, value: impl Into<String>) {
    metadata.insert(key.to_owned(), value.into());
}

fn jpeg_resolution(density: Density, metadata: &mut BTreeMap<String, String>) {
    let mut x = number(metadata, "XResolution");
    let mut y = number(metadata, "YResolution");
    if density.x != 0 && density.y != 0 {
        x = f32::from(density.x);
        y = f32::from(density.y);
        // A density of 1 gives only the shape of the pixels, not a resolution.
        if x > 1.0 && y > 1.0 {
            set(metadata, "XResolution", general(x.into()));
            set(metadata, "YResolution", general(y.into()));
        }
    }
    if x == 0.0 || y == 0.0 {
        return;
    }
    // Upstream takes this ratio the wrong way round for JPEG, on purpose: Nuke and Photoshop
    // do the same.
    let aspect = x / y;
    if aspect != 1.0 {
        set(metadata, "PixelAspectRatio", general(aspect.into()));
    }
    if metadata.contains_key("XResolution") {
        let unit = match density.unit {
            0 => "none",
            1 => "in",
            2 => "cm",
            _ => return,
        };
        set(metadata, "ResolutionUnit", unit);
    }
}

fn png_resolution(
    file: &mut (impl Read + Seek),
    metadata: &mut BTreeMap<String, String>,
) -> io::Result<()> {
    // Past the signature.
    file.seek(SeekFrom::Start(8))?;
    loop {
        let mut head = [0; 8];
        if file.read_exact(&mut head).is_err() {
            return Ok(());
        }
        let [a, b, c, d, kind @ ..] = head;
        let length = u32::from_be_bytes([a, b, c, d]);
        if &kind == b"pHYs" && length == 9 {
            let mut data = [0; 9];
            file.read_exact(&mut data)?;
            let [x0, x1, x2, x3, y0, y1, y2, y3, unit] = data;
            let x = u32::from_be_bytes([x0, x1, x2, x3]);
            let y = u32::from_be_bytes([y0, y1, y2, y3]);
            // Per metre becomes per inch, to a tenth.
            let (name, x_value, y_value) = if unit == 1 {
                let inches = |n: u32| (10.0 * (n as f32 * (2.54_f32 / 100.0))).round() / 10.0;
                ("inch", inches(x), inches(y))
            } else {
                ("none", x as f32, y as f32)
            };
            set(metadata, "ResolutionUnit", name);
            set(metadata, "XResolution", general(x_value.into()));
            set(metadata, "YResolution", general(y_value.into()));
            if x != 0 {
                let aspect = (f64::from(y) / f64::from(x)) as f32;
                if aspect != 0.0 && aspect != 1.0 {
                    set(metadata, "PixelAspectRatio", general(aspect.into()));
                }
            }
        }
        if &kind == b"IEND" {
            return Ok(());
        }
        // The data, if it was not read, and the checksum.
        let unread = if &kind == b"pHYs" && length == 9 {
            4
        } else {
            i64::from(length) + 4
        };
        file.seek(SeekFrom::Current(unread))?;
    }
}

fn tiff_resolution(metadata: &mut BTreeMap<String, String>) {
    let unit = match metadata.get("ResolutionUnit").map(String::as_str) {
        Some("1") => Some("none"),
        Some("2") => Some("in"),
        Some("3") => Some("cm"),
        _ => None,
    };
    if let Some(unit) = unit {
        set(metadata, "ResolutionUnit", unit);
    }
    let x = number(metadata, "XResolution");
    let y = number(metadata, "YResolution");
    if x != 0.0 && y != 0.0 {
        set(metadata, "PixelAspectRatio", general((y / x).into()));
    }
}

/// The numbers of an EXR attribute of doubles, such as `prepareDenseScene`'s 4x4 projection
/// matrix `AliceVision:P`, row by row. [`read`] leaves these out, as text would not keep them
/// exactly. `None` if the file has no such attribute.
pub fn read_exr_doubles(path: &Path, name: &str) -> Result<Option<Vec<f64>>, Error> {
    let file = MetaData::read_from_file(path, false).map_err(|source| Error::Exr {
        path: path.to_owned(),
        source,
    })?;
    let header = file
        .headers
        .first()
        .ok_or_else(|| Error::Unsupported(path.to_owned()))?;
    let found = header
        .shared_attributes
        .other
        .iter()
        .chain(&header.own_attributes.other)
        .find(|(key, _)| *key == name);
    Ok(match found {
        Some((_, AttributeValue::Custom { kind, bytes }))
            if matches!(kind.to_string().as_str(), "m33d" | "m44d" | "v3d") =>
        {
            Some(
                bytes
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|b| f64::from_le_bytes(*b))
                    .collect(),
            )
        }
        _ => None,
    })
}

fn exr_value(value: &AttributeValue) -> Option<String> {
    Some(match value {
        AttributeValue::Text(text) => text.to_string(),
        AttributeValue::TextVector(texts) => list(texts.iter().map(|t| format!("\"{t}\""))),
        AttributeValue::I32(n) => n.to_string(),
        AttributeValue::F32(n) => general((*n).into()),
        AttributeValue::F64(n) => general(*n),
        AttributeValue::Rational((numerator, denominator)) => {
            format!("{numerator}/{denominator}")
        }
        AttributeValue::IntVec2(v) => list([v.0, v.1].map(|n| n.to_string())),
        AttributeValue::FloatVec2(v) => list([v.0, v.1].map(|n| general(n.into()))),
        AttributeValue::IntVec3(v) => list([v.0, v.1, v.2].map(|n| n.to_string())),
        AttributeValue::FloatVec3(v) => list([v.0, v.1, v.2].map(|n| general(n.into()))),
        _ => return None,
    })
}

fn exr_spec(path: &Path) -> Result<ImageSpec, Error> {
    let file = MetaData::read_from_file(path, false).map_err(|source| Error::Exr {
        path: path.to_owned(),
        source,
    })?;
    // The first part is the image.
    let header = file
        .headers
        .first()
        .ok_or_else(|| Error::Unsupported(path.to_owned()))?;
    let image = &header.shared_attributes;
    let layer = &header.own_attributes;
    let mut metadata = BTreeMap::new();

    for (name, value) in image.other.iter().chain(&layer.other) {
        if let Some(value) = exr_value(value) {
            metadata.insert(name.to_string(), value);
        }
    }
    // The attributes of the format's own that carry over, under upstream's names.
    set(
        &mut metadata,
        "PixelAspectRatio",
        general(image.pixel_aspect.into()),
    );
    let texts = [
        ("Copyright", &layer.owner),
        ("ImageDescription", &layer.comments),
        ("DateTime", &layer.capture_date),
        ("software", &layer.software_name),
    ];
    for (name, text) in texts {
        if let Some(text) = text {
            set(&mut metadata, name, text.to_string());
        }
    }
    let numbers = [
        ("XResolution", layer.horizontal_density),
        ("ExposureTime", layer.exposure),
        ("FNumber", layer.aperture),
        ("isoSpeed", layer.iso_speed),
        ("longitude", layer.longitude),
        ("latitude", layer.latitude),
        ("altitude", layer.altitude),
        ("focus", layer.focus),
        ("utcOffset", layer.utc_offset),
    ];
    for (name, value) in numbers {
        if let Some(value) = value {
            set(&mut metadata, name, general(value.into()));
        }
    }

    Ok(ImageSpec {
        width: header.layer_size.0 as u64,
        height: header.layer_size.1 as u64,
        metadata,
    })
}
