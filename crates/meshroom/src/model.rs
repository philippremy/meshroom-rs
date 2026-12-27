//! A project as the panels show it: evaluated once when it is opened, with the
//! pins and edges of its graph. Nothing here draws.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use meshroom_core::{
    Context, NodeStatus, Project,
    desc::NodeType,
    evaluate,
    evaluate::{Attribute, Error},
    node_status, project, registry,
};

/// The node types whose result the 3D viewer shows first: upstream's "sfm"
/// category, with `SfMBootStrapping` spelled as the node is, and with
/// `SfMColorizing`, which gives the points their colours.
pub const SFM_NODES: [&str; 9] = [
    "StructureFromMotion",
    "GlobalSfM",
    "PanoramaEstimation",
    "SfMTransform",
    "SfMAlignment",
    "SfMExpanding",
    "SfMBootStrapping",
    "NodalSfM",
    "SfMColorizing",
];

/// The extensions of the SfMData files the 3D viewer reads; it reads meshes too
/// (`scene::MESH_EXTENSIONS`). Not `json`, which is text, as upstream: nodes
/// write their tracks, lights and detections in it.
const SCENE_EXTENSIONS: [&str; 5] = ["sfm", "usda", "usdc", "usd", "ply"];

/// Whether the 3D viewer reads a file, by its extension.
fn is_scene(path: &Path) -> bool {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let extension = extension.as_str();
    SCENE_EXTENSIONS.contains(&extension) || crate::scene::MESH_EXTENSIONS.contains(&extension)
}

/// The node types that upstream leaves out of a new project from a pipeline.
const OUTPUT_NODES: [&str; 1] = ["CopyFiles"];

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A project file.
    File(PathBuf),
    /// A new project from a template, which has nowhere to be computed yet.
    Pipeline {
        path: PathBuf,
        /// As upstream, a template opened as a file keeps its output nodes,
        /// and one named with `--pipeline` does not.
        outputs: bool,
    },
    /// A new project with nothing in it.
    Empty,
}

pub struct Document {
    pub source: Source,
    /// The project as edited, from which all else here is worked out.
    pub project: Project,
    pub cache_dir: Option<PathBuf>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<Edge>,
    /// The nodes with those they depend on first.
    pub order: Vec<usize>,
}

/// An image of a `CameraInit` node.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Viewpoint {
    pub view_id: i64,
    pub pose_id: i64,
    pub path: PathBuf,
    pub intrinsic_id: i64,
    /// -1 when the image is not part of a rig.
    pub rig_id: i64,
    pub sub_pose_id: i64,
    /// The image's metadata as `CameraInit` read it.
    pub metadata: serde_json::Map<String, serde_json::Value>,
}

impl Viewpoint {
    /// A metadata value by its name: the key itself, else `Exif:` and the name,
    /// else the name in any other namespace, case ignored.
    ///
    /// Upstream takes the first key that ends with the name, so that "Make"
    /// can find `Exif:LensMake` and "Model" `Exif:LensModel`.
    pub fn metadata(&self, name: &str) -> Option<String> {
        let found = |test: &dyn Fn(&str) -> bool| {
            self.metadata
                .iter()
                .find(|(key, _)| test(key))
                .map(|(_, value)| value)
        };
        let in_namespace = |key: &str, namespace: Option<&str>| {
            key.rsplit_once(':').is_some_and(|(ns, rest)| {
                rest.eq_ignore_ascii_case(name)
                    && namespace.is_none_or(|n| ns.eq_ignore_ascii_case(n))
            })
        };
        let value = found(&|key| key.eq_ignore_ascii_case(name))
            .or_else(|| found(&|key| in_namespace(key, Some("Exif"))))
            .or_else(|| found(&|key| in_namespace(key, None)))?;
        let text = match value {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        (!text.is_empty()).then_some(text)
    }
}

/// A camera of a `CameraInit` node, as far as the gallery shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Intrinsic {
    pub id: i64,
    /// `calibrated`, `estimated`, `unknown` or `none`.
    pub initialization: String,
    pub distortion_initialization: String,
    /// The camera model: `pinhole`, `radial3`, …
    pub model: String,
}

