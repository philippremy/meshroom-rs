//! What the header of a QuickTime or MP4 file says of the camera and how to turn the frames.
//! For the systems that do not say it all: Windows does not tell the lens, is not clear about the direction of a turn, and may not say
//! that a video is HDR.
#![cfg_attr(target_os = "macos", allow(dead_code))]

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use crate::Info;
use crate::turn::Turn;
use crate::yuv::{Colors, Matrix, Primaries, Transfer};

/// A box's name and content. The files are made of boxes in boxes.
type Part<'a> = ([u8; 4], &'a [u8]);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    /// The first video track's `[a, b, c, d]`, see [`Turn`](crate::turn::Turn).
    pub transform: Option<[f64; 4]>,
    /// That track's colors, if they are all of a known kind.
    pub colors: Option<Colors>,
    /// By name, those of the video track taking the place of the file's.
    pub texts: HashMap<String, String>,
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The boxes in a box, up to the first damaged one.
fn parts(mut bytes: &[u8]) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    while let (Some(size), Some(name)) = (number(bytes, 0), bytes.get(4..8)) {
        let (start, size) = match size {
            0 => (8, bytes.len()),
            1 => match (number(bytes, 8), number(bytes, 12)) {
                (Some(0), Some(low)) => (16, low as usize),
                _ => break,
            },
            size => (8, size as usize),
        };
        let Some(content) = bytes.get(start..size) else {
            break;
        };
        parts.push((name.try_into().expect("has 4 bytes"), content));
        bytes = &bytes[size..];
    }
    parts
}

fn part<'a>(bytes: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    let Some((first, rest)) = path.split_first() else {
        return Some(bytes);
    };
    let found = parts(bytes).into_iter().find(|(name, _)| name == *first)?;
    part(found.1, rest)
}

/// The box `moov`, without reading the frames, which may be before it.
fn header(file: &mut File) -> io::Result<Option<Vec<u8>>> {
    /// More than hours of film have.
    const MOST: u64 = 1 << 28;
    let end = file.metadata()?.len();
    let mut at = 0;
    while at + 8 <= end {
        let mut start = [0; 16];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut start[..8])?;
        let mut skip = 8;
        let mut size = u64::from(number(&start, 0).unwrap_or(0));
        if size == 1 {
            file.read_exact(&mut start[8..])?;
            size = u64::from_be_bytes(start[8..].try_into().expect("has 8 bytes"));
            skip = 16;
        } else if size == 0 {
            size = end - at;
        }
        if size < skip || size > end - at {
            return Ok(None);
        }
        if &start[4..8] == b"moov" {
            if size > MOST {
                return Ok(None);
            }
            let mut bytes = vec![0; (size - skip) as usize];
            file.read_exact(&mut bytes)?;
            return Ok(Some(bytes));
        }
        at += size;
    }
    Ok(None)
}

/// A value of a box `data`: a text, or a number as one.
fn value(data: &[u8]) -> Option<String> {
    let bytes = data.get(8..)?;
    let whole = |signed: bool| {
        if bytes.is_empty() || bytes.len() > 8 {
            return None;
        }
        let negative = signed && bytes[0] & 0x80 != 0;
        let start = if negative { -1 } else { 0 };
        Some(
            bytes
                .iter()
                .fold(start, |sum: i64, &b| sum << 8 | i64::from(b)),
        )
    };
    match number(data, 0)? {
        1 => Some(String::from_utf8_lossy(bytes).trim().to_owned()),
        21 | 65 | 66 | 67 | 74 => whole(true).map(|v| v.to_string()),
        22 | 75 | 76 | 77 | 78 => whole(false).map(|v| v.to_string()),
        23 => Some(f32::from_be_bytes(bytes.try_into().ok()?).to_string()),
        24 => Some(f64::from_be_bytes(bytes.try_into().ok()?).to_string()),
        _ => None,
    }
}

