//! Meshroom's project and template files (`.mg`).
//!
//! The file is kept as it was read, so that what this crate does not model is
//! written back unchanged.

use std::{fs, io, path::Path};

use serde_json::{Map, Value};

use crate::python;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("not a Meshroom project: no \"graph\" object")]
    NotAProject,
}

#[derive(Debug, Clone)]
pub struct Project {
    root: Value,
}

impl Project {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let root: Value = serde_json::from_str(text)?;
        match root.get("graph") {
            Some(Value::Object(_)) => Ok(Self { root }),
            _ => Err(Error::NotAProject),
        }
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, Error> {
        Self::parse(&fs::read_to_string(path)?)
    }

    /// The file's text, written the way Meshroom writes it.
    pub fn to_text(&self) -> String {
        python::json(&self.root)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        Ok(fs::write(path, self.to_text())?)
    }

    /// The nodes by name, in the order of the file.
    pub fn nodes(&self) -> &Map<String, Value> {
        self.root["graph"]
            .as_object()
            .expect("checked when parsing")
    }

    pub fn file_version(&self) -> Option<&str> {
        self.root.get("header")?.get("fileVersion")?.as_str()
    }
}