pub struct GraphNode {
    pub name: String,
    pub label: String,
    pub node_type: String,
    pub position: [f32; 2],
    /// The colour the user gave it, as `#rrggbb`.
    pub color: Option<[u8; 3]>,
    pub comment: String,
    pub result: Result<meshroom_core::Node<'static>, Error>,
    /// What the file holds for a node that could not be worked out.
    pub raw: Option<String>,
    /// The id the file has for it, which a template does not.
    pub stored_uid: Option<String>,
    /// Where it is computed, under that id or else the one worked out here.
    pub folder: Option<PathBuf>,
    pub status: NodeStatus,
    /// The pins, those of the outputs above those of the inputs.
    pub outputs: Vec<Pin>,
    pub inputs: Vec<Pin>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub name: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    Output(usize),
    Input(usize),
    /// The node itself: the order of computation, or an attribute without a pin.
    Node,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub from: (usize, Anchor),
    pub to: (usize, Anchor),
    /// The link as the project has it: `Node.attribute`, and the path of the
    /// input it goes to, such as `inputs[1]`.
    pub source: String,
    pub target: String,
}

impl Document {
    pub fn open(path: &Path) -> Result<Self, project::Error> {
        let project = Project::load(path)?;
        // As upstream does, take a template for something to start from.
        Ok(if project.is_template(path) {
            let source = Source::Pipeline {
                path: path.into(),
                outputs: true,
            };
            Self::new(project, source, environment())
        } else {
            Self::new(project, Source::File(path.into()), environment())
        })
    }

    /// A new project from a pipeline template.
    pub fn from_pipeline(path: &Path) -> Result<Self, project::Error> {
        let mut project = Project::load(path)?;
        for node_type in OUTPUT_NODES {
            project.remove_type(node_type);
        }
        let source = Source::Pipeline {
            path: path.into(),
            outputs: false,
        };
        Ok(Self::new(project, source, environment()))
    }

    /// A new project with nothing in it, as the home page's "Empty project".
    pub fn empty() -> Self {
        let project = Project::parse(r#"{"header": {}, "graph": {}}"#).expect("an empty project");
        Self::new(project, Source::Empty, environment())
    }

    /// The document for a changed project, its nodes' status read again.
    pub fn with(&self, project: Project) -> Self {
        Self::new(project, self.source.clone(), environment())
    }

    /// The document once saved to a file, which gives it its cache folder.
    pub fn saved_as(&self, path: &Path) -> Self {
        Self::new(
            self.project.clone(),
            Source::File(path.into()),
            environment(),
        )
    }

    /// The file upstream would write for the project. A new project names the
    /// pipeline it was made from, as upstream's do.
    pub fn saved_text(&self) -> String {
        let mut project = self.project.clone();
        if let Source::Pipeline { path, .. } = &self.source
            && let Some(name) = path.file_stem().and_then(|s| s.to_str())
        {
            project.set_header(
                "sourceTemplate",
                serde_json::json!({"name": name, "plugin": null}),
            );
        }
        project.saved_text(registry(), &self.context())
    }

    /// What computing and saving take: the cache folder and the environment.
    pub fn context(&self) -> Context {
        Context {
            cache_dir: self
                .cache_dir
                .as_ref()
                .map_or("MeshroomCache".into(), |dir| dir.display().to_string()),
            environment: environment(),
            ..Context::default()
        }
    }

    /// Reads the project and the status of its nodes again.
    pub fn reload(&self) -> Result<Self, project::Error> {
        match &self.source {
            Source::File(path)
            | Source::Pipeline {
                path,
                outputs: true,
            } => Self::open(path),
            Source::Pipeline { path, .. } => Self::from_pipeline(path),
            Source::Empty => Ok(self.with(self.project.clone())),
        }
    }

    pub fn title(&self) -> String {
        let (Source::File(path) | Source::Pipeline { path, .. }) = &self.source else {
            return "Untitled".into();
        };
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        match self.source {
            Source::File(_) => name.into_owned(),
            _ => format!("New {name} project"),
        }
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.name == name)
    }

    pub fn camera_inits(&self) -> Vec<usize> {
        let mut found: Vec<usize> = (0..self.nodes.len())
            .filter(|&i| self.nodes[i].node_type == "CameraInit")
            .collect();
        found.sort_by_key(|i| self.order.iter().position(|o| o == i));
        found
    }

