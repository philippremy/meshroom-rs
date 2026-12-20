//! The recent projects of the home page, as upstream's `projectInfo.py`: what
//! each project file says, read as JSON without building its graph, and how
//! far it is computed, from the status files in its cache. Files are read on a
//! thread, as they may be on network storage.
//!
//! The list is kept where Qt's `QSettings` keeps upstream's, so both share it:
//! on macOS in the preferences of `com.alicevision.Meshroom`, on Linux in an
//! INI file. On Windows, where upstream's are in the registry, an INI file
//! where Qt would put one.

use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::UNIX_EPOCH,
};

use eframe::egui;
use serde_json::Value;

/// Upstream keeps at most this many.
const MOST: usize = 40;
const GROUP: &str = "RecentFiles";
const ARRAY: &str = "Projects";

/// Node types that are not computed, which upstream's status leaves out:
/// init, backdrop and inline nodes.
const NOT_COMPUTED: [&str; 15] = [
    "Backdrop",
    "InputCalibration",
    "InputInt",
    "InputFile",
    "InputString",
    "GraphInput",
    "GraphOutput",
    "ReadEnvVar",
    "AnySetNode",
    "MeshroomSceneParameter",
    "StringJoin",
    "UnwrapMeshroomSceneParam",
    "GetParentFolder",
    "PathJoin",
    "FlattenFiles",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    NotComputed,
    Partial,
    Computed,
    Scheduled,
    Running,
    Failed,
}

/// What the home page shows of a project file.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    /// The name of the template it was made from.
    pub source_template: Option<String>,
    pub image_count: usize,
    /// The first image, empty if there is none.
    pub thumbnail: String,
    /// When the file was changed, in milliseconds since 1970.
    pub modified: i64,
    pub status: Status,
    /// Whether a render farm computes it.
    pub on_farm: bool,
    pub computed_nodes: usize,
    pub total_nodes: usize,
    /// Chunks computed of all, 0 to 1.
    pub progress: f64,
    /// A node that failed, empty if none did.
    pub failed_node: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum File {
    Missing,
    /// There, but not a project that can be read.
    Unreadable,
    Read(Info),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: String,
    /// None until the file is read; assumed to be there until then.
    pub file: Option<File>,
}

impl Entry {
    pub fn info(&self) -> Option<&Info> {
        match &self.file {
            Some(File::Read(info)) => Some(info),
            _ => None,
        }
    }

    pub fn exists(&self) -> bool {
        self.file != Some(File::Missing)
    }
}

/// The recent projects, most recent first.
pub struct Recent {
    pub entries: Vec<Entry>,
    settings: Option<Settings>,
    /// The last request reading each file: an older one's result is dropped.
    requests: HashMap<String, u64>,
    last: u64,
    sender: mpsc::Sender<(u64, Vec<(String, File)>)>,
    receiver: mpsc::Receiver<(u64, Vec<(String, File)>)>,
    ctx: egui::Context,
}

impl Recent {
    /// The list kept in the settings file, its files being read.
    pub fn load(ctx: &egui::Context) -> Self {
        let settings = Settings::upstream();
        let paths = settings.as_ref().map(Settings::read).unwrap_or_default();
        let mut recent = Self::with(ctx, settings);
        recent.set(paths, None);
        recent
    }

