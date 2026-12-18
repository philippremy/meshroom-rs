//! Loading and saving scene files, by extension.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use av_core::Version;

use crate::{Parts, SfmData, folders, json};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid scene: {0}")]
    Invalid(String),
    #[error("file version {0} is newer than the supported {supported}", supported = json::VERSION)]
    TooRecent(Version),
    #[error("the file extension '{0}' is not supported yet")]
    Extension(String),
}

impl Error {
    fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.to_owned();
        |source| Self::Io { path, source }
    }
}

fn check_extension(path: &Path) -> Result<(), Error> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("sfm" | "json") => Ok(()),
        other => Err(Error::Extension(other.unwrap_or_default().to_owned())),
    }
}

pub fn load(path: &Path) -> Result<SfmData, Error> {
    check_extension(path)?;
    let bytes = fs::read(path).map_err(Error::io(path))?;
    let base = folders::base_of(path).map_err(Error::io(path))?;
    let data = json::from_value(&serde_json::from_slice(&bytes)?, &base)?;
    check_references(&data)?;
    Ok(data)
}

/// Writes `data` to `path`, which is replaced only once everything is written.
pub fn save(data: &SfmData, path: &Path, parts: Parts) -> Result<(), Error> {
    check_extension(path)?;
    let base = folders::base_of(path).map_err(Error::io(path))?;
    let value = json::to_value(data, parts, &base);

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}-{nanos:x}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);

    let written = json::write(&value, &temporary).and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written.map_err(Error::io(path))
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
