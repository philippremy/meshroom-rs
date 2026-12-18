//! Images, sensor database and lens profiles.
//!
//! Ports the upstream modules: image, lensCorrectionProfile, sensorDB, imageMasking.

mod metadata;
mod sensor_db;

use std::io;
use std::path::{Path, PathBuf};

pub use metadata::{ImageSpec, is_image, is_raw, is_unread_image, read as read_spec};
pub use sensor_db::{Sensor, SensorDatabase};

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
    #[error("cannot read the image '{0}': camera RAW files are not supported yet")]
    Raw(PathBuf),
    #[error("cannot read the image '{0}': its format is not supported")]
    Unsupported(PathBuf),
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
    let size = imagesize::size(path).map_err(|source| Error::size(path, source))?;
    Ok((size.width as u64, size.height as u64))
}