    fn with(ctx: &egui::Context, settings: Option<Settings>) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            entries: Vec::new(),
            settings,
            requests: HashMap::new(),
            last: 0,
            sender,
            receiver,
            ctx: ctx.clone(),
        }
    }

    /// Puts a project first, as upstream does each time one is opened or saved.
    pub fn add(&mut self, path: &Path) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let path = path.display().to_string();
        let mut paths = vec![path.clone()];
        paths.extend(
            self.entries
                .iter()
                .map(|e| e.path.clone())
                .filter(|p| *p != path),
        );
        paths.truncate(MOST);
        self.save(&paths);
        self.set(paths, Some(vec![path]));
    }

    /// The folder of the most recent project, where upstream's file dialogs
    /// start when there is no project or it has no file.
    pub fn folder(&self) -> Option<PathBuf> {
        let first = Path::new(&self.entries.first()?.path);
        first.parent().filter(|f| f.is_dir()).map(Path::to_owned)
    }

    pub fn remove(&mut self, path: &str) {
        if !self.entries.iter().any(|e| e.path == path) {
            return;
        }
        let paths: Vec<String> = self
            .entries
            .iter()
            .map(|e| e.path.clone())
            .filter(|p| p != path)
            .collect();
        self.save(&paths);
        self.set(paths, Some(Vec::new()));
    }

    /// Reads the files again, for their status, unless they are being read.
    /// A computed project is read again only if its file changed: computing
    /// does not change it.
    pub fn refresh(&mut self) {
        if self.requests.is_empty() {
            let paths = self.entries.iter().map(|e| e.path.clone()).collect();
            self.read(paths, true);
        }
    }

    /// Takes what the thread read.
    pub fn poll(&mut self) {
        while let Ok((request, files)) = self.receiver.try_recv() {
            for (path, file) in files {
                if self.requests.get(&path) != Some(&request) {
                    continue;
                }
                self.requests.remove(&path);
                for entry in self.entries.iter_mut().filter(|e| e.path == path) {
                    entry.file = Some(file.clone());
                }
            }
        }
    }

    /// Keeps the entries of the paths known; reads `fresh`, else the new ones.
    fn set(&mut self, paths: Vec<String>, fresh: Option<Vec<String>>) {
        let known: HashMap<String, Entry> = self
            .entries
            .drain(..)
            .map(|e| (e.path.clone(), e))
            .collect();
        let fresh = fresh.unwrap_or_else(|| {
            paths
                .iter()
                .filter(|p| !known.contains_key(*p))
                .cloned()
                .collect()
        });
        self.entries = paths
            .into_iter()
            .map(|path| {
                known
                    .get(&path)
                    .cloned()
                    .unwrap_or(Entry { path, file: None })
            })
            .collect();
        if !fresh.is_empty() {
            self.read(fresh, false);
        }
    }

    fn read(&mut self, paths: Vec<String>, skip_computed: bool) {
        self.last += 1;
        let request = self.last;
        for path in &paths {
            self.requests.insert(path.clone(), request);
        }
        let computed: HashMap<String, File> = self
            .entries
            .iter()
            .filter(|e| skip_computed && e.info().is_some_and(|i| i.status == Status::Computed))
            .map(|e| (e.path.clone(), e.file.clone().expect("read")))
            .collect();
        let (sender, ctx) = (self.sender.clone(), self.ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("recent projects".into())
            .spawn(move || {
                let files = paths
                    .into_iter()
                    .map(|path| {
                        let known = computed.get(&path).filter(|file| match file {
                            File::Read(info) => modified(Path::new(&path)) == Some(info.modified),
                            _ => false,
                        });
                        let file = known
                            .cloned()
                            .unwrap_or_else(|| read_file(Path::new(&path)));
                        (path, file)
                    })
                    .collect();
                let _ = sender.send((request, files));
                ctx.request_repaint();
            });
        if let Err(error) = spawned {
            tracing::error!("could not read the recent projects: {error}");
        }
    }

    fn save(&self, paths: &[String]) {
        let Some(settings) = &self.settings else {
            tracing::warn!("no folder for the settings: the recent projects are not kept");
            return;
        };
        if let Err(error) = settings.write(paths) {
            tracing::warn!("the recent projects were not kept: {error}");
        }
    }
}

/// Where the list is kept.
#[derive(Debug, Clone)]
enum Settings {
    /// A file in Qt's INI format.
    Ini(PathBuf),
    /// The preferences of a domain, which macOS's `cfprefsd` keeps: read and
    /// written through it with `defaults`, as the file itself may be stale.
    #[cfg(target_os = "macos")]
    Defaults(String),
}

