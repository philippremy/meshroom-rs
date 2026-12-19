//! Meshroom's project and template files (`.mg`).
//!
//! The file is kept as it was read, so that what this crate does not model is
//! written back unchanged.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};

use crate::{evaluate::link_path, python};

/// The cache folder of a project, next to its file.
const CACHE_FOLDER: &str = "MeshroomCache";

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
    pub(crate) root: Value,
    /// The values of inputs while they are linked, which unlinking gives back:
    /// (node, path) to value. Not in the file: a link read from it hides the
    /// default.
    pub(crate) held: BTreeMap<(String, String), Value>,
}

impl Project {
    pub fn parse(text: &str) -> Result<Self, Error> {
        Self::from_value(python::parse_json(text)?)
    }

    /// A project from a file's JSON, read already.
    pub fn from_value(root: Value) -> Result<Self, Error> {
        match root.get("graph") {
            Some(Value::Object(_)) => Ok(Self {
                root,
                held: BTreeMap::new(),
            }),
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
        self.header("fileVersion")?.as_str()
    }

    /// A value of the header.
    pub fn header(&self, key: &str) -> Option<&Value> {
        self.root.get("header")?.get(key)
    }

    /// Whether Meshroom opens the file at `path` as a pipeline to start from,
    /// which has no cache of its own.
    pub fn is_template(&self, path: &Path) -> bool {
        let extension = path.extension().map(|e| e.to_ascii_lowercase());
        extension.is_some_and(|e| e == "mgt")
            || self.header("template").and_then(Value::as_bool) == Some(true)
    }

    /// The cache folder of the project at `path`: the one its header names if
    /// that exists, else `MeshroomCache` next to it.
    pub fn cache_dir(&self, path: &Path) -> PathBuf {
        let folder = path.parent().unwrap_or(Path::new(""));
        if let Some(explicit) = self.header("cacheDir") {
            let named = |key: &str| explicit[key].as_str().filter(|v| !v.is_empty());
            if let (Some(absolute), Some(relative)) =
                (named("absoluteCacheDir"), named("relativeCacheDir"))
            {
                for candidate in [PathBuf::from(absolute), folder.join(relative)] {
                    if candidate.is_dir() {
                        return candidate;
                    }
                }
            }
        }
        folder.join(CACHE_FOLDER)
    }

    /// The links into a node, from the file alone, so that they are known for
    /// nodes of unknown types too: (attribute, `Node.attribute`). A link whose
    /// node is missing is left out.
    pub fn links(&self, node: &str) -> Vec<(String, String)> {
        fn walk(path: String, value: &Value, out: &mut Vec<(String, String)>) {
            match value {
                Value::String(text) => {
                    if let Some(source) = link_path(text) {
                        out.push((path, source.into()));
                    }
                }
                Value::Array(items) => {
                    for (i, item) in items.iter().enumerate() {
                        walk(format!("{path}[{i}]"), item, out);
                    }
                }
                Value::Object(items) => {
                    for (name, item) in items {
                        walk(format!("{path}.{name}"), item, out);
                    }
                }
                _ => {}
            }
        }
        let mut links = Vec::new();
        for section in ["inputs", "internalInputs"] {
            let attributes = self.nodes().get(node).and_then(|n| n[section].as_object());
            for (name, value) in attributes.into_iter().flatten() {
                walk(name.clone(), value, &mut links);
            }
        }
        links.retain(|(_, source)| {
            let node = source.split_once('.').map(|(node, _)| node);
            node.is_some_and(|n| self.nodes().contains_key(n))
        });
        links
    }

    /// The name Meshroom shows for a node: the one the user gave it, else its
    /// name without `_1`.
    pub fn label(&self, node: &str) -> String {
        let given = self.nodes().get(node).and_then(|n| {
            let label = n["internalInputs"]["label"].as_str()?.trim();
            (!label.is_empty()).then(|| label.to_owned())
        });
        given.unwrap_or_else(|| match node.rsplit_once('_') {
            Some((kind, "1")) => kind.into(),
            Some((kind, number)) if number.parse::<u32>().is_ok() => format!("{kind}{number}"),
            _ => node.into(),
        })
    }

    /// Sets a value of the file's header.
    pub fn set_header(&mut self, key: &str, value: Value) {
        if !self.root.get("header").is_some_and(Value::is_object) {
            self.root["header"] = Value::Object(Map::new());
        }
        self.root["header"][key] = value;
    }

    /// Takes the nodes of one type out, as a new project from a template does
    /// with the output nodes.
    pub fn remove_type(&mut self, node_type: &str) {
        let graph = self.root["graph"]
            .as_object_mut()
            .expect("checked when parsing");
        graph.retain(|_, node| node["nodeType"] != node_type);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_labels() {
        let project = Project::parse(
            r#"{"graph": {
                "A_1": {"inputs": {}},
                "B_2": {"inputs": {"input": "{A_1.output}", "folders": ["x", "{A_1.output}"],
                                   "gone": "{C_1.output}", "group": {"a": "{A_1.input}"}},
                        "internalInputs": {"label": "  ", "flowInputs": ["{A_1.flowOutput}"]}},
                "B_3": {"internalInputs": {"label": "Mine"}}
            }}"#,
        )
        .unwrap();
        let links = project.links("B_2");
        let links: Vec<_> = links
            .iter()
            .map(|(a, s)| (a.as_str(), s.as_str()))
            .collect();
        assert_eq!(
            links,
            [
                ("input", "A_1.output"),
                ("folders[1]", "A_1.output"),
                ("group.a", "A_1.input"),
                ("flowInputs[0]", "A_1.flowOutput"),
            ]
        );
        assert_eq!(project.label("A_1"), "A");
        assert_eq!(project.label("B_2"), "B2");
        assert_eq!(project.label("B_3"), "Mine");
    }

    #[test]
    fn cache_folder() {
        let project = |header: &str| {
            Project::parse(&format!(r#"{{"header": {header}, "graph": {{}}}}"#)).unwrap()
        };
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let file = here.join("p.mg");
        assert_eq!(project("{}").cache_dir(&file), here.join("MeshroomCache"));
        let explicit = |absolute: &str| {
            format!(
                r#"{{"cacheDir": {{"absoluteCacheDir": "{absolute}", "relativeCacheDir": "src"}}}}"#
            )
        };
        let tests = here.join("tests");
        let found = project(&explicit(tests.to_str().unwrap())).cache_dir(&file);
        assert_eq!(found, tests);
        let moved = project(&explicit("/nowhere/at/all")).cache_dir(&file);
        assert_eq!(moved, here.join("src"));
    }
}
