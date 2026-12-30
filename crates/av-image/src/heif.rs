//! HEIC and other HEIF photos, decoded by the system: ImageIO on macOS, the Windows Imaging
//! Component, libheif on Linux. The port has no decoder of its own, as HEVC is patented.
//!
//! The pixels are given as stored, like those of other formats: how to turn them is in the
//! metadata. HEIF keeps that in its own boxes, which count, and not in EXIF.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use image::DynamicImage;
use image::metadata::Orientation;

use crate::Error;

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "heif/libheif.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "heif/image_io.rs"]
mod system;
#[cfg(windows)]
#[path = "heif/wic.rs"]
mod system;

/// The boxes that describe the images are far smaller.
const MOST_DESCRIPTION: u64 = 64 << 20;

/// What a file says about the image it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Header {
    /// In pixels, before it is turned.
    pub width: u32,
    pub height: u32,
    /// How to turn the stored pixels to see it upright.
    pub orientation: Orientation,
}

/// Whether a file that starts like this holds HEIF images other than AVIF.
pub(crate) fn is_heif(start: &[u8]) -> bool {
    const BRANDS: [&[u8]; 9] = [
        b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"mif2", b"msf1",
    ];
    start.get(4..8) == Some(b"ftyp")
        && start
            .get(8..12)
            .is_some_and(|brand| BRANDS.contains(&brand))
}

/// The same for a file on disk.
pub(crate) fn is_file(path: &Path) -> Result<bool, Error> {
    let mut start = Vec::new();
    File::open(path)
        .and_then(|file| file.take(12).read_to_end(&mut start))
        .map_err(|source| Error::io(path, source))?;
    Ok(is_heif(&start))
}

/// Reads the size and orientation, without the pixels.
pub(crate) fn header(path: &Path) -> Result<Header, Error> {
    let description = description(path).map_err(|source| Error::io(path, source))?;
    description
        .and_then(|bytes| parse(&bytes))
        .ok_or_else(|| failed(path, "its description is damaged or missing".into()))
}

/// Decodes the image that the file shows, as stored. Its colors are multiplied by its alpha.
pub(crate) fn decode(path: &Path) -> Result<DynamicImage, Error> {
    let header = header(path)?;
    let image = system::decode(path, &header).map_err(|message| failed(path, message))?;
    let size = (image.width(), image.height());
    if size != (header.width, header.height) {
        // Such as a cropped image, which the systems do not treat alike.
        let message = format!(
            "it has {}x{} pixels in place of {}x{}",
            size.0, size.1, header.width, header.height
        );
        return Err(failed(path, message));
    }
    Ok(image)
}

fn failed(path: &Path, message: String) -> Error {
    let path = path.to_owned();
    Error::Heif { path, message }
}

/// The content of the box `meta`.
fn description(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut file = BufReader::new(File::open(path)?);
    let length = file.seek(SeekFrom::End(0))?;
    let mut at = 0;
    while at + 8 <= length {
        file.seek(SeekFrom::Start(at))?;
        let mut head = [0; 8];
        file.read_exact(&mut head)?;
        let [a, b, c, d, kind @ ..] = head;
        let (start, size) = match u32::from_be_bytes([a, b, c, d]) {
            0 => (8, length - at),
            1 => {
                let mut long = [0; 8];
                file.read_exact(&mut long)?;
                (16, u64::from_be_bytes(long))
            }
            size => (8, size.into()),
        };
        if size < start || size > length - at {
            return Ok(None);
        }
        if kind == *b"meta" {
            if size > MOST_DESCRIPTION {
                return Ok(None);
            }
            let mut content = vec![0; (size - start) as usize];
            file.read_exact(&mut content)?;
            return Ok(Some(content));
        }
        at += size;
    }
    Ok(None)
}

/// Bytes read from the front.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    /// A number of `count` bytes, up to 4.
    fn number(&mut self, count: usize) -> Option<u32> {
        let bytes = self.take(count)?;
        Some(bytes.iter().fold(0, |sum, &b| sum << 8 | u32::from(b)))
    }

    /// The kind and content of the next box.
    fn next(&mut self) -> Option<([u8; 4], Bytes<'a>)> {
        let size = self.number(4)? as usize;
        let kind = self.take(4)?.try_into().ok()?;
        let content = match size {
            0 => self.0.len(),
            size => size.checked_sub(8)?,
        };
        Some((kind, Bytes(self.take(content)?)))
    }

    fn find(mut self, wanted: &[u8; 4]) -> Option<Bytes<'a>> {
        loop {
            let (kind, content) = self.next()?;
            if kind == *wanted {
                return Some(content);
            }
        }
    }
}

