//! Plugins: folders that add node types to Meshroom, with the programs that
//! compute them. The format is described in `docs/plugins.md`. It is not
//! upstream's, whose plugins are Python code.

use std::{
    collections::{BTreeMap, HashSet},
    env,
    ffi::OsString,
    fs,
    path::{Component, Path, PathBuf, absolute},
    process::Command,
    sync::OnceLock,
};

use serde::Deserialize;

use crate::{
    desc::{Kind, MrNodeType, NodeType, Registry, builtin},
    downloads::{self, Download, VOCABULARY_TREE},
    gstreamer::{self, GSTREAMER},
};

/// The folders plugins are looked for in, after the user's own.
const VARIABLE: &str = "MESHROOM_PLUGINS_PATH";
/// The file that makes a folder a plugin.
const DESCRIPTION: &str = "plugin.json";
/// Where a plugin that is a macOS bundle has that file and its data, and its
/// library and executables.
const BUNDLE: [&str; 2] = ["Contents/Resources", "Contents/MacOS"];
/// The program that runs those in plugins' libraries, in packages and as Cargo
/// builds it, and the variable that names another.
const WORKER: [&str; 2] = ["MeshroomWorker", "meshroom-worker"];
const WORKER_VARIABLE: &str = "MESHROOM_WORKER";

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
    /// The name of the library its programs are in, without what the system
    /// puts around it.
    #[serde(default)]
    library: Option<String>,
    /// What the names of programs begin with that it has for any node.
    #[serde(default)]
    programs: Option<String>,
    /// Environment variables to set to files of the plugin.
    #[serde(default)]
    variables: BTreeMap<String, String>,
    /// Where its description and data are.
    #[serde(skip)]
    pub folder: PathBuf,
    /// Where its library and executables are.
    #[serde(skip)]
    code: PathBuf,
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
        // Programs run in other folders than this one.
        let folders = folders.filter(|f| !f.as_os_str().is_empty());
        find(folders.map(|f| absolute(&f).unwrap_or(f)))
    })
}

/// Logs what was found. Apart from finding them, which comes before logging is
/// set up.
pub fn report() {
    let plugins = installed();
    for plugin in &plugins.loaded {
        tracing::info!("plugin {} {}", plugin.name, plugin.version);
    }
    for (folder, error) in &plugins.failed {
        tracing::warn!("the plugin '{}' is not loaded: {error}", folder.display());
    }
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
    static VIDEOS: Download = GSTREAMER;
    let plugins = installed().loaded.iter();
    std::iter::once(&TREE)
        .chain(gstreamer::is_offered().then_some(&VIDEOS))
        .chain(plugins.flat_map(|p| &p.downloads))
}

/// What the environment sets this variable to, which a download does not
/// replace.
pub fn from_environment(download: &Download) -> Option<String> {
    std::env::var(&*download.variable)
        .ok()
        .filter(|v| !v.is_empty())
}

/// The downloads that the commands of `nodes` need, by node, which the
/// environment does not give.
pub fn needed_downloads(commands: &[(String, String)]) -> Vec<(&'static Download, Vec<String>)> {
    let folder = downloads::folder();
    downloads()
        .filter_map(|download| {
            // The one that no command names: only the programs know it.
            let reads_videos = *download == gstreamer::GSTREAMER
                && from_environment(download).is_none()
                && folder.as_deref().and_then(|f| download.find(f)).is_none();
            let needs = |command: &str| {
                download.needed_by(command) || (reads_videos && gstreamer::is_needed_by(command))
            };
            let users: Vec<String> = commands
                .iter()
                .filter(|(_, command)| needs(command))
                .map(|(name, _)| name.clone())
                .collect();
            (!users.is_empty()).then_some((download, users))
        })
        .collect()
}

