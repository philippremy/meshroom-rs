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
#[path = "../tests/unit/lib.rs"]
mod tests;