    /// The `CameraInit` that a node's images come from: itself, or the first
    /// one found going up its links.
    pub fn camera_init_of(&self, node: usize) -> Option<usize> {
        let mut seen = vec![false; self.nodes.len()];
        let mut next = std::collections::VecDeque::from([node]);
        while let Some(i) = next.pop_front() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            if self.nodes[i].node_type == "CameraInit" {
                return Some(i);
            }
            next.extend(self.edges.iter().filter(|e| e.to.0 == i).map(|e| e.from.0));
        }
        None
    }

    pub fn viewpoints(&self, camera_init: usize) -> Vec<Viewpoint> {
        let Ok(node) = &self.nodes[camera_init].result else {
            return Vec::new();
        };
        let Some(list) = node.inputs.iter().find(|a| a.name == "viewpoints") else {
            return Vec::new();
        };
        let value = list.value();
        let items = value.as_array().map(Vec::as_slice).unwrap_or_default();
        items
            .iter()
            .filter_map(|item| {
                let metadata = match &item["metadata"] {
                    serde_json::Value::String(text) => serde_json::from_str(text).ok(),
                    serde_json::Value::Object(map) => Some(map.clone()),
                    _ => None,
                };
                Some(Viewpoint {
                    view_id: number(item, "viewId"),
                    pose_id: number(item, "poseId"),
                    path: item["path"].as_str().filter(|p| !p.is_empty())?.into(),
                    intrinsic_id: number(item, "intrinsicId"),
                    rig_id: number(item, "rigId"),
                    sub_pose_id: number(item, "subPoseId"),
                    metadata: metadata.unwrap_or_default(),
                })
            })
            .collect()
    }

    /// The cameras of a `CameraInit` node.
    pub fn intrinsics(&self, camera_init: usize) -> Vec<Intrinsic> {
        let Ok(node) = &self.nodes[camera_init].result else {
            return Vec::new();
        };
        let Some(list) = node.inputs.iter().find(|a| a.name == "intrinsics") else {
            return Vec::new();
        };
        let value = list.value();
        let items = value.as_array().map(Vec::as_slice).unwrap_or_default();
        let text =
            |item: &serde_json::Value, key: &str| item[key].as_str().unwrap_or_default().to_owned();
        items
            .iter()
            .map(|item| Intrinsic {
                id: number(item, "intrinsicId"),
                initialization: text(item, "initializationMode"),
                distortion_initialization: text(item, "distortionInitializationMode"),
                model: text(item, "type"),
            })
            .collect()
    }

    /// The node whose reconstruction is shown first: the last computed one.
    pub fn default_scene_node(&self) -> Option<usize> {
        self.order.iter().rev().copied().find(|&i| {
            let node = &self.nodes[i];
            SFM_NODES.contains(&node.node_type.as_str())
                && node.status.status == meshroom_core::Status::Success
                && !self.scene_files(i).is_empty()
        })
    }

    /// The outputs of a node that the 3D viewer shows, as upstream's `viewNode` picks them:
    /// the first it reads, and those meant for it (semantic `3d`), as (label, file). Only
    /// files that exist.
    pub fn scene_files(&self, node: usize) -> Vec<(String, PathBuf)> {
        let graph_node = &self.nodes[node];
        let Ok(evaluated) = &graph_node.result else {
            return Vec::new();
        };
        let mut files = Vec::new();
        for output in evaluated.outputs.iter().filter(|a| a.enabled) {
            let Some(path) = output.value().as_str().map(PathBuf::from) else {
                continue;
            };
            if (files.is_empty() || output.desc.semantic == "3d")
                && is_scene(&path)
                && path.is_file()
            {
                let label = format!("{}.{}", graph_node.label, output.desc.label);
                files.push((label, path));
            }
        }
        files
    }

    /// The outputs of a node that are images for each view: (name, template).
    pub fn image_outputs(&self, node: usize) -> Vec<(String, String)> {
        let Ok(evaluated) = &self.nodes[node].result else {
            return Vec::new();
        };
        evaluated
            .outputs
            .iter()
            .filter(|a| a.enabled && a.desc.semantic == "image")
            .filter_map(|a| Some((a.name.clone(), a.value().as_str()?.to_owned())))
            .filter(|(_, template)| !template.is_empty())
            .collect()
    }

    /// The value of a node's attribute, input or output, by name.
    pub fn value(&self, node: usize, name: &str) -> Option<serde_json::Value> {
        let evaluated = self.nodes[node].result.as_ref().ok()?;
        evaluated
            .inputs
            .iter()
            .chain(&evaluated.outputs)
            .find(|a| a.name == name)
            .map(Attribute::value)
    }

    /// The input attributes of a node.
    pub fn inputs(&self, node: usize) -> &[Attribute<'static>] {
        match &self.nodes[node].result {
            Ok(evaluated) => &evaluated.inputs,
            Err(_) => &[],
        }
    }

    /// The output attributes of a node.
    pub fn outputs(&self, node: usize) -> &[Attribute<'static>] {
        match &self.nodes[node].result {
            Ok(evaluated) => &evaluated.outputs,
            Err(_) => &[],
        }
    }

    /// Upstream's `lastNodeOfType`: of the nodes of these types that depend on
    /// `start`, the deepest (then the last by name), a computed one first.
    pub fn last_of(&self, types: &[&str], start: usize) -> Option<usize> {
        let mut seen = vec![false; self.nodes.len()];
        let mut next = vec![start];
        let mut found = Vec::new();
        while let Some(i) = next.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            if types.contains(&self.nodes[i].node_type.as_str()) {
                found.push(i);
            }
            next.extend(self.edges.iter().filter(|e| e.from.0 == i).map(|e| e.to.0));
        }
        let depth = self.depths();
        found.sort_by(|&a, &b| {
            (depth[a], &self.nodes[a].name).cmp(&(depth[b], &self.nodes[b].name))
        });
        let computed = found
            .iter()
            .rev()
            .find(|&&i| self.nodes[i].status.status == meshroom_core::Status::Success);
        computed.or(found.last()).copied()
    }

    /// How far each node is from the nodes that depend on nothing.
    fn depths(&self) -> Vec<usize> {
        let mut depth = vec![0; self.nodes.len()];
        for &i in &self.order {
            for edge in self.edges.iter().filter(|e| e.to.0 == i) {
                depth[i] = depth[i].max(depth[edge.from.0] + 1);
            }
        }
        depth
    }

    fn new(project: Project, source: Source, environment: HashMap<String, String>) -> Self {
        let cache_dir = match &source {
            Source::File(path) => Some(project.cache_dir(path)),
            Source::Pipeline { .. } | Source::Empty => None,
        };
        let context = Context {
            cache_dir: cache_dir
                .as_ref()
                .map_or("MeshroomCache".into(), |dir| dir.display().to_string()),
            environment,
            ..Context::default()
        };
        let results = evaluate(&project, registry(), &context);
        let project = &project;

        let links: Vec<Vec<(String, String)>> =
            results.iter().map(|(n, _)| project.links(n)).collect();
        // (node, attribute) of everything that something else is linked to.
        let linked_from: HashSet<(&str, &str)> = links
            .iter()
            .flatten()
            .filter_map(|(_, source)| source.split_once('.'))
            .map(|(node, attribute)| (node, root(attribute)))
            .collect();

        let mut nodes = Vec::new();
        for (i, (name, result)) in results.into_iter().enumerate() {
            let stored = &project.nodes()[&name];
            let node_type = stored["nodeType"].as_str().unwrap_or("?").to_owned();
            let desc = registry().get(&node_type);
            let linked_in: Vec<&str> = links[i].iter().map(|(a, _)| root(a)).collect();
            let used: Vec<&str> = linked_from
                .iter()
                .filter(|(node, _)| *node == name)
                .map(|(_, attribute)| *attribute)
                .collect();
            let (outputs, inputs) = pins(desc, result.as_ref().ok(), &linked_in, &used);

            let stored_uid = stored["uid"].as_str().map(str::to_owned);
            let uid = stored_uid
                .as_ref()
                .or(result.as_ref().ok().map(|node| &node.uid));
            let folder = match (&cache_dir, uid) {
                (Some(cache), Some(uid)) => Some(cache.join(&node_type).join(uid)),
                _ => None,
            };
            let status = folder.as_deref().map(node_status).unwrap_or_default();
            let coordinate = |axis: usize| stored["position"][axis].as_f64().unwrap_or(0.0) as f32;
            let internal = |key: &str| stored["internalInputs"][key].as_str().unwrap_or_default();
            nodes.push(GraphNode {
                label: project.label(&name),
                position: [coordinate(0), coordinate(1)],
                color: color(internal("color")),
                comment: internal("comment").to_owned(),
                name,
                node_type,
                raw: (result.is_err())
                    .then(|| serde_json::to_string_pretty(&stored["inputs"]).unwrap_or_default()),
                result,
                stored_uid,
                folder,
                status,
                outputs,
                inputs,
            });
        }

        let index: HashMap<&str, usize> = nodes
            .iter()
            .enumerate()
            .map(|(i, node)| (node.name.as_str(), i))
            .collect();
        let mut edges = Vec::new();
        for (to, node_links) in links.iter().enumerate() {
            for (target, source) in node_links {
                let Some((from_name, attribute)) = source.split_once('.') else {
                    continue;
                };
                let Some(&from) = index.get(from_name) else {
                    continue;
                };
                let position =
                    |pins: &[Pin], name: &str| pins.iter().position(|p| p.name == root(name));
                let from_anchor = position(&nodes[from].outputs, attribute)
                    .map(Anchor::Output)
                    .or_else(|| position(&nodes[from].inputs, attribute).map(Anchor::Input))
                    .unwrap_or(Anchor::Node);
                let edge = Edge {
                    from: (from, from_anchor),
                    to: (
                        to,
                        position(&nodes[to].inputs, target).map_or(Anchor::Node, Anchor::Input),
                    ),
                    source: source.clone(),
                    target: target.clone(),
                };
                // Several items of a list may come from the same place.
                if !edges
                    .iter()
                    .any(|e: &Edge| e.from == edge.from && e.to == edge.to)
                {
                    edges.push(edge);
                }
            }
        }
        let order = order(nodes.len(), &edges);
        Self {
            source,
            project: project.clone(),
            cache_dir,
            nodes,
            edges,
            order,
        }
    }
}