impl Settings {
    /// Where upstream's `QSettings` keeps AliceVision's Meshroom settings.
    fn upstream() -> Option<Self> {
        #[allow(unused_variables)]
        let some = |v: std::ffi::OsString| Some(v).filter(|v| !v.is_empty()).map(PathBuf::from);
        // For checking the interface without touching the real settings.
        #[cfg(feature = "screenshot")]
        if let Some(file) = env::var_os("MESHROOM_SETTINGS").and_then(some) {
            return Some(Settings::Ini(file));
        }
        #[cfg(target_os = "macos")]
        return Some(Settings::Defaults("com.alicevision.Meshroom".into()));
        #[allow(unreachable_code)]
        if cfg!(windows) {
            return env::var_os("APPDATA")
                .and_then(some)
                .map(|d| Settings::Ini(d.join("AliceVision").join("Meshroom.ini")));
        }
        let config = env::var_os("XDG_CONFIG_HOME").and_then(some).or_else(|| {
            env::var_os("HOME")
                .and_then(some)
                .map(|h| h.join(".config"))
        })?;
        Some(Settings::Ini(
            config.join("AliceVision").join("Meshroom.conf"),
        ))
    }

    fn read(&self) -> Vec<String> {
        match self {
            Settings::Ini(file) => read_list(&fs::read_to_string(file).unwrap_or_default()),
            #[cfg(target_os = "macos")]
            Settings::Defaults(domain) => match macos::export(domain) {
                Ok(preferences) => macos::read_list(&preferences),
                Err(error) => {
                    tracing::warn!("the recent projects could not be read: {error}");
                    Vec::new()
                }
            },
        }
    }

    fn write(&self, paths: &[String]) -> Result<(), String> {
        match self {
            Settings::Ini(file) => {
                let text = fs::read_to_string(file).unwrap_or_default();
                let written = file
                    .parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| {
                        // Written whole, then moved over: a crash leaves the old file.
                        let fresh = file.with_extension("new");
                        fs::write(&fresh, write_list(&text, paths))?;
                        fs::rename(&fresh, file)
                    });
                written.map_err(|e| format!("{}: {e}", file.display()))
            }
            #[cfg(target_os = "macos")]
            Settings::Defaults(domain) => {
                // Importing adds to the preferences: entries past the new
                // list are deleted one by one.
                let stale = macos::stale(&macos::export(domain)?, paths.len());
                macos::import(domain, &macos::list(paths))?;
                for key in stale {
                    macos::delete(domain, &key)?;
                }
                Ok(())
            }
        }
    }
}

/// Qt's settings on macOS: its groups joined by dots in the keys of a
/// property list, such as `RecentFiles.Projects.1.filepath`, and the size of
/// an array as an integer.
#[cfg(target_os = "macos")]
mod macos {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    use plist::{Dictionary, Value};

    use super::{ARRAY, GROUP};