/// Finds the properties of the primary image in the content of the box `meta`.
fn parse(meta: &[u8]) -> Option<Header> {
    let mut boxes = Bytes(meta);
    // Its version and flags.
    boxes.take(4)?;
    let mut primary = boxes.find(b"pitm")?;
    let short = primary.number(4)? >> 24 == 0;
    let primary = primary.number(if short { 2 } else { 4 })?;

    let properties = boxes.find(b"iprp")?;
    let mut all = Vec::new();
    let mut rest = properties.find(b"ipco")?;
    while let Some(property) = rest.next() {
        all.push(property);
    }

    let mut size = None;
    let mut turn = Turn::default();
    for number in associated(properties, primary)? {
        // They are counted from 1; 0 is none.
        let Some((kind, content)) = number.checked_sub(1).and_then(|i| all.get(i as usize)) else {
            continue;
        };
        let mut content = *content;
        match kind {
            b"ispe" => {
                content.take(4)?;
                size = Some((content.number(4)?, content.number(4)?));
            }
            b"irot" => turn = turn.rotated(content.number(1)?),
            b"imir" => turn = turn.mirrored(content.number(1)? & 1 == 0),
            _ => {}
        }
    }
    let (width, height) = size?;
    Some(Header {
        width,
        height,
        orientation: turn.orientation(),
    })
}

/// The numbers of an image's properties, in the order they are applied.
fn associated(mut properties: Bytes, image: u32) -> Option<Vec<u32>> {
    while let Some((kind, mut content)) = properties.next() {
        if kind != *b"ipma" {
            continue;
        }
        let version = content.number(4)?;
        let id_bytes = if version >> 24 == 0 { 2 } else { 4 };
        let (bytes, mask) = if version & 1 == 1 {
            (2, 0x7fff)
        } else {
            (1, 0x7f)
        };
        for _ in 0..content.number(4)? {
            let id = content.number(id_bytes)?;
            let count = content.number(1)?;
            let numbers: Option<Vec<u32>> = (0..count)
                .map(|_| Some(content.number(bytes)? & mask))
                .collect();
            if id == image {
                return numbers;
            }
        }
    }
    None
}

/// Mirrored left to right, or not, and then turned clockwise by quarters.
#[derive(Clone, Copy, Default)]
struct Turn {
    mirrored: bool,
    quarters: u32,
}

impl Turn {
    /// Turned as `irot` says: by quarters, counterclockwise.
    fn rotated(self, quarters: u32) -> Self {
        Self {
            quarters: (self.quarters + 4 - quarters % 4) % 4,
            ..self
        }
    }

    /// Mirrored as `imir` says: top to bottom, or left to right.
    fn mirrored(self, top_to_bottom: bool) -> Self {
        let half = if top_to_bottom { 2 } else { 0 };
        Self {
            mirrored: !self.mirrored,
            // A turn before a mirror is the opposite turn after it.
            quarters: (4 - self.quarters + half) % 4,
        }
    }

    fn orientation(self) -> Orientation {
        match (self.mirrored, self.quarters) {
            (false, 0) => Orientation::NoTransforms,
            (false, 1) => Orientation::Rotate90,
            (false, 2) => Orientation::Rotate180,
            (false, _) => Orientation::Rotate270,
            (true, 0) => Orientation::FlipHorizontal,
            (true, 1) => Orientation::Rotate270FlipH,
            (true, 2) => Orientation::FlipVertical,
            (true, _) => Orientation::Rotate90FlipH,
        }
    }
}

/// Turns an image back that the system has turned upright. Only of a turn by a quarter does the
/// size tell whether it has.
#[cfg(not(target_os = "macos"))]
fn as_stored(mut image: DynamicImage, header: &Header) -> DynamicImage {
    let mut stored = (header.width, header.height);
    if header.orientation.to_exif() >= 5 {
        stored = (stored.1, stored.0);
    }
    if (image.width(), image.height()) == stored {
        image.apply_orientation(match header.orientation {
            Orientation::Rotate90 => Orientation::Rotate270,
            Orientation::Rotate270 => Orientation::Rotate90,
            // The others undo themselves.
            other => other,
        });
    }
    image
}

/// An image from its red, green, blue and alpha, row by row from the top. An
/// alpha that is opaque everywhere is left out.
#[cfg(any(windows, target_os = "macos"))]
fn from_rgba<T>(size: (u32, u32), samples: Vec<T>, opaque: T) -> Option<DynamicImage>
where
    T: image::Primitive + 'static,
    image::Rgb<T>: image::Pixel<Subpixel = T>,
    image::Rgba<T>: image::Pixel<Subpixel = T>,
    DynamicImage: From<image::ImageBuffer<image::Rgb<T>, Vec<T>>>
        + From<image::ImageBuffer<image::Rgba<T>, Vec<T>>>,
{
    let (pixels, _) = samples.as_chunks::<4>();
    if pixels.iter().all(|p| p[3] == opaque) {
        let colors = pixels.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
        image::ImageBuffer::<image::Rgb<T>, _>::from_raw(size.0, size.1, colors)
            .map(DynamicImage::from)
    } else {
        image::ImageBuffer::<image::Rgba<T>, _>::from_raw(size.0, size.1, samples)
            .map(DynamicImage::from)
    }
}

#[cfg(test)]
#[path = "../tests/unit/heif.rs"]
mod tests;
