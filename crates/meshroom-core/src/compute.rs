//! Computing a graph on this machine, as upstream's task manager does.
//!
//! The status and log files are upstream's (`node/status.py`, `node/chunk.py`),
//! so that either program can follow what the other computes.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File},
    hash::{BuildHasher, RandomState},
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

use av_telemetry::{
    INTERVAL_VARIABLE, Interval, Listener, Live, STATISTICS_VARIABLE, TELEMETRY_VARIABLE, Watch,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    Context, Project, Status,
    desc::{Kind, MrNodeType, Registry},
    evaluate::{ChunkSetup, Node, evaluate},
    node_status,
    plugins::{self, Launch},
    process,
};

/// This run of the program, which status files name as the one that submitted
/// or computed a node.
pub struct Session {
    pub uid: String,
    pub hostname: String,
}

pub fn session() -> &'static Session {
    static SESSION: OnceLock<Session> = OnceLock::new();
    SESSION.get_or_init(|| Session {
        uid: unique_id(),
        hostname: hostname(),
    })
}

fn random() -> u64 {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    RandomState::new().hash_one((now.as_nanos(), std::process::id()))
}

/// An identifier shaped like Python's `uuid.uuid1()`, which upstream only
/// compares.
fn unique_id() -> String {
    let (a, b) = (random(), random());
    format!(
        "{:08x}-{:04x}-1{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        (b >> 48) & 0x3fff | 0x8000,
        b & 0xffff_ffff_ffff
    )
}

/// A program to run without a window of its own: on Windows, a console
/// program started by Meshroom, which has none, would open one each time.
pub fn program(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    }
    command
}

/// The name of this machine, as Python's `platform.node()`.
fn hostname() -> String {
    let output = program("hostname").output().ok();
    let name = output.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    name.filter(|n| !n.is_empty())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_default()
}

/// The local time as upstream writes it: `2026-12-19 12:01:04.565875`.
fn now_text() -> String {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    now.strftime("%Y-%m-%d %H:%M:%S.%6f").to_string()
}

/// A chunk's `<chunk>.status`, its fields in upstream's order.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChunkStatus {
    pub node_name: String,
    pub mr_node_type: String,
    pub compute_session_uid: Option<String>,
    pub exec_mode: String,
    pub status: String,
    pub command_line: String,
    pub start_date_time: String,
    pub end_date_time: String,
    pub elapsed_time: f64,
    pub hostname: String,
}

impl ChunkStatus {
    fn read(path: &Path) -> Option<ChunkStatus> {
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    }
}

/// Writes a file as upstream does: JSON indented by four, written aside and
/// renamed, so that a reader never sees half of it.
fn write_json(path: &Path, value: &impl Serialize) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut text = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut text, formatter);
    value
        .serialize(&mut serializer)
        .map_err(std::io::Error::other)?;
    let writing = PathBuf::from(format!("{}.writing.{}", path.display(), unique_id()));
    fs::write(&writing, text)?;
    // Windows cannot replace a file another program has open.
    #[cfg(windows)]
    for _ in 0..20 {
        if fs::remove_file(path).is_ok() || !path.exists() {
            break;
        }
    }
    fs::rename(&writing, path)
}

/// A chunk's file of a kind (`status`, `log`, `statistics`). As upstream, a
/// file without the chunk's number is used if it alone exists.
pub fn chunk_path(folder: &Path, chunk: &str, kind: &str) -> PathBuf {
    let plain = folder.join(kind);
    let numbered = folder.join(format!("{chunk}.{kind}"));
    if plain.exists() && !numbered.exists() {
        plain
    } else {
        numbered
    }
}

/// The `nodeStatus` file of a node: with the status while its chunks are not
/// known, with the chunks once they are.
fn write_node_status(
    folder: &Path,
    name: &str,
    node: &Node,
    status: Option<&str>,
    setup: Option<ChunkSetup>,
) -> std::io::Result<()> {
    let mut fields = Map::new();
    fields.insert("nodeName".into(), name.into());
    fields.insert("nodeType".into(), node.desc.name.as_str().into());
    if let Some(status) = status {
        fields.insert("status".into(), status.into());
    }
    let mode = if status == Some("NONE") {
        "NONE"
    } else {
        "LOCAL"
    };
    fields.insert("execMode".into(), mode.into());
    fields.insert("packageName".into(), "aliceVision".into());
    fields.insert("mrNodeType".into(), node.desc.mr_node_type.name().into());
    fields.insert("submitterSessionUid".into(), session().uid.as_str().into());
    if let Some(setup) = setup.filter(|s| s.blocks > 0) {
        fields.insert("chunksBlockSize".into(), setup.block_size.into());
        fields.insert("chunksFullSize".into(), setup.full_size.into());
        fields.insert("chunksNbBlocks".into(), setup.blocks.into());
    }
    fields.insert("jobInfo".into(), json!({}));
    write_json(&folder.join("nodeStatus"), &Value::Object(fields))
}