    pub fn export(domain: &str) -> Result<Dictionary, String> {
        let output = Command::new("defaults")
            .args(["export", domain, "-"])
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("defaults: {e}"))?;
        if !output.status.success() {
            return Err(format!("defaults export {domain} failed"));
        }
        let value = Value::from_reader_xml(output.stdout.as_slice()).map_err(|e| e.to_string())?;
        value
            .into_dictionary()
            .ok_or_else(|| format!("the preferences of {domain} are not a dictionary"))
    }

    pub fn import(domain: &str, preferences: &Dictionary) -> Result<(), String> {
        let mut xml = Vec::new();
        Value::Dictionary(preferences.clone())
            .to_writer_xml(&mut xml)
            .map_err(|e| e.to_string())?;
        let mut child = Command::new("defaults")
            .args(["import", domain, "-"])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("defaults: {e}"))?;
        child
            .stdin
            .take()
            .expect("piped")
            .write_all(&xml)
            .map_err(|e| format!("defaults: {e}"))?;
        match child.wait() {
            Ok(status) if status.success() => Ok(()),
            _ => Err(format!("defaults import {domain} failed")),
        }
    }

    pub fn read_list(preferences: &Dictionary) -> Vec<String> {
        let size = match preferences.get(&format!("{GROUP}.{ARRAY}.size")) {
            Some(Value::Integer(size)) => size.as_unsigned().unwrap_or(0) as usize,
            Some(Value::String(size)) => size.parse().unwrap_or(0),
            _ => 0,
        };
        (1..=size.min(10_000))
            .filter_map(|i| {
                preferences
                    .get(&format!("{GROUP}.{ARRAY}.{i}.filepath"))
                    .and_then(Value::as_string)
                    .map(str::to_owned)
            })
            .filter(|p| !p.is_empty())
            .collect()
    }

    /// The list's keys and values.
    pub fn list(paths: &[String]) -> Dictionary {
        let mut list = Dictionary::new();
        for (i, path) in paths.iter().enumerate() {
            let key = format!("{GROUP}.{ARRAY}.{}.filepath", i + 1);
            list.insert(key, Value::String(path.clone()));
        }
        let size = Value::Integer((paths.len() as u64).into());
        list.insert(format!("{GROUP}.{ARRAY}.size"), size);
        list
    }

    /// The keys of the list's entries past `len`.
    pub fn stale(preferences: &Dictionary, len: usize) -> Vec<String> {
        let prefix = format!("{GROUP}.{ARRAY}.");
        preferences
            .keys()
            .filter(|key| {
                let index = key
                    .strip_prefix(&prefix)
                    .and_then(|k| k.strip_suffix(".filepath"));
                index
                    .and_then(|i| i.parse::<usize>().ok())
                    .is_some_and(|i| i > len)
            })
            .cloned()
            .collect()
    }

    pub fn delete(domain: &str, key: &str) -> Result<(), String> {
        let status = Command::new("defaults")
            .args(["delete", domain, key])
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("defaults: {e}"))?;
        match status.success() {
            true => Ok(()),
            false => Err(format!("defaults delete {domain} {key} failed")),
        }
    }
}

/// The paths of `RecentFiles/Projects` in a Qt INI file.
fn read_list(text: &str) -> Vec<String> {
    let mut section = String::new();
    let mut values: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_owned();
        } else if section == GROUP
            && let Some((key, value)) = line.split_once('=')
        {
            values.insert(key.trim().to_owned(), unescape(value.trim()));
        }
    }
    let size: usize = values
        .get(&format!("{ARRAY}\\size"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (1..=size.min(10_000))
        .filter_map(|i| values.get(&format!("{ARRAY}\\{i}\\filepath")).cloned())
        .filter(|p| !p.is_empty())
        .collect()
}

/// The Qt INI file with `RecentFiles/Projects` replaced, the rest kept.
fn write_list(text: &str, paths: &[String]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut section = String::new();
    let mut end_of_group = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_owned();
        } else if section == GROUP && trimmed.starts_with(&format!("{ARRAY}\\")) {
            continue;
        }
        lines.push(line.to_owned());
        if section == GROUP && !trimmed.is_empty() {
            end_of_group = Some(lines.len());
        }
    }
    let mut ours: Vec<String> = paths
        .iter()
        .enumerate()
        .map(|(i, path)| format!("{ARRAY}\\{}\\filepath={}", i + 1, escape(path)))
        .collect();
    ours.push(format!("{ARRAY}\\size={}", paths.len()));
    match end_of_group {
        Some(at) => {
            lines.splice(at..at, ours);
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{GROUP}]"));
            lines.extend(ours);
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// A string as Qt writes it in an INI file.
fn escape(value: &str) -> String {
    let mut out = String::new();
    if value.starts_with('@') {
        out.push('@');
    }
    let mut quotes = false;
    for c in value.chars() {
        match c {
            ';' | ',' | '=' => {
                quotes = true;
                out.push(c);
            }
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:x}", c as u32)),
            c => out.push(c),
        }
    }
    if quotes || out.starts_with(' ') || out.ends_with(' ') {
        format!("\"{out}\"")
    } else {
        out
    }
}

