//! Plugins: folders that add node types to Meshroom, with the programs that
//! compute them. The format is described in `docs/plugins.md`. It is not
//! upstream's, whose plugins are Python code.

use std::{
    collections::HashSet,
    env, fs,
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

use serde::Deserialize;

use crate::{
    desc::{Kind, MrNodeType, NodeType, Registry, builtin},
    downloads::{self, Download, VOCABULARY_TREE},
};

/// The folders plugins are looked for in, after the user's own.
const VARIABLE: &str = "MESHROOM_PLUGINS_PATH";
/// The file that makes a folder a plugin.
const DESCRIPTION: &str = "plugin.json";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Plugin {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// The licence of the plugin itself.
    #[serde(default)]
    pub license: String,
    /// What its nodes need that is too large to come with it.
    #[serde(default)]
    pub downloads: Vec<Download>,
    #[serde(skip)]
    pub folder: PathBuf,
    #[serde(skip)]
    pub nodes: Vec<NodeType>,
}

/// What was found when Meshroom started.
#[derive(Debug, Default)]
pub struct Plugins {
    pub loaded: Vec<Plugin>,
    /// The folders that could not be loaded, and why.
    pub failed: Vec<(PathBuf, String)>,
}

/// The folder where the user installs plugins, each a folder in it.
pub fn folder() -> Option<PathBuf> {
    Some(downloads::data_folder()?.join("Plugins"))
}

/// The plugins, found the first time this is called.
pub fn installed() -> &'static Plugins {
    static PLUGINS: OnceLock<Plugins> = OnceLock::new();
    PLUGINS.get_or_init(|| {
        let listed = env::var_os(VARIABLE).unwrap_or_default();
        let folders = folder().into_iter().chain(env::split_paths(&listed));
        let plugins = find(folders.filter(|f| !f.as_os_str().is_empty()));
        for plugin in &plugins.loaded {
            tracing::info!("plugin {} {}", plugin.name, plugin.version);
        }
        for (folder, error) in &plugins.failed {
            tracing::warn!("the plugin '{}' is not loaded: {error}", folder.display());
        }
        plugins
    })
}

/// AliceVision's nodes and the plugins'.
pub fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut registry = builtin().clone();
        for node in installed().loaded.iter().flat_map(|p| &p.nodes) {
            registry.insert(node.clone());
        }
        registry
    })
}

/// Everything that can be downloaded.
pub fn downloads() -> impl Iterator<Item = &'static Download> {
    static TREE: Download = VOCABULARY_TREE;
    let plugins = installed().loaded.iter();
    std::iter::once(&TREE).chain(plugins.flat_map(|p| &p.downloads))
}

/// The program that a node's command calls `name`: the plugin's, if it is a
/// plugin's node and that has it; else the one of that name on the path.
pub fn program(node: &NodeType, name: &str) -> PathBuf {
    let own = node.plugin.as_ref().map(|folder| {
        folder
            .join("bin")
            .join(format!("{name}{}", env::consts::EXE_SUFFIX))
    });
    own.filter(|_| is_name(name))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| name.into())
}

/// The plugins in these folders, each a plugin itself or a folder of them.
/// The first of a name counts, so that the user can replace one that came with
/// Meshroom.
fn find(folders: impl Iterator<Item = PathBuf>) -> Plugins {
    let mut plugins = Plugins::default();
    let mut names = HashSet::new();
    let mut nodes: HashSet<String> = builtin().iter().map(|n| n.name.clone()).collect();
    let mut variables = HashSet::from([VOCABULARY_TREE.variable]);
    for folder in folders {
        for folder in in_folder(&folder) {
            let plugin = match load(&folder) {
                Ok(plugin) => plugin,
                Err(error) => {
                    plugins.failed.push((folder, error));
                    continue;
                }
            };
            if !names.insert(plugin.name.clone()) {
                tracing::debug!("'{}' is there already", folder.display());
                continue;
            }
            let taken = (plugin.nodes.iter().map(|n| &n.name)).find(|n| nodes.contains(*n));
            if let Some(name) = taken {
                let error = format!("there is a node type {name} already");
                plugins.failed.push((folder, error));
                continue;
            }
            let taken = (plugin.downloads.iter()).find(|d| variables.contains(&d.variable));
            if let Some(download) = taken {
                let error = format!("{} is the variable of another download", download.variable);
                plugins.failed.push((folder, error));
                continue;
            }
            nodes.extend(plugin.nodes.iter().map(|n| n.name.clone()));
            variables.extend(plugin.downloads.iter().map(|d| d.variable.clone()));
            plugins.loaded.push(plugin);
        }
    }
    plugins
}

fn in_folder(folder: &Path) -> Vec<PathBuf> {
    if folder.join(DESCRIPTION).is_file() {
        return vec![folder.to_owned()];
    }
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<PathBuf> = entries
        .map(|entry| entry.path())
        .filter(|path| path.join(DESCRIPTION).is_file())
        .collect();
    found.sort();
    found
}

fn load(folder: &Path) -> Result<Plugin, String> {
    let read = |path: &Path| {
        fs::read_to_string(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))
    };
    let mut plugin: Plugin = serde_json::from_str(&read(&folder.join(DESCRIPTION))?)
        .map_err(|e| format!("{DESCRIPTION}: {e}"))?;
    plugin.folder = folder.to_owned();
    for download in &mut plugin.downloads {
        check(download).map_err(|e| format!("the download '{}' {e}", download.name))?;
        if let Some(license) = &mut download.license {
            license.text = read(&folder.join(&*license.file))?;
        }
    }

    let nodes = folder.join("nodes");
    let entries = fs::read_dir(&nodes)
        .map_err(|e| format!("cannot read '{}': {e}", nodes.display()))?
        .flatten();
    let mut files: Vec<PathBuf> = entries
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    for file in files {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let mut node: NodeType =
            serde_json::from_str(&read(&file)?).map_err(|e| format!("{name}: {e}"))?;
        if node.kind != Kind::CommandLine || node.mr_node_type != MrNodeType::Commandline {
            return Err(format!("{name}: a plugin's node has to run a program"));
        }
        node.plugin = Some(folder.to_owned());
        plugin.nodes.push(node);
    }
    Ok(plugin)
}