/// The variables that plugins set to files of theirs, the first of a name.
pub fn variables() -> BTreeMap<&'static str, PathBuf> {
    let mut variables = BTreeMap::new();
    for plugin in &installed().loaded {
        for (name, file) in &plugin.variables {
            let path = plugin.folder.join(file);
            if path.exists() {
                variables.entry(name.as_str()).or_insert(path);
            }
        }
    }
    variables
}

/// A way to run a program.
#[derive(Clone, Debug, PartialEq)]
pub enum Launch {
    /// The worker, which loads the library that has it.
    Library { worker: PathBuf, library: PathBuf },
    /// An executable.
    Executable(PathBuf),
}

impl Launch {
    /// The command for the program that a command line calls `name`.
    pub fn command(&self, name: &str) -> Command {
        match self {
            Self::Library { worker, library } => {
                let mut command = crate::compute::program(worker);
                command.arg(library).arg(name);
                command
            }
            Self::Executable(path) => crate::compute::program(path),
        }
    }

    /// Whether this exit code says that the program was not run this way, so
    /// that the next one is to be tried.
    pub fn failed_to_start(&self, code: Option<i32>) -> bool {
        let codes = [
            meshroom_plugin::NOT_LOADED,
            meshroom_plugin::NO_SUCH_PROGRAM,
        ];
        matches!(self, Self::Library { .. }) && code.is_some_and(|c| codes.contains(&c))
    }
}

/// The ways to run the program that a node's command calls `name`, to be tried
/// in this order: those of the node's plugin, those of the plugins that have
/// programs of such names, and the executable of that name on the path. A
/// plugin's library comes before its executable. There is at least one.
pub fn launches(node: &NodeType, name: &str) -> Vec<Launch> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    let worker = FOUND.get_or_init(worker);
    launches_of(&installed().loaded, worker.as_deref(), node, name)
}

fn launches_of(
    plugins: &[Plugin],
    worker: Option<&Path>,
    node: &NodeType,
    name: &str,
) -> Vec<Launch> {
    let own = plugins
        .iter()
        .filter(|p| node.plugin.as_ref() == Some(&p.folder));
    let others = plugins.iter().filter(|p| {
        let has = p.programs.as_ref().is_some_and(|p| name.starts_with(p));
        has && node.plugin.as_ref() != Some(&p.folder)
    });
    let mut launches = Vec::new();
    if is_name(name) {
        for plugin in own.chain(others) {
            if let (Some(worker), Some(library)) = (worker, plugin.library()) {
                launches.push(Launch::Library {
                    worker: worker.to_owned(),
                    library,
                });
            }
            let executable = format!("{name}{}", env::consts::EXE_SUFFIX);
            let executable = plugin.code.join(executable);
            if executable.is_file() {
                launches.push(Launch::Executable(executable));
            }
        }
    }
    launches.push(Launch::Executable(name.into()));
    launches
}

/// `MeshroomWorker`: next to this executable, or in a macOS bundle's `Helpers`.
fn worker() -> Option<PathBuf> {
    let named = env::var_os(WORKER_VARIABLE).filter(|v: &OsString| !v.is_empty());
    if named.is_some() {
        return named.and_then(|path| absolute(path).ok());
    }
    let executable = env::current_exe().ok()?;
    // Through links to where it is; not on Windows, where that gives paths
    // that many programs cannot use.
    let executable = if cfg!(windows) {
        executable
    } else {
        executable.canonicalize().ok()?
    };
    let folder = executable.parent()?;
    let folders = [folder.to_owned(), folder.parent()?.join("Helpers")];
    let files = folders.iter().flat_map(|folder| {
        WORKER.map(|name| folder.join(format!("{name}{}", env::consts::EXE_SUFFIX)))
    });
    files.into_iter().find(|file| file.is_file())
}

/// What the names of AliceVision's programs begin with.
const ALICEVISION: &str = "aliceVision_";

/// The names of the node types built into Meshroom that run programs whose
/// names begin with this.
fn builtin_nodes(programs: &str) -> impl Iterator<Item = &'static str> {
    let nodes = builtin().iter();
    nodes
        .filter(move |n| n.command_line.starts_with(programs))
        .map(|n| n.name.as_str())
}