/// A string as Qt reads it from an INI file.
fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {}
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('a') => out.push('\u{7}'),
                Some('b') => out.push('\u{8}'),
                Some('f') => out.push('\u{c}'),
                Some('v') => out.push('\u{b}'),
                Some('x') => {
                    let mut code = 0u32;
                    while let Some(digit) = chars.peek().and_then(|d| d.to_digit(16)) {
                        code = code * 16 + digit;
                        chars.next();
                    }
                    out.extend(char::from_u32(code));
                }
                Some(other) => out.push(other),
                None => {}
            },
            c => out.push(c),
        }
    }
    match out.strip_prefix("@@") {
        Some(rest) => format!("@{rest}"),
        None => out,
    }
}

fn modified(path: &Path) -> Option<i64> {
    let time = fs::metadata(path).ok()?.modified().ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64)
}

/// What the home page shows of a project file.
pub fn read_file(path: &Path) -> File {
    if !path.is_file() {
        return File::Missing;
    }
    match read_info(path) {
        Some(info) => File::Read(info),
        None => File::Unreadable,
    }
}

fn read_info(path: &Path) -> Option<Info> {
    let modified = modified(path)?;
    let text = fs::read_to_string(path).ok()?;
    let mut root = meshroom_core::python::parse_json(&text).ok()?;
    // Valid JSON need not be a project.
    let root_map = root.as_object_mut()?;
    if !root_map.get("header").is_none_or(Value::is_object)
        || !root_map.get("graph").is_none_or(Value::is_object)
    {
        return None;
    }
    root_map
        .entry("graph")
        .or_insert_with(|| Value::Object(Default::default()));
    let project = meshroom_core::Project::from_value(root).ok()?;
    let source_template = project
        .header("sourceTemplate")
        .and_then(|s| s.get("name"))
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .map(str::to_owned);
    // The images are the viewpoints of the input nodes, such as CameraInit.
    let mut image_count = 0;
    let mut thumbnail = String::new();
    for node in project.nodes().values() {
        let Some(viewpoints) = node["inputs"]["viewpoints"].as_array() else {
            continue;
        };
        image_count += viewpoints.len();
        if let Some(first) = viewpoints.first().and_then(|v| v["path"].as_str())
            && thumbnail.is_empty()
        {
            thumbnail = first.to_owned();
        }
    }
    let cache = project.cache_dir(&std::path::absolute(path).ok()?);
    let computed = project_status(&cache, project.nodes());
    Some(Info {
        source_template,
        image_count,
        thumbnail,
        modified,
        ..computed
    })
}