/// Adds the texts of a box `meta`.
fn read_texts(owner: &[u8], texts: &mut HashMap<String, String>) {
    let Some(meta) = part(owner, &[b"meta"]) else {
        return;
    };
    // In MP4 files its version comes first.
    let meta = match meta.get(4..8) {
        Some(b"hdlr") => meta,
        _ => meta.get(4..).unwrap_or_default(),
    };
    let (Some(keys), Some(list)) = (part(meta, &[b"keys"]), part(meta, &[b"ilst"])) else {
        return;
    };
    let names: Vec<String> = (parts(keys.get(8..).unwrap_or_default()).iter())
        .map(|(_, name)| String::from_utf8_lossy(name).into_owned())
        .collect();
    for (index, item) in parts(list) {
        let name = (u32::from_be_bytes(index) as usize)
            .checked_sub(1)
            .and_then(|k| names.get(k));
        let value = part(item, &[b"data"]).and_then(value);
        if let (Some(name), Some(value)) = (name, value) {
            texts.insert(name.clone(), value);
        }
    }
}

fn transform(track: &[u8]) -> Option<[f64; 4]> {
    let header = part(track, &[b"tkhd"])?;
    // Its times have 8 bytes in version 1.
    let at = if *header.first()? == 1 { 52 } else { 40 };
    let entry = |k: usize| Some(f64::from(number(header, at + 4 * k)? as i32) / 65536.0);
    Some([entry(0)?, entry(1)?, entry(3)?, entry(4)?])
}

/// From the first description of the samples that has a box `colr`.
fn colors(track: &[u8]) -> Option<Colors> {
    /// What a description of video has before its boxes.
    const FIELDS: usize = 78;
    let path = [b"mdia", b"minf", b"stbl", b"stsd"];
    let descriptions = part(track, &path)?.get(8..)?;
    let color = (parts(descriptions).into_iter())
        .find_map(|(_, content)| part(content.get(FIELDS..)?, &[b"colr"]))?;
    let kind = color.get(..4)?;
    if kind != b"nclx" && kind != b"nclc" {
        return None;
    }
    // The numbers of ITU-T H.273.
    let entry = |at: usize| Some(u16::from_be_bytes([*color.get(at)?, *color.get(at + 1)?]));
    Some(Colors {
        primaries: match entry(4)? {
            1 | 5 | 6 => Primaries::Bt709,
            9 => Primaries::Bt2020,
            11 | 12 => Primaries::P3,
            _ => return None,
        },
        transfer: match entry(6)? {
            1 | 6 | 13 | 14 | 15 => Transfer::Ordinary,
            16 => Transfer::Pq,
            18 => Transfer::Hlg,
            _ => return None,
        },
        matrix: match entry(8)? {
            1 => Matrix::Bt709,
            5 | 6 => Matrix::Bt601,
            9 => Matrix::Bt2020,
            _ => return None,
        },
        full_range: kind == b"nclx" && color.get(10).is_some_and(|flags| flags & 0x80 != 0),
    })
}

/// Nothing for other files.
pub fn read(path: &Path) -> Header {
    let mut found = Header::default();
    let Ok(Some(movie)) = File::open(path).and_then(|mut file| header(&mut file)) else {
        return found;
    };
    read_texts(&movie, &mut found.texts);
    if let Some(user) = part(&movie, &[b"udta"]) {
        // Older cameras': the size and the language come first.
        for (name, content) in parts(user) {
            let name = match &name {
                b"\xa9mak" => "make",
                b"\xa9mod" => "model",
                _ => continue,
            };
            if let Some(text) = content.get(4..) {
                let text = String::from_utf8_lossy(text);
                let text = text.trim_matches(['\0', ' ']).to_owned();
                found.texts.insert(name.to_owned(), text);
            }
        }
    }
    let video = parts(&movie).into_iter().find(|(name, track)| {
        let handler = part(track, &[b"mdia", b"hdlr"]);
        name == b"trak" && handler.and_then(|h| h.get(8..12)) == Some(b"vide")
    });
    if let Some((_, track)) = video {
        found.transform = transform(track);
        found.colors = colors(track);
        read_texts(track, &mut found.texts);
    }
    found
}

impl Header {
    /// How to turn the frames; not at all if it does not say it.
    pub fn turn(&self) -> Turn {
        self.transform.map_or(Turn::NONE, |transform| {
            Turn::new(transform).unwrap_or_else(|| {
                tracing::warn!("the video is to be shown at an angle, which is left out");
                Turn::NONE
            })
        })
    }