/// The chunk setup a node's `nodeStatus` holds from an earlier computation.
fn cached_setup(folder: &Path) -> Option<ChunkSetup> {
    let value: Value = serde_json::from_slice(&fs::read(folder.join("nodeStatus")).ok()?).ok()?;
    let number = |key: &str| value[key].as_u64().map(|n| n as usize);
    let setup = ChunkSetup {
        block_size: number("chunksBlockSize")?,
        full_size: number("chunksFullSize")?,
        blocks: number("chunksNbBlocks")?,
    };
    (setup.blocks > 0).then_some(setup)
}

/// The names of a node's chunks: one, `0`, for a node that is not split.
fn chunk_names(setup: ChunkSetup) -> Vec<String> {
    if setup.block_size == 0 && setup.blocks == 0 {
        return vec!["0".into()];
    }
    (0..setup.blocks).map(|i| i.to_string()).collect()
}

/// Upstream's `shlex.split`: words apart by spaces, quotes and backslashes as
/// a POSIX shell takes them.
pub fn split_command(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => words.extend(word.take()),
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => word.push(c),
                        None => return Err("no closing quotation".into()),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') if matches!(chars.peek(), Some('"' | '\\')) => {
                            word.extend(chars.next());
                        }
                        Some(c) => word.push(c),
                        None => return Err("no closing quotation".into()),
                    }
                }
            }
            '\\' => {
                let next = chars.next().ok_or("no escaped character")?;
                word.get_or_insert_default().push(next);
            }
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    Ok(words)
}

/// What of a node to compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    #[default]
    All,
    /// What comes before its chunks.
    Preprocess,
    /// One chunk, the others being computed elsewhere.
    Chunk(usize),
}

/// How to compute.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Also what is computed already.
    pub force: bool,
    /// Also what another computation is said to have submitted or to be running, such as one that
    /// was killed.
    pub force_status: bool,
    pub part: Part,
    /// For a render farm: what its submitter wrote of a node is left as it is.
    pub external: bool,
}

/// What a computation tells as it goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A chunk is about to be computed.
    Started(Started),
    /// A status file was written.
    Changed,
    /// A program reported progress, resource use or its log.
    Reported,
    /// Every node is done, or the computation stopped.
    Done(Outcome),
}

/// A chunk, and how far the computation is with it. The numbers start from 0.
#[derive(Debug, Clone, PartialEq)]
pub struct Started {
    pub node: String,
    pub node_type: String,
    /// The node among those computed, and how many they are.
    pub place: (usize, usize),
    /// The chunk among the node's, and how many they are.
    pub chunk: (usize, usize),
    pub log: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Finished,
    Stopped,
    /// A node failed; the others after it are not computed.
    Failed {
        node: String,
        message: String,
    },
}

/// How long a program has to say hello before it is sampled from outside. Ours do so
/// as soon as they have read their arguments.
const HELLO_WAIT: Duration = Duration::from_secs(2);

/// The node types that a graph has but are not computed.
fn computed(project: &Project, registry: &Registry, name: &str) -> bool {
    let node_type = project.nodes()[name]["nodeType"]
        .as_str()
        .unwrap_or_default();
    registry
        .get(node_type)
        .is_none_or(|t| t.mr_node_type != MrNodeType::Init)
        && node_type != "Backdrop"
}

/// The nodes each node depends on.
fn dependencies(project: &Project) -> BTreeMap<String, Vec<String>> {
    project
        .nodes()
        .keys()
        .map(|name| {
            let mut inputs: Vec<String> = project
                .links(name)
                .into_iter()
                .filter_map(|(_, source)| source.split_once('.').map(|(n, _)| n.to_owned()))
                .collect();
            inputs.sort();
            inputs.dedup();
            (name.clone(), inputs)
        })
        .collect()
}