/// A node's status from its cache folder, as upstream's home page reads it:
/// (status, how it runs, chunks, chunks computed).
fn node_status(folder: &Path) -> (String, String, usize, usize) {
    let read = |file: &Path| -> Option<serde_json::Map<String, Value>> {
        match serde_json::from_str(&fs::read_to_string(file).ok()?).ok()? {
            Value::Object(map) => Some(map),
            _ => None,
        }
    };
    let text = |map: &serde_json::Map<String, Value>, key: &str| {
        map.get(key)
            .and_then(Value::as_str)
            .unwrap_or("NONE")
            .to_owned()
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return ("NONE".into(), "NONE".into(), 1, 0);
    };
    let names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    // `<chunk>.status`, or `status` before chunks were numbered.
    let mut files: Vec<&String> = names.iter().filter(|n| n.ends_with(".status")).collect();
    if files.is_empty() {
        files = names.iter().filter(|n| *n == "status").collect();
    }
    let chunks: Vec<_> = files.iter().filter_map(|f| read(&folder.join(f))).collect();
    if chunks.is_empty() {
        // Not split into chunks yet, such as when sent to a farm.
        let node = read(&folder.join("nodeStatus")).unwrap_or_default();
        let status = text(&node, "status");
        let done = usize::from(status == "SUCCESS");
        return (status, text(&node, "execMode"), 1, done);
    }
    let statuses: Vec<String> = chunks.iter().map(|c| text(c, "status")).collect();
    let done = statuses.iter().filter(|s| *s == "SUCCESS").count();
    let status = ["ERROR", "RUNNING", "SUBMITTED", "STOPPED", "KILLED"]
        .into_iter()
        .find(|s| statuses.iter().any(|t| t == s))
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if done == statuses.len() {
                "SUCCESS"
            } else {
                "NONE"
            }
            .into()
        });
    let exec = chunks
        .iter()
        .find(|c| c.get("status").and_then(Value::as_str) == Some(&status))
        .map_or("NONE".into(), |c| text(c, "execMode"));
    (status, exec, chunks.len(), done)
}

/// How far a project is computed, from the status of its computed nodes.
fn project_status(cache: &Path, nodes: &serde_json::Map<String, Value>) -> Info {
    let mut found = Vec::new();
    for (name, node) in nodes {
        let Some(node_type) = node["nodeType"].as_str() else {
            continue;
        };
        // Files older than 2.0 keep the id as `uids: {"0": id}`.
        let uid = node["uid"].as_str().or_else(|| node["uids"]["0"].as_str());
        let Some(uid) = uid.filter(|u| !u.is_empty()) else {
            continue;
        };
        if NOT_COMPUTED.contains(&node_type) {
            continue;
        }
        found.push((name, node_status(&cache.join(node_type).join(uid))));
    }
    let count = |status: &str| found.iter().filter(|(_, (s, ..))| s == status).count();
    let computed_nodes = count("SUCCESS");
    let chunks: usize = found.iter().map(|(_, (_, _, c, _))| c).sum();
    let done: usize = found.iter().map(|(_, (_, _, _, d))| d).sum();
    let failed_node = found
        .iter()
        .find(|(_, (s, ..))| s == "ERROR")
        .map(|(n, _)| (*n).clone())
        .unwrap_or_default();
    let status = if !failed_node.is_empty() {
        Status::Failed
    } else if count("RUNNING") > 0 {
        Status::Running
    } else if count("SUBMITTED") > 0 {
        Status::Scheduled
    } else if !found.is_empty() && computed_nodes == found.len() {
        Status::Computed
    } else if computed_nodes > 0 {
        Status::Partial
    } else {
        Status::NotComputed
    };
    Info {
        source_template: None,
        image_count: 0,
        thumbnail: String::new(),
        modified: 0,
        status,
        on_farm: found
            .iter()
            .any(|(_, (s, e, ..))| e == "EXTERN" && (s == "RUNNING" || s == "SUBMITTED")),
        computed_nodes,
        total_nodes: found.len(),
        progress: if chunks > 0 {
            done as f64 / chunks as f64
        } else {
            0.0
        },
        failed_node,
    }
}

/// Upstream's date of a change: "Today, 10:42", "Yesterday", "Oct 14", or
/// "Oct 14, 2025" for another year, in local time.
pub fn date_text(ms: i64, now_ms: i64) -> String {
    date_text_in(ms, now_ms, &jiff::tz::TimeZone::system())
}

