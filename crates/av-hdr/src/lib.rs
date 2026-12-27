//! HDR merging. Ports the upstream module hdr.

pub mod brackets;
pub mod calibration;
mod curve;
mod merge;
pub mod sampling;

pub use curve::{Curve, Function};
pub use merge::{Highlights, LightMasks, MergeOptions, Merged, correct_highlights, merge};

/// The pixels of an image row by row from the top: red, green and blue.
pub type Pixels = [[f32; 3]];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} images cannot be shared out in groups of {1}")]
    Groups(usize, usize),
    #[error("the blocks have to be larger than {0} pixels, twice the radius and one")]
    BlockSize(usize),
    #[error("the images are too large, or there are too many of them")]
    TooLarge,
    #[error("there are no samples to calibrate the camera response with")]
    NoSamples,
    #[error("the calibration found no camera response: {0}")]
    Calibration(&'static str),
    #[error("the grossberg method needs a channel quantization power of 10")]
    Quantization,
    #[error("'{0}' is not a camera response file")]
    Response(std::path::PathBuf),
    #[error("'{0}' is not a file of samples")]
    Samples(std::path::PathBuf),
    #[error("'{0}' is not a file of luminance statistics for these images")]
    Statistics(std::path::PathBuf),
    #[error("cannot access '{0}': {1}")]
    Io(std::path::PathBuf, std::io::Error),
}