    /// With when each frame is shown, in seconds.
    pub fn info(&self, times: &[f64]) -> Info {
        let seconds = match times {
            [first, .., last] => last - first,
            _ => 0.0,
        };
        Info {
            frames: times.len(),
            rate: if seconds > 0.0 {
                (times.len() - 1) as f64 / seconds
            } else {
                0.0
            },
            make: self.make(),
            model: self.model(),
            focal_length: self.focal_length(),
            focal_length_in_35mm: self.focal_length_in_35mm(),
        }
    }

    fn text(&self, names: &[&str]) -> String {
        let found = names.iter().find_map(|&name| self.texts.get(name));
        found.cloned().unwrap_or_default()
    }

    pub fn make(&self) -> String {
        self.text(&["com.apple.quicktime.make", "make"])
    }

    pub fn model(&self) -> String {
        self.text(&["com.apple.quicktime.model", "model"])
    }

    pub fn focal_length(&self) -> Option<f64> {
        focal_length(&self.text(&["com.apple.quicktime.camera.lens_model"]))
    }

    pub fn focal_length_in_35mm(&self) -> Option<f64> {
        let name = "com.apple.quicktime.camera.focal_length.35mm_equivalent";
        self.text(&[name]).parse().ok().filter(|&focal| focal > 0.0)
    }
}

/// The focal length in the name of a lens, such as `back camera 5.96mm f/1.6`.
pub fn focal_length(lens: &str) -> Option<f64> {
    let word = lens.split(' ').find_map(|word| word.strip_suffix("mm"))?;
    word.parse().ok().filter(|&focal| focal > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(name: &[u8; 4], content: &[&[u8]]) -> Vec<u8> {
        let content = content.concat();
        let mut bytes = (content.len() as u32 + 8).to_be_bytes().to_vec();
        bytes.extend(name);
        bytes.extend(content);
        bytes
    }

    #[test]
    fn the_test_video_says_its_camera() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/turned.mov");
        let header = read(&path);
        assert_eq!(header.transform, Some([0.0, 1.0, -1.0, 0.0]));
        assert_eq!(
            (&*header.make(), &*header.model()),
            ("Apple", "iPhone 15 Pro")
        );
        assert_eq!(header.focal_length(), None);
        let ordinary = Colors {
            matrix: Matrix::Bt709,
            full_range: false,
            transfer: Transfer::Ordinary,
            primaries: Primaries::Bt709,
        };
        assert_eq!(header.colors, Some(ordinary));
        assert_eq!(read(Path::new("missing.mov")), Header::default());
    }

    #[test]
    fn numbers_are_texts_too() {
        let zero = [0; 4];
        let key = |name: &[u8]| boxed(b"mdta", &[name]);
        let item = |index: u32, kind: u32, bytes: &[u8]| {
            let data = boxed(b"data", &[&kind.to_be_bytes(), &zero, bytes]);
            boxed(&index.to_be_bytes(), &[&data])
        };
        let keys = [
            &zero[..],
            &3u32.to_be_bytes(),
            &key(b"a"),
            &key(b"b"),
            &key(b"c"),
        ];
        let items = [
            item(1, 21, &[26]),
            item(2, 23, &1.5f32.to_be_bytes()),
            item(3, 21, &[255]),
        ];
        // As in MP4 files, with a version.
        let meta = boxed(
            b"meta",
            &[
                &zero,
                &boxed(b"hdlr", &[&[0; 24]]),
                &boxed(b"keys", &keys),
                &boxed(b"ilst", &[&items.concat()]),
            ],
        );
        let mut texts = HashMap::new();
        read_texts(&meta, &mut texts);
        let text = |name: &str| texts.get(name).map(String::as_str);
        assert_eq!(
            [text("a"), text("b"), text("c")],
            [Some("26"), Some("1.5"), Some("-1")]
        );
        // Cut anywhere, it is no more than incomplete.
        for end in 0..meta.len() {
            read_texts(&meta[..end], &mut HashMap::new());
        }
    }

    #[test]
    fn a_lens_says_its_focal_length() {
        let focal = |lens| focal_length(lens);
        assert_eq!(focal("iPhone Air back camera 5.96mm f/1.6"), Some(5.96));
        assert_eq!(focal("a lens f/2"), None);
        assert_eq!(focal("0mm"), None);
    }
}