fn date_text_in(ms: i64, now_ms: i64, zone: &jiff::tz::TimeZone) -> String {
    let local = |ms: i64| {
        jiff::Timestamp::from_millisecond(ms)
            .ok()
            .map(|t| t.to_zoned_datetime(zone.clone()))
    };
    let (Some(date), Some(today)) = (local(ms).filter(|_| ms != 0), local(now_ms)) else {
        return String::new();
    };
    let days = (today.date() - date.date()).get_days();
    match days {
        0 => format!("Today, {}", date.strftime("%H:%M")),
        1 => "Yesterday".into(),
        _ if date.year() == today.year() => date.strftime("%b %-d").to_string(),
        _ => date.strftime("%b %-d, %Y").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/meshroom-test")
            .join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_as_qt_writes_them() {
        let upstream = "[General]\nwindowWidth=1280\n\n[RecentFiles]\n\
                        ImagesFolders\\1\\path=/images\nImagesFolders\\size=1\n\
                        Projects\\1\\filepath=/a/b.mg\nProjects\\2\\filepath=\"/c, d/e.mg\"\n\
                        Projects\\size=2\n\n[Docking]\nx=1\n";
        assert_eq!(read_list(upstream), ["/a/b.mg", "/c, d/e.mg"]);
        let written = write_list(upstream, &["/new.mg".into(), "/a/b.mg".into()]);
        assert_eq!(read_list(&written), ["/new.mg", "/a/b.mg"]);
        assert!(written.contains("windowWidth=1280") && written.contains("[Docking]\nx=1"));
        assert!(written.contains("ImagesFolders\\size=1"));
        assert!(!written.contains("e.mg"));
        let fresh = write_list("", &["C:\\x\\\"q\".mg".into(), " @lead".into()]);
        assert_eq!(read_list(&fresh), ["C:\\x\\\"q\".mg", " @lead"]);
        assert_eq!(escape("a;b"), "\"a;b\"");
        assert_eq!(escape("@x"), "@@x");
    }

    #[test]
    fn status_of_a_project() {
        let dir = folder("recent");
        let cache = dir.join("MeshroomCache");
        let status = |node: &str, uid: &str, file: &str, text: &str| {
            let folder = cache.join(node).join(uid);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(file), text).unwrap();
        };
        status("CameraInit", "a", "0.status", r#"{"status": "SUCCESS"}"#);
        status(
            "FeatureExtraction",
            "b",
            "0.status",
            r#"{"status": "SUCCESS"}"#,
        );
        status(
            "FeatureExtraction",
            "b",
            "1.status",
            r#"{"status": "RUNNING", "execMode": "EXTERN"}"#,
        );
        let project = dir.join("p.mg");
        let write = |graph: &str| {
            let text = format!(
                r#"{{"header": {{"sourceTemplate": {{"name": "photogrammetry", "plugin": null}}}},
                    "graph": {graph}}}"#
            );
            fs::write(&project, text).unwrap();
        };
        write(
            r#"{"CameraInit_1": {"nodeType": "CameraInit", "uid": "a",
                  "inputs": {"viewpoints": [{"path": "/i/1.jpg"}, {"path": "/i/2.jpg"}]}},
                "FeatureExtraction_1": {"nodeType": "FeatureExtraction", "uid": "b"},
                "Backdrop_1": {"nodeType": "Backdrop", "uid": "c"},
                "Meshing_1": {"nodeType": "Meshing", "uids": {"0": "d"}}}"#,
        );
        let File::Read(info) = read_file(&project) else {
            panic!("not read");
        };
        assert_eq!(info.source_template.as_deref(), Some("photogrammetry"));
        assert_eq!((info.image_count, info.thumbnail.as_str()), (2, "/i/1.jpg"));
        assert_eq!(info.status, Status::Running);
        assert!(info.on_farm);
        assert_eq!((info.computed_nodes, info.total_nodes), (1, 3));
        assert_eq!(info.progress, 2.0 / 4.0);
        status("Meshing", "d", "0.status", r#"{"status": "ERROR"}"#);
        let File::Read(info) = read_file(&project) else {
            panic!("not read");
        };
        assert_eq!(
            (info.status, info.failed_node.as_str()),
            (Status::Failed, "Meshing_1")
        );
        write("[]");
        assert_eq!(read_file(&project), File::Unreadable);
        assert_eq!(read_file(&dir.join("gone.mg")), File::Missing);
        fs::write(&project, r#"{"header": {}}"#).unwrap();
        let File::Read(info) = read_file(&project) else {
            panic!("not read");
        };
        assert_eq!((info.total_nodes, info.status), (0, Status::NotComputed));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dates() {
        let paris = jiff::tz::TimeZone::get("Europe/Paris").unwrap();
        let at = |text: &str| {
            text.parse::<jiff::ZonedDateTime>()
                .unwrap()
                .timestamp()
                .as_millisecond()
        };
        let now = at("2026-12-20T00:30[Europe/Paris]");
        let date = |when: &str| date_text_in(at(when), now, &paris);
        assert_eq!(date("2026-12-20T00:05[Europe/Paris]"), "Today, 00:05");
        // Still the 19th in UTC: the day is the local one.
        assert_eq!(date("2026-12-19T23:50[Europe/Paris]"), "Yesterday");
        assert_eq!(date("2026-10-04T12:00[Europe/Paris]"), "Oct 4");
        assert_eq!(date("2025-10-14T12:00[Europe/Paris]"), "Oct 14, 2025");
        assert_eq!(date_text_in(0, now, &paris), "");
    }

    /// Qt reads what is written there; checked with PySide6's `QSettings`.
    /// Writes a throwaway domain of the user's preferences, so run on demand.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn macos_preferences() {
        let domain = "com.alicevisionporttest.MeshroomPortTest";
        let settings = Settings::Defaults(domain.into());
        let mut preferences = macos::export(domain).unwrap();
        preferences.insert(
            "General.windowWidth".into(),
            plist::Value::Integer(1280.into()),
        );
        macos::import(domain, &preferences).unwrap();
        settings
            .write(&["/a/b.mg".into(), "/c, d/e.mg".into()])
            .unwrap();
        settings
            .write(&["/x.y/z.mg".into(), "/a/b.mg".into()])
            .unwrap();
        assert_eq!(settings.read(), ["/x.y/z.mg", "/a/b.mg"]);
        let kept = macos::export(domain).unwrap();
        assert!(kept.contains_key("General.windowWidth"));
        assert!(!kept.contains_key("RecentFiles.Projects.3.filepath"));
        let _ = std::process::Command::new("defaults")
            .args(["delete", domain])
            .status();
        // `defaults delete` leaves the file, empty.
        if let Some(home) = env::var_os("HOME") {
            let file = Path::new(&home).join(format!("Library/Preferences/{domain}.plist"));
            let _ = fs::remove_file(file);
        }
    }

    #[test]
    fn kept_and_reread() {
        let dir = folder("recent-list");
        let ctx = egui::Context::default();
        let file = dir.join("AliceVision/Meshroom.ini");
        let mut recent = Recent::with(&ctx, Some(Settings::Ini(file)));
        let a = dir.join("a.mg");
        fs::write(&a, r#"{"header": {}, "graph": {}}"#).unwrap();
        recent.add(&a);
        recent.add(&dir.join("b.mg"));
        recent.add(&a);
        let paths: Vec<&str> = recent.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            paths,
            [a.to_str().unwrap(), dir.join("b.mg").to_str().unwrap()]
        );
        let text = fs::read_to_string(dir.join("AliceVision/Meshroom.ini")).unwrap();
        assert_eq!(read_list(&text).len(), 2);
        for _ in 0..200 {
            recent.poll();
            if recent.entries.iter().all(|e| e.file.is_some()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(matches!(recent.entries[0].file, Some(File::Read(_))));
        assert_eq!(recent.entries[1].file, Some(File::Missing));
        recent.remove(&recent.entries[1].path.clone());
        assert_eq!(recent.entries.len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