/// By the longest chain of nodes that leads to each, then as in the file.
fn order(count: usize, edges: &[Edge]) -> Vec<usize> {
    let mut depth = vec![0; count];
    // A cycle, which only a broken file has, ends after as many rounds as nodes.
    for _ in 0..count {
        let mut changed = false;
        for edge in edges {
            let after = depth[edge.from.0] + 1;
            if depth[edge.to.0] < after {
                depth[edge.to.0] = after;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|&i| depth[i]);
    order
}

/// The file an output has for one view: `<VIEW_ID>`, `<INTRINSIC_ID>`,
/// `<POSE_ID>` and `<FILESTEM>` filled in, and a `*` matched against the files
/// there.
pub fn image_file(template: &str, view: &Viewpoint) -> Option<PathBuf> {
    let stem = view.path.file_stem()?.to_string_lossy();
    let path = template
        .replace("<VIEW_ID>", &view.view_id.to_string())
        .replace("<INTRINSIC_ID>", &view.intrinsic_id.to_string())
        .replace("<POSE_ID>", &view.pose_id.to_string())
        .replace("<FILESTEM>", &stem);
    let path = PathBuf::from(path);
    let name = path.file_name()?.to_str()?;
    let Some((start, end)) = name.split_once('*') else {
        return Some(path);
    };
    let mut found: Vec<PathBuf> = std::fs::read_dir(path.parent()?)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end)
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// The process's variables, and those of what was downloaded that it does
/// not set (`meshroom_core::downloads`).
fn environment() -> HashMap<String, String> {
    let mut environment = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .collect();
    if let Some(folder) = meshroom_core::downloads::folder() {
        meshroom_core::downloads::fill(
            &mut environment,
            &folder,
            meshroom_core::plugins::downloads(),
        );
    }
    environment
}

/// The attribute that `list[0].item` belongs to.
fn root(path: &str) -> &str {
    path.split(['.', '[']).next().unwrap_or(path)
}

fn color(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6)?;
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// Which attributes have a pin, as upstream's graph editor decides: the visible
/// outputs, the visible exposed inputs, and whatever is linked.
fn pins(
    desc: Option<&NodeType>,
    node: Option<&meshroom_core::Node>,
    linked_in: &[&str],
    used: &[&str],
) -> (Vec<Pin>, Vec<Pin>) {
    let (mut outputs, mut inputs) = (Vec::new(), Vec::new());
    let pin = |name: &str, label: &str| Pin {
        name: name.into(),
        label: if label.is_empty() { name } else { label }.into(),
    };
    let linked = |name: &str| linked_in.contains(&name) || used.contains(&name);
    let enabled = |list: Option<&[Attribute]>, name: &str, otherwise: bool| {
        list.and_then(|list| list.iter().find(|a| a.name == name))
            .map_or(otherwise, |a| a.enabled)
    };
    if let Some(desc) = desc {
        for output in &desc.outputs {
            let on = enabled(node.map(|n| &n.outputs[..]), &output.name, output.enabled);
            if output.visible && on || linked(&output.name) {
                outputs.push(pin(&output.name, &output.label));
            }
        }
        for input in &desc.inputs {
            let on = enabled(node.map(|n| &n.inputs[..]), &input.name, input.enabled);
            if input.visible && input.exposed && on || linked(&input.name) {
                inputs.push(pin(&input.name, &input.label));
            }
        }
    }
    // What no description names: every link of a node of an unknown type.
    let extra = |list: &mut Vec<Pin>, other: &[Pin], name: &str| {
        let known = |pins: &[Pin]| pins.iter().any(|p| p.name == name);
        let internal = name == "flowInputs" || name == "flowOutput";
        if !internal && !known(list) && !known(other) {
            list.push(pin(name, name));
        }
    };
    for name in linked_in {
        extra(&mut inputs, &outputs, name);
    }
    let mut used = used.to_vec();
    used.sort_unstable();
    for name in used {
        extra(&mut outputs, &inputs, name);
    }
    (outputs, inputs)
}

/// A number of a viewpoint or intrinsic, written as a number or a string; -1 if
/// there is none.
fn number(item: &serde_json::Value, key: &str) -> i64 {
    let value = &item[key];
    value
        .as_i64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(graph: &str) -> Document {
        let project = Project::parse(&format!(r#"{{"graph": {graph}}}"#)).unwrap();
        let source = Source::Pipeline {
            path: "test.mgt".into(),
            outputs: true,
        };
        Document::new(project, source, HashMap::new())
    }

    /// Every node type at once, as upstream saved them.
    #[test]
    fn opens_a_saved_project() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../meshroom-core/tests/data/all_nodes.mg");
        let document = Document::open(&path).unwrap();
        assert_eq!(document.nodes.len(), 338);
        assert_eq!(document.order.len(), 338);
        assert!(!document.edges.is_empty());
        assert_eq!(
            document.cache_dir,
            path.parent().map(|p| p.join("MeshroomCache"))
        );
        assert_eq!(document.title(), "all_nodes");
        assert_eq!(document.reload().unwrap().edges, document.edges);
    }

    #[test]
    fn metadata_by_name() {
        let metadata = serde_json::json!({
            "Exif:LensMake": "Apple",
            "Exif:LensModel": "iPhone 7 back camera",
            "ICCProfile:model": "sRGB",
            "Make": "Apple",
            "Model": "iPhone 7",
            "Exif:FocalLength": "3.99",
            "Exif:FocalLengthIn35mmFilm": "28",
            "Exif:BodySerialNumber": "",
        });
        let view = Viewpoint {
            metadata: metadata.as_object().unwrap().clone(),
            ..Default::default()
        };
        assert_eq!(view.metadata("Model").as_deref(), Some("iPhone 7"));
        assert_eq!(view.metadata("make").as_deref(), Some("Apple"));
        assert_eq!(view.metadata("FocalLength").as_deref(), Some("3.99"));
        assert_eq!(
            view.metadata("FocalLengthIn35mmFilm").as_deref(),
            Some("28")
        );
        assert_eq!(view.metadata("BodySerialNumber"), None);
        assert_eq!(view.metadata("LensSerialNumber"), None);
    }

    #[test]
    fn image_files_of_a_view() {
        let view = Viewpoint {
            view_id: 12,
            pose_id: 12,
            path: "/images/IMG_1.JPG".into(),
            ..Default::default()
        };
        let file = |template: &str| image_file(template, &view).map(|p| p.display().to_string());
        assert_eq!(file("/c/<VIEW_ID>.exr").unwrap(), "/c/12.exr");
        assert_eq!(file("/c/<FILESTEM>_x.png").unwrap(), "/c/IMG_1_x.png");
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let pattern = format!("{}/mo*.rs", here.display());
        assert!(file(&pattern).unwrap().ends_with("src/model.rs"));
        assert_eq!(file(&format!("{}/none*.rs", here.display())), None);
    }

    #[test]
    fn files_of_the_3d_viewer() {
        for file in ["cameraInit.sfm", "sfm.USDA", "mesh.obj", "cloud.ply"] {
            assert!(is_scene(Path::new(file)), "{file}");
        }
        // Tracks, not a scene.
        for file in ["tracksFile.json", "matches.txt", "image.exr", "folder"] {
            assert!(!is_scene(Path::new(file)), "{file}");
        }
    }

    #[test]
    fn output_nodes_of_a_template() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/outputs.mgt");
        for (document, nodes) in [
            (Document::open(&path).unwrap(), 2),
            (Document::from_pipeline(&path).unwrap(), 1),
        ] {
            assert_eq!(document.nodes.len(), nodes);
            assert_eq!(document.reload().unwrap().nodes.len(), nodes);
        }
    }

    #[test]
    fn pins_and_edges() {
        let document = document(
            r##"{
            "CameraInit_1": {"nodeType": "CameraInit", "position": [1, 2]},
            "FeatureExtraction_1": {"nodeType": "FeatureExtraction",
                "inputs": {"input": "{CameraInit_1.output}"},
                "internalInputs": {"color": "#ff8000", "label": "Features"}},
            "FeatureMatching_1": {"nodeType": "FeatureMatching",
                "inputs": {"input": "{FeatureExtraction_1.input}",
                           "featuresFolders": ["{FeatureExtraction_1.output}",
                                               "{FeatureExtraction_1.output}"]},
                "internalInputs": {"flowInputs": ["{CameraInit_1.flowOutput}"]}},
            "Other_1": {"nodeType": "Unheard",
                "inputs": {"a": "{FeatureMatching_1.output}"}}
        }"##,
        );
        let [camera, extraction, matching, other] = &document.nodes[..] else {
            panic!("four nodes");
        };
        assert_eq!(camera.position, [1.0, 2.0]);
        assert_eq!(extraction.label, "Features");
        assert_eq!(extraction.color, Some([255, 128, 0]));
        assert!(other.result.is_err());
        assert_eq!(other.inputs.len(), 1);
        assert_eq!(document.title(), "New test project");
        assert!(document.cache_dir.is_none());
        assert_eq!(document.order, [0, 1, 2, 3]);
        assert_eq!(order(3, &[]), [0, 1, 2]);
        let backwards = |from, to| Edge {
            from: (from, Anchor::Node),
            to: (to, Anchor::Node),
            source: String::new(),
            target: String::new(),
        };
        assert_eq!(order(3, &[backwards(2, 1), backwards(1, 0)]), [2, 1, 0]);

        let pin = |pins: &[Pin], name: &str| pins.iter().position(|p| p.name == name).unwrap();
        let output = |node: &GraphNode, name: &str| Anchor::Output(pin(&node.outputs, name));
        let input = |node: &GraphNode, name: &str| Anchor::Input(pin(&node.inputs, name));
        let edge = |from, a, to, b| ((from, a), (to, b));
        let ends: Vec<_> = document.edges.iter().map(|e| (e.from, e.to)).collect();
        assert_eq!(
            ends,
            [
                edge(0, output(camera, "output"), 1, input(extraction, "input")),
                // From an input, which passes its value on.
                edge(1, input(extraction, "input"), 2, input(matching, "input")),
                edge(
                    1,
                    output(extraction, "output"),
                    2,
                    input(matching, "featuresFolders")
                ),
                edge(0, Anchor::Node, 2, Anchor::Node),
                edge(2, output(matching, "output"), 3, input(other, "a")),
            ]
        );
    }
}