/// AliceVision's node types, if no plugin has its programs, which are then
/// those on the path.
pub fn alicevision_on_path() -> Option<Vec<&'static str>> {
    let mut claimed = installed()
        .loaded
        .iter()
        .filter_map(|p| p.programs.as_ref());
    let has = claimed.any(|programs| programs == ALICEVISION);
    (!has).then(|| builtin_nodes(ALICEVISION).collect())
}

impl Plugin {
    /// The names of the node types it computes: its own, and Meshroom's that
    /// run its programs.
    pub fn computes(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.nodes.iter().map(|n| n.name.as_str()).collect();
        if let Some(programs) = &self.programs {
            // Not `extend`, for which all would have to live for ever.
            for name in builtin_nodes(programs) {
                names.push(name);
            }
        }
        names
    }

    /// The file of its library, if it is there for this system.
    fn library(&self) -> Option<PathBuf> {
        let name = self.library.as_ref()?;
        let (prefix, suffix) = (env::consts::DLL_PREFIX, env::consts::DLL_SUFFIX);
        // A macOS bundle's has its plain name.
        [format!("{prefix}{name}{suffix}"), name.clone()]
            .into_iter()
            .map(|file| self.code.join(file))
            .find(|file| file.is_file())
    }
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
    if place(folder).is_some() {
        return vec![folder.to_owned()];
    }
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<PathBuf> = entries
        .map(|entry| entry.path())
        .filter(|path| place(path).is_some())
        .collect();
    found.sort();
    found
}

/// Where the plugin in this folder has its description and data, and where its
/// library and executables, if it is one: in the folder itself and its `bin`,
/// or where a macOS bundle has them.
fn place(folder: &Path) -> Option<(PathBuf, PathBuf)> {
    let bundle = BUNDLE.map(|part| folder.join(part));
    let places = [(folder.to_owned(), folder.join("bin")), bundle.into()];
    places
        .into_iter()
        .find(|(data, _)| data.join(DESCRIPTION).is_file())
}

fn load(folder: &Path) -> Result<Plugin, String> {
    let (folder, code) = place(folder).ok_or("it is no plugin")?;
    let read = |path: &Path| {
        fs::read_to_string(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))
    };
    let mut plugin: Plugin = serde_json::from_str(&read(&folder.join(DESCRIPTION))?)
        .map_err(|e| format!("{DESCRIPTION}: {e}"))?;
    plugin.folder = folder.clone();
    plugin.code = code;
    if let Some(name) = plugin.library.as_ref().filter(|name| !is_name(name)) {
        return Err(format!("its library is '{name}', which is not a name"));
    }
    if plugin.programs.as_ref().is_some_and(String::is_empty) {
        return Err("it claims all programs".into());
    }
    if let Some(file) = plugin.variables.values().find(|file| !is_inside(file)) {
        return Err(format!("a variable is a file outside of it: {file}"));
    }
    for download in &mut plugin.downloads {
        check(download).map_err(|e| format!("the download '{}' {e}", download.name))?;
        if let Some(license) = &mut download.license {
            license.text = read(&folder.join(&*license.file))?;
        }
    }

    // It may have only programs.
    let entries = fs::read_dir(folder.join("nodes")).into_iter().flatten();
    let mut files: Vec<PathBuf> = entries
        .flatten()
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
        node.plugin = Some(folder.clone());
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
        && !is_inside(&license.file)
    {
        return Err(format!("has its licence outside of it: {}", license.file));
    }
    Ok(())
}