/// Downloads may only write to files of their own.
fn check(download: &Download) -> Result<(), String> {
    if download.files.is_empty() {
        return Err("has no files".into());
    }
    if download.files.len() > 1 && download.folder.is_none() {
        return Err("has several files but no folder".into());
    }
    let names = (download.files.iter().map(|f| &f.file)).chain(&download.folder);
    for name in names {
        if !is_name(name) {
            return Err(format!("wants to write to '{name}'"));
        }
    }
    let plain = (download.files.iter()).find(|f| !f.url.starts_with("https://"));
    if let Some(file) = plain {
        return Err(format!("does not use HTTPS: {}", file.url));
    }
    if let Some(license) = &download.license
        && !(Path::new(&*license.file).components()).all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(format!("has its licence outside of it: {}", license.file));
    }
    Ok(())
}

/// Whether it is the name of a file or folder, not a path to one.
fn is_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(_)))
        && parts.next().is_none()
        && !name.contains(['/', '\\'])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NODE: &str = r#"{"name": "Mine", "version": "1.0", "kind": "commandLine",
        "mrNodeType": "COMMANDLINE", "commandLine": "mine {allParams}",
        "inputs": [], "outputs": []}"#;

    fn plugin(root: &Path, folder: &str, description: &str, node: &str) -> PathBuf {
        let folder = root.join(folder);
        fs::create_dir_all(folder.join("nodes")).unwrap();
        fs::write(folder.join(DESCRIPTION), description).unwrap();
        fs::write(folder.join("nodes/Mine.json"), node).unwrap();
        folder
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/meshroom-test/plugins")
            .join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn plugins_add_nodes_and_programs() {
        let root = scratch("add");
        let good = plugin(&root, "a", r#"{"name": "A", "version": "1"}"#, NODE);
        // The same again, as if it came with Meshroom.
        plugin(&root, "b", r#"{"name": "A", "version": "0"}"#, NODE);
        plugin(&root, "c", r#"{"name": "C", "version": "1"}"#, NODE);
        let own = NODE.replace("Mine", "CameraInit");
        plugin(&root, "d", r#"{"name": "D", "version": "1"}"#, &own);
        plugin(&root, "e", "{", NODE);
        let found = find([root.clone(), root.join("none")].into_iter());
        assert_eq!(found.loaded.len(), 1);
        assert_eq!(found.loaded[0].version, "1");
        let failed: Vec<_> = found.failed.iter().map(|f| f.1.as_str()).collect();
        assert_eq!(failed.len(), 3, "{failed:?}");
        assert_eq!(failed[0], "there is a node type Mine already");
        assert_eq!(failed[1], "there is a node type CameraInit already");

        let node = &found.loaded[0].nodes[0];
        assert_eq!(program(node, "mine"), Path::new("mine"));
        let own = good
            .join("bin")
            .join(format!("mine{}", env::consts::EXE_SUFFIX));
        fs::create_dir_all(good.join("bin")).unwrap();
        fs::write(&own, "").unwrap();
        assert_eq!(program(node, "mine"), own);
        assert_eq!(program(node, "other"), Path::new("other"));
        assert_eq!(
            program(builtin().get("CameraInit").unwrap(), "mine"),
            Path::new("mine")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn downloads_stay_in_their_folder() {
        let root = scratch("downloads");
        let description = |folder: &str, file: &str, url: &str| {
            format!(
                r#"{{"name": "A", "version": "1", "downloads": [{{"name": "M", "purpose": "",
                "variable": "MODEL", "folder": "{folder}", "license": {{"name": "L",
                "file": "license.txt"}}, "files": [{{"file": "{file}", "url": "{url}",
                "sha256": "", "size": 1}}]}}]}}"#
            )
        };
        let load = |text: String| {
            let folder = plugin(&root, "a", &text, NODE);
            fs::write(folder.join("license.txt"), "Agree.").unwrap();
            load(&folder)
        };
        let good = load(description("m", "a.onnx", "https://a/b")).unwrap();
        assert_eq!(good.downloads[0].license.as_ref().unwrap().text, "Agree.");
        assert!(load(description("../m", "a.onnx", "https://a/b")).is_err());
        assert!(load(description("m", "/a.onnx", "https://a/b")).is_err());
        assert!(load(description("m", "a.onnx", "http://a/b")).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    /// Downloads what the installed plugins need and is not there yet: set
    /// `MESHROOM_DOWNLOAD_CHECK=1`, `MESHROOM_PLUGINS_PATH` and
    /// `MESHROOM_DOWNLOADS`.
    #[test]
    #[ignore]
    fn the_plugins_downloads_work() {
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        if env::var_os("MESHROOM_DOWNLOAD_CHECK").is_none() {
            return;
        }
        let folder = downloads::folder().unwrap();
        for download in installed().loaded.iter().flat_map(|p| &p.downloads) {
            let received = AtomicU64::new(0);
            let path = download.fetch(&folder, &received, &AtomicBool::new(false));
            assert_eq!(path.ok(), download.find(&folder));
            assert_eq!(received.load(Ordering::Relaxed), download.size());
        }
    }
}