/// The nodes to compute for `targets`, or for every node at the end of the
/// graph when there are none, in the order upstream computes them (its
/// `dfsToProcess`, by depth): a computed node and what it depends on are left
/// out, unless forced.
pub fn plan(
    project: &Project,
    registry: &Registry,
    context: &Context,
    targets: &[String],
    options: Options,
) -> Result<Vec<String>, String> {
    let force = options.force;
    let evaluation: HashMap<_, _> = evaluate(project, registry, context).into_iter().collect();
    let inputs = dependencies(project);
    let used: HashSet<&String> = inputs.values().flatten().collect();
    let targets: Vec<String> = if targets.is_empty() {
        let names = project.nodes().keys();
        let leaves = names.filter(|n| !used.contains(n) && computed(project, registry, n));
        leaves.cloned().collect()
    } else {
        targets.to_vec()
    };
    let status = |name: &str| match &evaluation[name] {
        Ok(node) => node_status(Path::new(&node.internal_folder)).status,
        Err(_) => Status::None,
    };

    let mut order = Vec::new();
    let mut seen = HashSet::new();
    fn visit(
        name: &str,
        inputs: &BTreeMap<String, Vec<String>>,
        status: &dyn Fn(&str) -> Status,
        force: bool,
        seen: &mut HashSet<String>,
        order: &mut Vec<String>,
    ) {
        if !seen.insert(name.to_owned()) || (!force && status(name) == Status::Success) {
            return;
        }
        for input in &inputs[name] {
            visit(input, inputs, status, force, seen, order);
        }
        order.push(name.to_owned());
    }
    for target in &targets {
        if !project.nodes().contains_key(target) {
            return Err(format!("no node {target}"));
        }
        visit(target, &inputs, &status, force, &mut seen, &mut order);
    }
    order.retain(|name| computed(project, registry, name));

    let problems: Vec<String> = order
        .iter()
        .filter_map(|name| match &evaluation[name] {
            Err(error) => Some(format!("{name}: {error}")),
            Ok(node) if node.desc.kind == Kind::Python && !process::ported(node) => {
                Some(format!("{name}: not ported yet"))
            }
            Ok(_) => None,
        })
        .collect();
    if !problems.is_empty() {
        return Err(format!("Cannot compute:\n{}", problems.join("\n")));
    }
    let busy: Vec<&String> = order
        .iter()
        .filter(|n| matches!(status(n), Status::Submitted | Status::Running))
        .collect();
    if !busy.is_empty() && !options.force && !options.force_status {
        let names: Vec<&str> = busy.iter().map(|s| s.as_str()).collect();
        return Err(format!(
            "Already submitted or running: {}",
            names.join(", ")
        ));
    }

    // Upstream's depth: the longest path from a node without inputs.
    let mut depths: HashMap<String, usize> = HashMap::new();
    fn depth(
        name: &str,
        inputs: &BTreeMap<String, Vec<String>>,
        depths: &mut HashMap<String, usize>,
    ) -> usize {
        if let Some(&d) = depths.get(name) {
            return d;
        }
        depths.insert(name.to_owned(), 0); // A cycle stops here.
        let d = inputs[name]
            .iter()
            .map(|i| depth(i, inputs, depths) + 1)
            .max()
            .unwrap_or(0);
        depths.insert(name.to_owned(), d);
        d
    }
    let position: HashMap<&String, usize> = project
        .nodes()
        .keys()
        .enumerate()
        .map(|(i, n)| (n, i))
        .collect();
    order.sort_by_key(|name| (depth(name, &inputs, &mut depths), position[name]));
    Ok(order)
}

impl Options {
    /// Whether a chunk with this status is not computed.
    fn leaves(&self, status: &str) -> bool {
        match status {
            "SUCCESS" => !self.force,
            "RUNNING" => !self.force && !self.force_status,
            _ => false,
        }
    }
}

/// A computation running on a thread of its own.
pub struct Computation {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// The nodes it computes, in order.
    pub nodes: Vec<String>,
    /// What its programs report; none if no socket could be opened, and then they are
    /// sampled from outside, as upstream does.
    pub telemetry: Option<Arc<Telemetry>>,
}

