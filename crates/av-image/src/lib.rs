//! Images, sensor database and lens profiles.
//!
//! Ports the upstream modules: image, lensCorrectionProfile, sensorDB, imageMasking.

use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
#[error("cannot read the image '{path}': {source}")]
pub struct Error {
    path: PathBuf,
    source: imagesize::ImageError,
}

/// The width and height of an image in pixels, as stored: an orientation in its metadata is not
/// applied. Only the header of the file is read.
pub fn dimensions(path: &Path) -> Result<(u64, u64), Error> {
    let size = imagesize::size(path).map_err(|source| Error {
        path: path.to_owned(),
        source,
    })?;
    Ok((size.width as u64, size.height as u64))
}
