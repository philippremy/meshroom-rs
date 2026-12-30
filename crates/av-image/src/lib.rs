//! Images, sensor database and lens profiles.
//!
//! Ports the upstream modules: image, lensCorrectionProfile, sensorDB, imageMasking.

mod color;
mod fill;
pub mod filters;
mod heif;
mod linear;
mod map;
mod metadata;
mod output;
mod pixels;
mod raw;
mod remap;
mod resize;
mod rgba;
mod sensor_db;
mod strips;
mod write;

use std::io;
use std::path::{Path, PathBuf};

pub use color::{ColorConfig, color_space};
pub use fill::fill_holes;
pub use linear::{LinearImage, read_linear};
pub use map::{Map, Map8, read_exr_labels, read_exr_map, read_png_gray, write_png_gray};
pub use metadata::{
    ImageSpec, is_heif, is_image, is_raw, is_unread_image, read as read_spec, read_exr_doubles,
};
pub use output::{Channels, Output, write_image};
pub use pixels::{
    GrayImage, Mask, RgbImage, read_gray, read_mask, read_rgb, read_stored_rgb, to_linear,
    to_linear_f64, to_srgb,
};
pub use raw::{RawOptions, read_raw_preview};
pub use remap::{contains, remap, remap_by, sample_linear};
pub use resize::{Filter, Taps, downscale, downscale_with, resize_with};
pub use rgba::{RgbaImage, read_linear_rgba, read_rgba, read_rgba_in};
pub use sensor_db::{Sensor, SensorDatabase};
pub use strips::{Packing, StripReader, StripWriter};
pub use write::{
    Attribute, Storage, Windows, exr_attributes, write_exr_channel, write_exr_labels,
    write_exr_rgb, write_exr_rgba, write_rgb8, write_rgba,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read the image '{path}': {source}")]
    Size {
        path: PathBuf,
        source: imagesize::ImageError,
    },
    #[error("cannot read the image '{path}': {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("cannot read the image '{path}': {source}")]
    Exr {
        path: PathBuf,
        source: exr::error::Error,
    },
    #[error("cannot write the image '{path}': {source}")]
    Write {
        path: PathBuf,
        source: exr::error::Error,
    },
    #[error("cannot read the image '{path}': {source}")]
    Decode {
        path: PathBuf,
        source: image::ImageError,
    },
    #[error("cannot read the image '{0}': images with two channels are not supported")]
    TwoChannels(PathBuf),
    #[error("the image '{0}' does not hold whole numbers")]
    NotLabels(PathBuf),
    #[error("cannot read the image '{0}': only gray, RGB and RGBA EXR images are supported")]
    Channels(PathBuf),
    #[error("cannot read the color configuration '{path}': {source}")]
    ColorConfig { path: PathBuf, source: ocio::Error },
    #[error(
        "cannot convert the colors of '{0}': no color configuration, set ALICEVISION_ROOT or ALICEVISION_OCIO"
    )]
    NoColorConfig(PathBuf),
    #[error("cannot convert the colors of '{path}': {source}")]
    Color { path: PathBuf, source: ocio::Error },
    #[error("cannot read the camera RAW file '{path}': {message}")]
    Raw { path: PathBuf, message: String },
    #[error("cannot read the photo '{path}': {message}")]
    Heif { path: PathBuf, message: String },
    #[error("cannot read the image '{path}': its colors are {space}, not linear")]
    NotLinear { path: PathBuf, space: String },
    #[error("cannot read the image '{0}': its format is not supported")]
    Unsupported(PathBuf),
    #[error("cannot write the image '{0}': only exr, jpg, png and tif can be written")]
    UnsupportedOutput(PathBuf),
}

impl Error {
    fn size(path: &Path, source: imagesize::ImageError) -> Self {
        let path = path.to_owned();
        Self::Size { path, source }
    }

    fn io(path: &Path, source: io::Error) -> Self {
        let path = path.to_owned();
        Self::Io { path, source }
    }
}

/// The width and height of an image in pixels, as stored: an orientation in its metadata is not
/// applied. Only the header of the file is read.
pub fn dimensions(path: &Path) -> Result<(u64, u64), Error> {
    if heif::is_file(path)? {
        let header = heif::header(path)?;
        return Ok((header.width.into(), header.height.into()));
    }
    let size = imagesize::size(path).map_err(|source| Error::size(path, source))?;
    Ok((size.width as u64, size.height as u64))
}