impl Computation {
    /// Marks the nodes as submitted, as upstream's `initStatusOnCompute`, then
    /// computes them one after the other.
    pub fn start(
        project: Project,
        registry: &'static Registry,
        context: Context,
        nodes: Vec<String>,
        options: Options,
        interval: Interval,
        events: Sender<Event>,
    ) -> Computation {
        let evaluation: HashMap<_, _> =
            evaluate(&project, registry, &context).into_iter().collect();
        if options.part == Part::All && !options.external {
            for name in &nodes {
                if let Some(Ok(node)) = evaluation.get(name) {
                    submit(name, node, options);
                }
            }
        }
        let _ = events.send(Event::Changed);
        let stop = Arc::new(AtomicBool::new(false));
        let reported = events.clone();
        let telemetry = Listener::start(interval, move || {
            let _ = reported.send(Event::Reported);
        })
        .map_err(|error| tracing::warn!("no reports from the programs: {error}"))
        .ok()
        .map(|listener| {
            Arc::new(Telemetry {
                listener,
                secret: unique_id(),
            })
        });
        let worker = Worker {
            project,
            registry,
            context,
            nodes: nodes.clone(),
            options,
            stop: stop.clone(),
            events,
            telemetry: telemetry.clone(),
        };
        Computation {
            stop,
            thread: Some(thread::spawn(move || worker.run())),
            nodes,
            telemetry,
        }
    }

    /// Samples resource use this often from now on, in the programs running too.
    pub fn set_interval(&self, interval: Interval) {
        if let Some(telemetry) = &self.telemetry {
            telemetry.listener.set_interval(interval);
        }
    }

