//! Reading the frames of videos with the system's own decoder: AVFoundation on macOS, Media
//! Foundation on Windows and GStreamer on Linux. GStreamer can be added on Windows.

use std::path::{Path, PathBuf};

// On macOS, to compare it with the system's own.
#[cfg(windows)]
mod foundation;
#[cfg(any(windows, all(test, target_os = "macos")))]
mod gstreamer;
mod quicktime;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;
#[cfg(windows)]
#[path = "fallback.rs"]
mod system;
#[cfg(target_os = "linux")]
#[path = "gstreamer.rs"]
mod system;
mod turn;
mod yuv;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read the video '{path}': {reason}")]
    Open { path: PathBuf, reason: String },
    #[error("cannot read frame {frame} of the video '{path}': {reason}")]
    Frame {
        path: PathBuf,
        frame: usize,
        reason: String,
    },
}

/// Extensions of videos: what upstream's Meshroom takes for one.
const EXTENSIONS: &[&str] = &[
    "3g2", "3gp", "avi", "flv", "m2ts", "m2v", "m4p", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg",
    "mxf", "ogv", "qt", "swf", "webm", "wmv",
];

/// Whether a file is a video, by its name.
pub fn is_video(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
}

/// Whether the system can read a video without anything added to it. That is decided by its first
/// frame, and quickly.
pub fn system_reads(path: &Path) -> bool {
    #[cfg(windows)]
    return foundation::reads(path);
    #[cfg(not(windows))]
    return path.is_file();
}

/// A frame, upright, row by row from the top. The values are encoded as in ordinary images
/// (sRGB), also those of HDR videos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 3]>,
}

/// What a video says of itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    /// The number of frames.
    pub frames: usize,
    /// The usual number of frames per second. Many videos do not keep to it exactly.
    pub rate: f64,
    /// The camera's maker and model; empty if unknown.
    pub make: String,
    pub model: String,
    /// The lens's focal length in millimetres, and what it is equivalent to on 35 mm film.
    pub focal_length: Option<f64>,
    pub focal_length_in_35mm: Option<f64>,
}

/// A video file. Several threads can read its frames, each its own [`Frames`].
#[derive(Clone, Debug)]
pub struct Video {
    path: PathBuf,
    info: Info,
    source: system::Source,
}

impl Video {
    pub fn open(path: &Path) -> Result<Self, Error> {
        let failed = |reason| Error::Open {
            path: path.to_owned(),
            reason,
        };
        if !path.is_file() {
            return Err(failed("there is no such file".into()));
        }
        let (source, info) = system::Source::open(path).map_err(failed)?;
        if info.frames == 0 {
            return Err(failed("it has no frames".into()));
        }
        Ok(Self {
            path: path.to_owned(),
            info,
            source,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn info(&self) -> &Info {
        &self.info
    }

    /// The frames from the one with the number `first` on, counted from 0 in the order they
    /// are shown.
    pub fn frames(&self, first: usize) -> Result<Frames<'_>, Error> {
        let decoder = (self.source.decode(&self.path, first)).map_err(|reason| Error::Frame {
            path: self.path.clone(),
            frame: first,
            reason,
        })?;
        Ok(Frames {
            video: self,
            next: first,
            decoder: Some(decoder),
        })
    }
}

/// The frames of a video one after the other. After an error, there may be more.
pub struct Frames<'a> {
    video: &'a Video,
    next: usize,
    /// None once it failed.
    decoder: Option<system::Decoder>,
}

impl Frames<'_> {
    /// The number of the frame that comes next.
    pub fn number(&self) -> usize {
        self.next
    }

    /// Goes to the next frame, without making an image of this one.
    pub fn skip_frame(&mut self) -> Result<(), Error> {
        self.step(false).map(|_| ())
    }

    fn step(&mut self, wanted: bool) -> Result<Option<Frame>, Error> {
        let frame = self.next;
        self.next += 1;
        let video = self.video;
        let read = (|| {
            // One that failed gives nothing more; the frames after may still be good.
            let decoder = match &mut self.decoder {
                Some(decoder) => decoder,
                none => none.insert(video.source.decode(&video.path, frame)?),
            };
            decoder.read(&video.source, frame, wanted)
        })();
        read.map_err(|reason| {
            self.decoder = None;
            Error::Frame {
                path: video.path.clone(),
                frame,
                reason,
            }
        })
    }
}

impl Iterator for Frames<'_> {
    type Item = Result<Frame, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.video.info.frames {
            return None;
        }
        self.step(true).transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn videos_are_known_by_name() {
        assert!(is_video(Path::new("a/IMG_1.MOV")));
        assert!(!is_video(Path::new("a/mov")));
        assert!(!is_video(Path::new("a/b.jpg")));
    }

    #[test]
    fn what_is_no_video_is_an_error() {
        let missing = Video::open(Path::new("missing.mov")).unwrap_err();
        assert!(missing.to_string().contains("no such file"), "{missing}");
        assert!(Video::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).is_err());
    }

    /// 30 frames with a key frame every 10, some decoded in another order than shown and one
    /// late. Frame k is gray by 20 + 7 k, with a white square at the top left as it is stored;
    /// it is to be shown turned clockwise by 90 degrees.
    #[test]
    fn frames_are_found_by_number() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/turned.mov");
        let video = Video::open(&path).unwrap();
        let info = video.info();
        assert_eq!(info.frames, 30);
        assert!((info.rate - 30.0).abs() < 1.0, "{}", info.rate);
        assert_eq!((info.focal_length, info.focal_length_in_35mm), (None, None));
        assert_eq!((&*info.make, &*info.model), ("Apple", "iPhone 15 Pro"));
        let check = |frame: &Frame, number: usize| {
            assert_eq!((frame.width, frame.height), (64, 96));
            let near = |x: usize, y: usize, value: usize| {
                for channel in frame.pixels[y * 64 + x] {
                    let off = usize::from(channel).abs_diff(value);
                    assert!(off <= 3, "frame {number}: {channel} for {value}");
                }
            };
            near(20, 60, 20 + 7 * number);
            near(56, 8, 255);
            near(8, 8, 20 + 7 * number);
        };
        let all: Vec<Frame> = (video.frames(0).unwrap()).map(Result::unwrap).collect();
        assert_eq!(all.len(), 30);
        for (number, frame) in all.iter().enumerate() {
            check(frame, number);
        }
        for first in [1, 9, 10, 13, 29] {
            let mut frames = video.frames(first).unwrap();
            assert_eq!(frames.next().unwrap().unwrap(), all[first], "{first}");
            assert_eq!(frames.number(), first + 1);
        }
        let mut frames = video.frames(3).unwrap();
        frames.skip_frame().unwrap();
        check(&frames.next().unwrap().unwrap(), 4);
        assert!(video.frames(30).is_err());
    }
}