/// Whether this path stays in the folder it is relative to.
fn is_inside(path: &str) -> bool {
    (Path::new(path).components()).all(|c| matches!(c, Component::Normal(_)))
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
    fn plugins_add_nodes() {
        let root = scratch("add");
        plugin(&root, "a", r#"{"name": "A", "version": "1"}"#, NODE);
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

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn programs_are_tried_in_order() {
        let root = scratch("programs");
        let description = r#"{"name": "A", "version": "1", "library": "Mine"}"#;
        let own = plugin(&root, "own", description, NODE);
        // One that is a macOS bundle, and has programs for others.
        let bundle = root.join("Other.bundle/Contents");
        let [data, code] = [bundle.join("Resources"), bundle.join("MacOS")];
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&code).unwrap();
        let description = r#"{"name": "B", "version": "1", "library": "Other",
            "programs": "other_", "variables": {"DATA": "data.txt"}}"#;
        fs::write(data.join(DESCRIPTION), description).unwrap();
        let found = find([root.clone()].into_iter());
        assert_eq!((found.loaded.len(), found.failed.len()), (2, 0));

        let node = found.loaded.iter().find_map(|p| p.nodes.first()).unwrap();
        let worker = Path::new("/worker");
        let launches = |node, name| launches_of(&found.loaded, Some(worker), node, name);
        let on_path = |name: &str| Launch::Executable(name.into());
        assert_eq!(launches(node, "mine"), [on_path("mine")]);

        let suffix = env::consts::EXE_SUFFIX;
        let executable = own.join("bin").join(format!("mine{suffix}"));
        let (prefix, extension) = (env::consts::DLL_PREFIX, env::consts::DLL_SUFFIX);
        let library = own.join("bin").join(format!("{prefix}Mine{extension}"));
        fs::create_dir_all(own.join("bin")).unwrap();
        fs::write(&executable, "").unwrap();
        fs::write(&library, "").unwrap();
        fs::write(code.join("Other"), "").unwrap();
        let from = |library: PathBuf| Launch::Library {
            worker: worker.to_owned(),
            library,
        };
        assert_eq!(
            launches(node, "mine"),
            [
                from(library.clone()),
                Launch::Executable(executable.clone()),
                on_path("mine")
            ]
        );
        // Without a worker, the executable is left.
        assert_eq!(
            launches_of(&found.loaded, None, node, "mine"),
            [Launch::Executable(executable), on_path("mine")]
        );
        let builtin = builtin().get("CameraInit").unwrap();
        assert_eq!(launches(builtin, "mine"), [on_path("mine")]);
        let other = from(code.join("Other"));
        assert_eq!(
            launches(builtin, "other_a"),
            [other.clone(), on_path("other_a")]
        );
        assert_eq!(
            launches(node, "other_a"),
            [from(library), other.clone(), on_path("other_a")]
        );
        assert_eq!(launches(builtin, "../other_a"), [on_path("../other_a")]);

        assert!(other.failed_to_start(Some(126)) && other.failed_to_start(Some(127)));
        assert!(!other.failed_to_start(Some(1)) && !other.failed_to_start(None));
        assert!(!on_path("mine").failed_to_start(Some(127)));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_plugins_files_are_in_it() {
        let root = scratch("files");
        for (extra, good) in [
            (r#""library": "../Mine""#, false),
            (r#""programs": """#, false),
            (r#""variables": {"A": "../a"}"#, false),
            (r#""variables": {"A": "/a"}"#, false),
            (r#""variables": {"A": "data/a"}"#, true),
        ] {
            let description = format!(r#"{{"name": "A", "version": "1", {extra}}}"#);
            let folder = plugin(&root, "a", &description, NODE);
            assert_eq!(load(&folder).is_ok(), good, "{extra}");
        }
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
        assert!(
            env::var_os("MESHROOM_DOWNLOAD_CHECK").is_some(),
            "set MESHROOM_DOWNLOAD_CHECK=1"
        );
        let folder = downloads::folder().unwrap();
        for download in installed().loaded.iter().flat_map(|p| &p.downloads) {
            let received = AtomicU64::new(0);
            let path = download.fetch(&folder, &received, &AtomicBool::new(false));
            assert_eq!(path.ok(), download.find(&folder));
            assert_eq!(received.load(Ordering::Relaxed), download.size());
        }
    }
}
