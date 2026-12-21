//! Loading and saving scene files, by extension.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use av_core::Version;

use crate::{Parts, SfmData, View, abc, baf, folders, gt, json, ply, usd};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("USD: {0}")]
    Usd(String),
    #[error("PLY: {0}")]
    Ply(String),
    #[error("Alembic: {0}")]
    Alembic(String),
    #[error(".baf files can only be written")]
    BafInput,
    #[error("{0}")]
    GroundTruth(String),
    #[error(transparent)]
    Image(#[from] av_image::Error),
    #[error("invalid scene: {0}")]
    Invalid(String),
    #[error("file version {0} is newer than the supported {supported}", supported = json::VERSION)]
    TooRecent(Version),
    #[error("the file extension '{0}' is not supported yet")]
    Extension(String),
}

impl Error {
    pub(crate) fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.to_owned();
        |source| Self::Io { path, source }
    }
}

/// The formats, by file extension.
#[derive(Clone, Copy)]
enum Format {
    Json,
    /// `.usda` is text; `.usdc` and `.usd` are binary.
    Usd {
        binary: bool,
    },
    Ply,
    Abc,
    /// Written only.
    Baf,
}

fn format_of(path: &Path) -> Result<Format, Error> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("sfm" | "json") => Ok(Format::Json),
        Some("usda") => Ok(Format::Usd { binary: false }),
        Some("usd" | "usdc") => Ok(Format::Usd { binary: true }),
        Some("ply") => Ok(Format::Ply),
        Some("abc") => Ok(Format::Abc),
        Some("baf") => Ok(Format::Baf),
        other => Err(Error::Extension(other.unwrap_or_default().to_owned())),
    }
}

/// Reads a `.sfm` file whose views are still to be completed, as `cameraInit` takes it: the
/// views are returned apart, since they may have no identifier yet.
pub fn load_incomplete(path: &Path) -> Result<(SfmData, Vec<View>), Error> {
    match format_of(path)? {
        Format::Json => {
            let bytes = fs::read(path).map_err(Error::io(path))?;
            let base = folders::base_of(path).map_err(Error::io(path))?;
            json::partial_from_value(&serde_json::from_slice(&bytes)?, &base)
        }
        _ => Err(Error::Extension(
            path.extension()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        )),
    }
}

/// Reads a scene file, or the folder of a ground truth dataset.
pub fn load(path: &Path) -> Result<SfmData, Error> {
    if path.is_dir() {
        let data = gt::read(path)?;
        check_references(&data)?;
        return Ok(data);
    }
    let data = match format_of(path)? {
        Format::Json => {
            let bytes = fs::read(path).map_err(Error::io(path))?;
            let base = folders::base_of(path).map_err(Error::io(path))?;
            json::from_value(&serde_json::from_slice(&bytes)?, &base)?
        }
        Format::Usd { .. } => usd::read(path)?,
        Format::Ply => ply::read(path)?,
        Format::Abc => abc::read(path)?,
        Format::Baf => return Err(Error::BafInput),
    };
    check_references(&data)?;
    Ok(data)
}

/// Creates `path` with `write`, replacing it only once everything is written.
fn replace(path: &Path, write: impl FnOnce(&Path) -> Result<(), Error>) -> Result<(), Error> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}-{nanos:x}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);

    let written =
        write(&temporary).and_then(|()| fs::rename(&temporary, path).map_err(Error::io(path)));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

fn write_layer(data: &openusd::sdf::Data, path: &Path, binary: bool) -> Result<(), Error> {
    let written = if binary {
        openusd::usdc::CrateWriter::write_to_file(data, path)
    } else {
        openusd::usda::TextWriter::write_to_file(data, path)
    };
    written.map_err(|e| Error::Usd(e.to_string()))
}

pub fn save(data: &SfmData, path: &Path, parts: Parts) -> Result<(), Error> {
    let format = format_of(path)?;
    let base = folders::base_of(path).map_err(Error::io(path))?;
    match format {
        Format::Json => {
            let value = json::to_value(data, parts, &base);
            replace(path, |file| {
                json::write(&value, file).map_err(Error::io(path))
            })
        }
        Format::Ply => {
            // As upstream, the name asks for a binary file.
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let binary = name.contains(".bin.");
            replace(path, |file| ply::write(data, parts, file, binary))
        }
        Format::Abc => replace(path, |file| abc::write(data, parts, file, &base)),
        Format::Baf => {
            let mut name = path.file_stem().unwrap_or_default().to_os_string();
            name.push("_imgList.txt");
            replace(&path.with_file_name(name), |file| {
                baf::write_image_list(data, parts, file)
            })?;
            replace(path, |file| baf::write(data, parts, file))
        }
        Format::Usd { binary } => {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            let payload_name = format!("{stem}_landmarks.usdc");
            let layers = usd::layers(data, parts, &base, &payload_name)
                .map_err(|e| Error::Usd(e.to_string()))?;
            // The landmarks first, so that the scene never names a file that is not there.
            if let Some(payload) = &layers.payload {
                replace(&path.with_file_name(&payload_name), |file| {
                    write_layer(payload, file, true)
                })?;
            }
            replace(path, |file| write_layer(&layers.main, file, binary))
        }
    }
}

/// Every intrinsic and rig that a view names must exist.
fn check_references(data: &SfmData) -> Result<(), Error> {
    let used: BTreeSet<_> = data.views.values().filter_map(|v| v.intrinsic).collect();
    if let Some(id) = used.iter().find(|id| !data.intrinsics.contains_key(id)) {
        return Err(Error::Invalid(format!(
            "intrinsic {id} is used but not declared"
        )));
    }
    if used.len() != data.intrinsics.len() {
        tracing::warn!(
            "{} intrinsics declared but {} used",
            data.intrinsics.len(),
            used.len()
        );
    }

    let used: BTreeSet<_> = data
        .views
        .values()
        .filter_map(|v| Some(v.rig?.rig))
        .collect();
    if let Some(id) = used.iter().find(|id| !data.rigs.contains_key(id)) {
        return Err(Error::Invalid(format!("rig {id} is used but not declared")));
    }
    if used.len() != data.rigs.len() {
        tracing::warn!("{} rigs declared but {} used", data.rigs.len(), used.len());
    }
    Ok(())
}