    /// Stops the program running and computes nothing more.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Computation {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Sets the chunks to compute to submitted, and the node.
fn submit(name: &str, node: &Node, options: Options) {
    let folder = Path::new(&node.internal_folder);
    let setup = if node.chunks_known_before() {
        node.chunk_setup()
    } else {
        cached_setup(folder)
    };
    if let Some(setup) = setup {
        for chunk in chunk_names(setup) {
            let path = chunk_path(folder, &chunk, "status");
            let old = ChunkStatus::read(&path).unwrap_or_default();
            if !options.leaves(&old.status) {
                let status = ChunkStatus {
                    node_name: name.into(),
                    mr_node_type: node.desc.mr_node_type.name().into(),
                    exec_mode: "LOCAL".into(),
                    status: "SUBMITTED".into(),
                    ..ChunkStatus::default()
                };
                let _ = write_json(&path, &status);
            }
        }
    }
    let status = setup.is_none().then_some("SUBMITTED");
    let _ = write_node_status(folder, name, node, status, setup);
}

/// Sets what is still submitted of a node back to nothing, as upstream's
/// `clearSubmittedChunks`: also what a computation that ended without saying
/// so, such as one killed, left behind.
pub fn clear_submitted(name: &str, node: &Node) {
    let folder = Path::new(&node.internal_folder);
    let setup = cached_setup(folder).or_else(|| node.chunk_setup());
    for chunk in setup.map(chunk_names).unwrap_or_default() {
        let path = chunk_path(folder, &chunk, "status");
        if let Some(mut status) = ChunkStatus::read(&path)
            && status.status == "SUBMITTED"
        {
            status.status = "NONE".into();
            status.exec_mode = "NONE".into();
            let _ = write_json(&path, &status);
        }
    }
    let node_file: Value = fs::read(folder.join("nodeStatus"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if node_file["status"] == "SUBMITTED" {
        let _ = write_node_status(folder, name, node, Some("NONE"), None);
    }
}

/// Removes what a node computed, its folder, as upstream's `clearData`.
pub fn delete_data(node: &Node) -> std::io::Result<()> {
    match fs::remove_dir_all(&node.internal_folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

struct Worker {
    project: Project,
    registry: &'static Registry,
    context: Context,
    nodes: Vec<String>,
    options: Options,
    stop: Arc<AtomicBool>,
    events: Sender<Event>,
    telemetry: Option<Arc<Telemetry>>,
}

/// What the programs of a computation report, each chunk's under a token of its own.
pub struct Telemetry {
    listener: Listener,
    /// Unguessable, so that only the programs started here report.
    secret: String,
}

impl Telemetry {
    fn token(&self, node: &str, chunk: usize) -> String {
        format!("{}-{node}-{chunk}", self.secret)
    }

    /// Looks at what the program of a node's chunk reported.
    pub fn with<R>(&self, node: &str, chunk: usize, look: impl FnOnce(&Live) -> R) -> Option<R> {
        self.listener.with(&self.token(node, chunk), look)
    }

    pub fn interval(&self) -> Interval {
        self.listener.interval()
    }
}

enum ChunkEnd {
    Success,
    Stopped,
    Failed(String),
}

impl Worker {
    fn run(self) {
        let mut outcome = Outcome::Finished;
        let mut done = 0;
        for (index, name) in self.nodes.iter().enumerate() {
            if self.stop.load(Ordering::Relaxed) {
                outcome = Outcome::Stopped;
                break;
            }
            // Evaluated again, now that the files its size depends on exist.
            let evaluation = evaluate(&self.project, self.registry, &self.context);
            let Some((_, Ok(node))) = evaluation.iter().find(|(n, _)| n == name) else {
                outcome = Outcome::Failed {
                    node: name.clone(),
                    message: "cannot be evaluated".into(),
                };
                break;
            };
            let status = node_status(Path::new(&node.internal_folder)).status;
            let leave = match status {
                Status::Success => !self.options.force,
                Status::Running => !self.options.force && !self.options.force_status,
                _ => false,
            };
            if self.options.part == Part::All && leave {
                done = index + 1;
                continue;
            }
            match self.compute(name, node, index) {
                ChunkEnd::Success => done = index + 1,
                ChunkEnd::Stopped => {
                    outcome = Outcome::Stopped;
                    break;
                }
                ChunkEnd::Failed(message) => {
                    tracing::error!("Error on node computation: {name}: {message}");
                    outcome = Outcome::Failed {
                        node: name.clone(),
                        message,
                    };
                    break;
                }
            }
        }
        // What was submitted and is not computed goes back to nothing. What a farm submitted is
        // not ours to take back.
        let evaluation = evaluate(&self.project, self.registry, &self.context);
        let ours = self.options.part == Part::All && !self.options.external;
        for name in self.nodes[done..].iter().filter(|_| ours) {
            if let Some((_, Ok(node))) = evaluation.iter().find(|(n, _)| n == name) {
                clear_submitted(name, node);
            }
        }
        let _ = self.events.send(Event::Changed);
        let _ = self.events.send(Event::Done(outcome));
    }

    /// Computes the chunks of a node that are not computed yet.
    fn compute(&self, name: &str, node: &Node, place: usize) -> ChunkEnd {
        let folder = Path::new(&node.internal_folder);
        let Some(setup) = node.chunk_setup() else {
            let message = match node.size {
                None => "its size is not known: are the files it reads there?".into(),
                Some(_) => "its chunks are not known".into(),
            };
            self.fail_node(name, node);
            return ChunkEnd::Failed(message);
        };
        let lines = match (&node.command_lines, node.desc.mr_node_type) {
            (Ok(lines), _) => lines.clone(),
            (Err(_), MrNodeType::Node) => vec![String::new(); chunk_names(setup).len()],
            (Err(error), _) => {
                self.fail_node(name, node);
                return ChunkEnd::Failed(error.to_string());
            }
        };
        let Options { part, external, .. } = self.options;
        // Not if others are at it too, once it is there.
        if (part == Part::All && !external) || cached_setup(folder) != Some(setup) {
            let _ = write_node_status(folder, name, node, None, Some(setup));
        }
        self.changed();
        // Upstream's `preprocess`, which `MeshResection` has.
        if !matches!(part, Part::Chunk(_))
            && let Err(error) = process::preprocess(node)
        {
            self.fail_node(name, node);
            return ChunkEnd::Failed(error);
        }
        let chunks = chunk_names(setup);
        if let Part::Chunk(wanted) = part
            && wanted >= chunks.len()
        {
            return ChunkEnd::Failed(format!("it has no chunk {wanted}, only {}", chunks.len()));
        }
        for (index, chunk) in chunks.iter().enumerate() {
            match part {
                Part::Preprocess => break,
                Part::Chunk(wanted) if wanted != index => continue,
                _ => {}
            }
            if self.stop.load(Ordering::Relaxed) {
                return ChunkEnd::Stopped;
            }
            let path = chunk_path(folder, chunk, "status");
            let old = ChunkStatus::read(&path).unwrap_or_default();
            if self.options.leaves(&old.status) {
                continue;
            }
            let _ = self.events.send(Event::Started(Started {
                node: name.into(),
                node_type: node.desc.name.clone(),
                place: (place, self.nodes.len()),
                chunk: (index, chunks.len()),
                log: chunk_path(folder, chunk, "log"),
            }));
            let line = lines.get(index).cloned().unwrap_or_default();
            match self.chunk(name, node, chunk, index, &line) {
                ChunkEnd::Success => {}
                other => return other,
            }
        }
        ChunkEnd::Success
    }

    fn changed(&self) {
        let _ = self.events.send(Event::Changed);
    }

    /// A node whose chunks cannot be made: upstream's `upgradeStatusTo(ERROR)`.
    fn fail_node(&self, name: &str, node: &Node) {
        let _ = write_node_status(
            Path::new(&node.internal_folder),
            name,
            node,
            Some("ERROR"),
            None,
        );
        self.changed();
    }

    /// Computes one chunk, as upstream's `NodeChunk.process`.
    fn chunk(&self, name: &str, node: &Node, chunk: &str, index: usize, line: &str) -> ChunkEnd {
        let folder = Path::new(&node.internal_folder);
        let session = session();
        let started = Instant::now();
        let mut status = ChunkStatus {
            node_name: name.into(),
            mr_node_type: node.desc.mr_node_type.name().into(),
            compute_session_uid: Some(session.uid.clone()),
            exec_mode: if self.options.external {
                "EXTERN".into()
            } else {
                "LOCAL".into()
            },
            status: "RUNNING".into(),
            start_date_time: now_text(),
            hostname: session.hostname.clone(),
            ..ChunkStatus::default()
        };
        let status_path = chunk_path(folder, chunk, "status");
        let save = |status: &ChunkStatus| {
            let _ = write_json(&status_path, status);
            self.changed();
        };
        save(&status);

        let log_path = chunk_path(folder, chunk, "log");
        let end = match File::create(&log_path) {
            Err(error) => ChunkEnd::Failed(format!("{}: {error}", log_path.display())),
            Ok(mut log) => {
                if node.desc.mr_node_type == MrNodeType::Node {
                    match process::run(node, index, &mut log) {
                        Ok(()) => ChunkEnd::Success,
                        Err(error) => {
                            let _ = writeln!(log, "{error}");
                            ChunkEnd::Failed(error)
                        }
                    }
                } else if line.is_empty() {
                    ChunkEnd::Success
                } else {
                    status.command_line = line.into();
                    save(&status);
                    let statistics = chunk_path(folder, chunk, "statistics");
                    self.execute(node, line, log, (name, index), statistics)
                }
            }
        };

        status.end_date_time = now_text();
        status.elapsed_time = started.elapsed().as_secs_f64();
        status.compute_session_uid = Some(session.uid.clone());
        status.status = match end {
            ChunkEnd::Success => "SUCCESS",
            ChunkEnd::Stopped => "STOPPED",
            ChunkEnd::Failed(_) => "ERROR",
        }
        .into();
        save(&status);
        tracing::debug!("[Process chunk] elapsed time: {:.3} s", status.elapsed_time);
        end
    }

    /// Runs a command line, its output into the chunk's log, in the node's
    /// folder; stops it when asked to. A program that reports itself writes the
    /// chunk's statistics file; one that does not is sampled from outside.
    fn execute(
        &self,
        node: &Node,
        line: &str,
        mut log: File,
        (name, index): (&str, usize),
        statistics: PathBuf,
    ) -> ChunkEnd {
        let folder = Path::new(&node.internal_folder);
        let words = match split_command(line) {
            Ok(words) if !words.is_empty() => words,
            Ok(_) => return ChunkEnd::Failed("empty command line".into()),
            Err(error) => return ChunkEnd::Failed(format!("command line: {error}")),
        };
        // CameraInit's `processChunk` gives its program the views in a file.
        if node.desc.name == "CameraInit"
            && let Some(views) = process::viewpoints_file(node)
            && let Err(error) = write_json(&folder.join("viewpoints.sfm"), &views)
        {
            return ChunkEnd::Failed(format!("viewpoints.sfm: {error}"));
        }
        let mut launches = plugins::launches(node.desc, &words[0])
            .into_iter()
            .peekable();
        while let Some(launch) = launches.next() {
            let last = launches.peek().is_none();
            let end = self.launch(
                &launch,
                folder,
                &words,
                &mut log,
                (name, index),
                &statistics,
            );
            match end {
                Some(end) => return end,
                None if last => break,
                None => {}
            }
        }
        ChunkEnd::Failed(format!("{} cannot be run", words[0]))
    }

    /// Runs a command line in this way; `None` if it cannot be.
    fn launch(
        &self,
        launch: &Launch,
        folder: &Path,
        words: &[String],
        log: &mut File,
        (name, index): (&str, usize),
        statistics: &Path,
    ) -> Option<ChunkEnd> {
        let output = |log: &File| log.try_clone().map(Stdio::from);
        let (Ok(stdout), Ok(stderr)) = (output(log), output(log)) else {
            return Some(ChunkEnd::Failed("cannot write the log".into()));
        };
        let mut command = launch.command(&words[0]);
        command
            .args(&words[1..])
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(stderr);
        crate::gstreamer::pass_on(&self.context.environment, &mut command);
        // Its own process group, so that Meshroom is not killed with it.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let token = self.telemetry.as_ref().map(|t| {
            let token = t.token(name, index);
            let endpoint = t.listener.expect(&token);
            command
                .env(TELEMETRY_VARIABLE, endpoint.to_string())
                .env(STATISTICS_VARIABLE, statistics)
                .env(INTERVAL_VARIABLE, t.interval().to_string());
            (t, token)
        });
        let mut child: Child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                let message = format!("{}: {error}", words[0]);
                let _ = writeln!(log, "{message}");
                if matches!(launch, Launch::Library { .. }) {
                    return None;
                }
                return Some(ChunkEnd::Failed(message));
            }
        };
        // A program that does not report is sampled from outside, as upstream does. Until it
        // has had time to say hello the samples are only kept, so that a short program
        // still gets its file; one that reports writes the file itself.
        let started = Instant::now();
        let mut watch = Some(match &token {
            Some((telemetry, _)) => Watch::held(
                child.id(),
                statistics.to_owned(),
                telemetry.listener.shared_interval(),
            ),
            None => Watch::start(child.id(), statistics.to_owned(), Default::default()),
        });
        let end = loop {
            if let Some((telemetry, token)) = &token {
                if telemetry.listener.greeted(token) {
                    if let Some(watch) = watch.take() {
                        watch.cancel();
                    }
                } else if started.elapsed() >= HELLO_WAIT
                    && let Some(watch) = &watch
                {
                    watch.release();
                }
            }
            if let Some(end) = self.wait(&mut child, launch, &words[0], log) {
                break end;
            }
            thread::sleep(Duration::from_millis(50));
        };
        if let Some(watch) = watch {
            watch.finish();
        }
        end
    }

    /// How the program ended, once it has, or `None` in it if it was not run;
    /// stops it when asked to.
    fn wait(
        &self,
        child: &mut Child,
        launch: &Launch,
        program: &str,
        log: &mut File,
    ) -> Option<Option<ChunkEnd>> {
        // Only a signal is written to it, which Windows has none of.
        #[cfg(not(unix))]
        let _ = log;
        {
            match child.try_wait() {
                Ok(Some(exit)) if exit.success() => return Some(Some(ChunkEnd::Success)),
                Ok(Some(exit)) if launch.failed_to_start(exit.code()) => return Some(None),
                Ok(Some(exit)) => {
                    #[cfg(unix)]
                    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&exit) {
                        let _ = write!(log, "Process was killed by signal: {signal}");
                    }
                    return Some(Some(ChunkEnd::Failed(format!(
                        "{program} ended with {exit}"
                    ))));
                }
                Ok(None) => {}
                Err(error) => return Some(Some(ChunkEnd::Failed(error.to_string()))),
            }
            if self.stop.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Some(Some(ChunkEnd::Stopped));
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_lines_split_as_shlex() {
        let words = split_command(r#"prog  --a "x y" --b 'q "r"' c\ d "e\"f\g""#).unwrap();
        assert_eq!(
            words,
            ["prog", "--a", "x y", "--b", "q \"r\"", "c d", "e\"f\\g"]
        );
        assert_eq!(split_command(r#"--weights """#).unwrap(), ["--weights", ""]);
        assert!(split_command("\"open").is_err());
    }

    #[test]
    fn identifiers() {
        let id = unique_id();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "1");
        assert_ne!(unique_id(), id);
        assert_eq!(now_text().len(), 26);
    }
}
