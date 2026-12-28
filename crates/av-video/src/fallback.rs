//! Media Foundation, and GStreamer for what it cannot read: Windows has no decoder for HEVC
//! unless it is installed, some kinds of files are unknown to it, and the N editions lack it.

use std::path::Path;

use crate::{Frame, Info, foundation, gstreamer};

/// `gstreamer` leaves Media Foundation out, should it be the one with a problem.
const CHOICE: &str = "ALICEVISION_VIDEO_DECODER";

#[derive(Clone, Debug)]
pub enum Source {
    Foundation(foundation::Source),
    GStreamer(gstreamer::Source),
}

impl Source {
    pub fn open(path: &Path) -> Result<(Self, Info), String> {
        let with_gstreamer = || {
            let (source, info) = gstreamer::Source::open(path)?;
            Ok((Self::GStreamer(source), info))
        };
        if std::env::var_os(CHOICE).is_some_and(|choice| choice == "gstreamer") {
            return with_gstreamer();
        }
        let opened = foundation::Source::open(path).and_then(|(source, info)| {
            // Only decoding shows whether there is a decoder.
            if info.frames > 0 {
                source.decode(path, 0)?.read(&source, 0, false)?;
            }
            Ok((Self::Foundation(source), info))
        });
        opened.or_else(|error| {
            if !gstreamer::is_there() {
                return Err(format!(
                    "{error}. Or download GStreamer in Meshroom's Downloads window, which reads \
                     most videos"
                ));
            }
            tracing::info!("reading the video with GStreamer, as Media Foundation cannot: {error}");
            with_gstreamer()
        })
    }

    pub fn decode(&self, path: &Path, first: usize) -> Result<Decoder, String> {
        Ok(match self {
            Self::Foundation(source) => Decoder::Foundation(source.decode(path, first)?),
            Self::GStreamer(source) => Decoder::GStreamer(source.decode(path, first)?),
        })
    }
}

pub enum Decoder {
    Foundation(foundation::Decoder),
    GStreamer(gstreamer::Decoder),
}

impl Decoder {
    pub fn read(
        &mut self,
        source: &Source,
        frame: usize,
        wanted: bool,
    ) -> Result<Option<Frame>, String> {
        match (self, source) {
            (Self::Foundation(decoder), Source::Foundation(source)) => {
                decoder.read(source, frame, wanted)
            }
            (Self::GStreamer(decoder), Source::GStreamer(source)) => {
                decoder.read(source, frame, wanted)
            }
            _ => Err("it is another video's decoder".into()),
        }
    }
}
