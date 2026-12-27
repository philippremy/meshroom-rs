//! What a graph computes: the values of every attribute once links are followed,
//! each node's unique id and cache folder, and its command lines.
//!
//! The rules are those of upstream's `baseNode.py` and `attribute.py`.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
};

use serde_json::{Map, Value};

use crate::{
    desc::{self, Kind, NodeType, Registry, Size, Type, internal_inputs},
    expr::{self, Scope},
    format::{FormatError, format, substitute},
    project::Project,
    python,
};

/// What the results depend on besides the project itself.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The folder of the cache, `MeshroomCache` next to the project by default.
    pub cache_dir: String,
    /// The variables that `${NAME}` in a value stands for.
    pub environment: HashMap<String, String>,
    /// Limits passed to AliceVision's programs when above zero; upstream takes
    /// them from the cgroup on Linux.
    pub max_memory: u64,
    pub max_cores: u64,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    #[error("unknown node type {0}")]
    UnknownType(String),
    #[error("{node_type} is version {found} in the project, {known} here")]
    Version {
        node_type: String,
        found: String,
        known: String,
    },
    #[error("the node is linked to itself")]
    Cycle,
    #[error("linked node {0}: {1}")]
    Dependency(String, Box<Error>),
    #[error("{0}")]
    Value(String),
    #[error("not supported yet: {0}")]
    Unsupported(String),
}

impl From<expr::Error> for Error {
    fn from(error: expr::Error) -> Self {
        Error::Value(error.to_string())
    }
}

/// An attribute of a node in a graph.
#[derive(Debug, Clone)]
pub struct Attribute<'r> {
    pub desc: &'r desc::Attribute,
    pub name: String,
    pub enabled: bool,
    pub data: Data<'r>,
    pub link: Option<Link>,
    /// Set for outputs.
    output: Option<Output>,
}

#[derive(Debug, Clone)]
pub enum Data<'r> {
    Value(Value),
    List(Vec<Attribute<'r>>),
    Group(Vec<Attribute<'r>>),
}

/// Where a linked attribute takes its value from.
#[derive(Debug, Clone)]
pub struct Link {
    /// `Node.attribute`, as written in the project.
    pub source: String,
    /// The unique id of the attribute at the start of the chain of links.
    uid: String,
    /// Whether that attribute is written by the computation.
    dynamic: bool,
}

#[derive(Debug, Clone)]
struct Output {
    /// The value without the cache folder, which the unique id is made of.
    invalidation: String,
    /// The node's id, for an output that the computation writes.
    dynamic: Option<String>,
    /// What a project file stores: for a value with `{}` in it, the template
    /// read from the file, else the one the node type gives.
    serialized: Value,
    /// The template the node type gives now, which a project file's
    /// description of the type holds.
    fresh: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct Node<'r> {
    pub desc: &'r NodeType,
    pub uid: String,
    pub internal_folder: String,
    pub inputs: Vec<Attribute<'r>>,
    pub internal: Vec<Attribute<'r>>,
    pub outputs: Vec<Attribute<'r>>,
    /// The number of pieces of work, when the files it depends on exist.
    pub size: Option<usize>,
    /// The program with its arguments, before anything that depends on chunks.
    pub command: Result<String, Error>,
    /// One for each chunk.
    pub command_lines: Result<Vec<String>, Error>,
    /// Words the user added to the end of each command line, a port addition: part of
    /// the uid when there are any.
    pub extra_arguments: String,
}

/// The result for every node of a project, in its order.
pub type Evaluation<'r> = Vec<(String, Result<Node<'r>, Error>)>;

pub fn evaluate<'r>(
    project: &Project,
    registry: &'r Registry,
    context: &Context,
) -> Evaluation<'r> {
    let mut graph = Graph {
        project,
        registry,
        context,
        done: BTreeMap::new(),
    };
    project
        .nodes()
        .keys()
        .map(|name| {
            graph.require(name);
            (name.clone(), graph.done[name].clone().expect("evaluated"))
        })
        .collect()
}

struct Graph<'a, 'r> {
    project: &'a Project,
    registry: &'r Registry,
    context: &'a Context,
    /// `None` while the node is being evaluated.
    done: BTreeMap<String, Option<Result<Node<'r>, Error>>>,
}

impl<'a, 'r> Graph<'a, 'r> {
    fn require(&mut self, name: &str) {
        if !self.done.contains_key(name) {
            self.done.insert(name.into(), None);
            let result = self.node(name);
            self.done.insert(name.into(), Some(result));
        }
    }

    fn node(&mut self, name: &str) -> Result<Node<'r>, Error> {
        let project = self.project;
        let stored = &project.nodes()[name];
        let type_name = stored["nodeType"].as_str().unwrap_or_default();
        let desc = self
            .registry
            .get(type_name)
            .ok_or_else(|| Error::UnknownType(type_name.into()))?;
        let version = stored["version"].as_str().unwrap_or_default();
        let major = |v: &str| v.split('.').next().unwrap_or_default().to_owned();
        if !version.is_empty() && major(version) != major(&desc.version) {
            return Err(Error::Version {
                node_type: type_name.into(),
                found: version.into(),
                known: desc.version.clone(),
            });
        }

        let mut inputs = Vec::new();
        for attribute in &desc.inputs {
            let value = stored["inputs"].get(&attribute.name);
            inputs.push(self.attribute(attribute, value)?);
        }
        let mut internal = Vec::new();
        for attribute in internal_inputs() {
            let value = stored["internalInputs"].get(&attribute.name);
            internal.push(self.attribute(attribute, value)?);
        }
        if HDR_NODES.contains(&desc.name.as_str()) {
            let brackets = self.brackets(name, &inputs);
            if let Some(attribute) = inputs.iter_mut().find(|a| a.name == "nbBrackets") {
                attribute.data = Data::Value(brackets.into());
            }
        }
        enable(&mut inputs, &[])?;

        let extra_arguments = stored[crate::edit::EXTRA_ARGUMENTS]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned();
        let mut uid = node_uid(desc, inputs.iter().chain(&internal))?;
        // Other arguments, other results: elsewhere than upstream's folder, which
        // stays that of the node without them.
        if !extra_arguments.is_empty() {
            uid = python::hash(&python::list([
                python::repr_str(&uid),
                python::repr_str(&extra_arguments),
            ]));
        }
        let internal_folder = format!("{}/{}/{uid}", self.context.cache_dir, desc.name);
        let mut node = Node {
            desc,
            uid,
            internal_folder,
            inputs,
            internal,
            outputs: Vec::new(),
            size: None,
            command: Ok(String::new()),
            command_lines: Ok(Vec::new()),
            extra_arguments,
        };
        let variables = self.outputs(&mut node, stored)?;
        node.size = self.size(&node).ok();
        node.command = self.command(&node, variables);
        node.command_lines = self.command_lines(&node);
        Ok(node)
    }

    /// An input as stored in the project, its links followed.
    fn attribute(
        &mut self,
        desc: &'r desc::Attribute,
        stored: Option<&Value>,
    ) -> Result<Attribute<'r>, Error> {
        let mut attribute = Attribute {
            desc,
            name: desc.name.clone(),
            enabled: desc.enabled,
            data: Data::Value(Value::Null),
            link: None,
            output: None,
        };
        let mut stored = stored;
        if let Some(path) = stored.and_then(Value::as_str).and_then(link_path) {
            match self.linked(path)? {
                Some(source) => {
                    attribute.link = Some(match &source.link {
                        Some(link) => Link {
                            source: path.into(),
                            ..link.clone()
                        },
                        None => Link {
                            source: path.into(),
                            uid: uid(&source)?,
                            dynamic: source.output.as_ref().is_some_and(|o| o.dynamic.is_some()),
                        },
                    });
                    attribute.data = source.data;
                    return Ok(attribute);
                }
                // Upstream drops a link to what does not exist.
                None => stored = None,
            }
        }
        attribute.data = match desc.kind {
            Type::ListAttribute => {
                let element = desc
                    .element_desc
                    .as_deref()
                    .ok_or_else(|| Error::Value(format!("{}: list without elements", desc.name)))?;
                let items = stored
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                Data::List(
                    items
                        .iter()
                        .map(|item| self.attribute(element, Some(item)))
                        .collect::<Result<_, _>>()?,
                )
            }
            kind if kind.is_group() => Data::Group(
                desc.items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        let value = match stored {
                            Some(Value::Array(values)) => values.get(i),
                            Some(values) => values.get(&item.name),
                            None => None,
                        };
                        self.attribute(item, value)
                    })
                    .collect::<Result<_, _>>()?,
            ),
            // A value for each key, such as each view.
            _ if desc.keyable => {
                let pairs = stored
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                // Upstream's keys are integers, such as view ids.
                let pair = |(key, value): (String, Value)| {
                    let key: i64 = key
                        .parse()
                        .map_err(|_| Error::Value(format!("{}: key {key}", desc.name)))?;
                    Ok::<_, Error>((key.to_string(), coerce(desc, value)?))
                };
                Data::Value(Value::Object(
                    pairs.into_iter().map(pair).collect::<Result<_, _>>()?,
                ))
            }
            _ => {
                let value = stored
                    .filter(|v| !v.is_null())
                    .cloned()
                    .or_else(|| desc.value.clone());
                Data::Value(coerce(
                    desc,
                    value.unwrap_or_else(|| empty_value(desc.kind)),
                )?)
            }
        };
        Ok(attribute)
    }

    /// The attribute that a link's `Node.path` names.
    fn linked(&mut self, path: &str) -> Result<Option<Attribute<'r>>, Error> {
        let Some((node_name, path)) = path.split_once('.') else {
            return Ok(None);
        };
        if !self.project.nodes().contains_key(node_name) {
            return Ok(None);
        }
        self.require(node_name);
        let node = match &self.done[node_name] {
            None => return Err(Error::Cycle),
            Some(Err(error)) => {
                return Err(Error::Dependency(node_name.into(), error.clone().into()));
            }
            Some(Ok(node)) => node,
        };
        if path == "flowOutput" {
            static FLOW: std::sync::OnceLock<desc::Attribute> = std::sync::OnceLock::new();
            let desc = FLOW.get_or_init(|| {
                serde_json::from_str(r#"{"type": "Flow", "name": "flowOutput"}"#).expect("a flow")
            });
            return Ok(Some(Attribute {
                desc,
                name: desc.name.clone(),
                enabled: true,
                data: Data::Value(Value::Null),
                link: None,
                output: None,
            }));
        }
        Ok(find(node.inputs.iter().chain(&node.outputs), path).cloned())
    }

    /// Fills the outputs and returns the variables that command lines and values
    /// can refer to.
    fn outputs(
        &mut self,
        node: &mut Node<'r>,
        stored: &Value,
    ) -> Result<HashMap<String, String>, Error> {
        let mut variables = HashMap::from([
            ("uid".to_string(), node.uid.clone()),
            ("nodeType".to_string(), node.desc.name.clone()),
            ("nodeCacheFolder".to_string(), node.internal_folder.clone()),
        ]);
        for attribute in &node.inputs {
            self.value_variables(attribute, &mut variables)?;
        }
        let mut without_cache = variables.clone();
        without_cache.insert("cache".into(), String::new());
        without_cache.insert(
            "nodeCacheFolder".into(),
            format!("/{}/{}", node.desc.name, node.uid),
        );

        let desc = node.desc;
        for output in &desc.outputs {
            let mut attribute = self.attribute(output, None)?;
            let dynamic = output.value.is_none() && output.value_expr.is_none();
            let expression = output.value_expr.is_some()
                || output
                    .value
                    .as_ref()
                    .and_then(Value::as_str)
                    .is_some_and(|v| v.contains('{'));
            let mut invalidation = String::new();
            let mut fresh = None;
            let mut serialized = Value::Null;
            if let Some(condition) = &output.enabled_expr {
                let scope = &mut Attributes {
                    attributes: &node.inputs,
                    outputs: &node.outputs,
                };
                attribute.enabled = expr::truthy(&condition.evaluate(scope)?);
            }
            if dynamic && !(output.kind == Type::ListAttribute || output.kind.is_group()) {
                attribute.data = Data::Value(Value::Null);
            }
            if expression {
                // As upstream, what the type gives is worked out even for a
                // disabled output, and is none where that fails.
                let given = match &output.value_expr {
                    Some(value) => {
                        let scope = &mut Attributes {
                            attributes: &node.inputs,
                            outputs: &node.outputs,
                        };
                        value.evaluate(scope).ok().filter(Value::is_string)
                    }
                    None => output.value.clone(),
                };
                let stored_template = stored["outputs"].get(&output.name).and_then(Value::as_str);
                serialized = stored_template
                    .map(Value::from)
                    .or_else(|| given.clone())
                    .unwrap_or_default();
                // An error in the expression of an enabled output is the
                // node's.
                if attribute.enabled
                    && stored_template.is_none()
                    && given.is_none()
                    && let Some(value) = &output.value_expr
                {
                    let scope = &mut Attributes {
                        attributes: &node.inputs,
                        outputs: &node.outputs,
                    };
                    value.evaluate(scope)?;
                }
                fresh = given.clone();
                let template = if !attribute.enabled {
                    Some(String::new())
                } else {
                    stored_template
                        .map(String::from)
                        .or_else(|| given.as_ref().and_then(Value::as_str).map(String::from))
                };
                // As upstream, a template that does not format leaves what it
                // has not filled in empty.
                let apply = |template: &str, variables: &HashMap<String, String>| {
                    format(template, |name| variables.get(name).cloned()).ok()
                };
                let mut value = String::new();
                if let Some(template) = template
                    && let Some(formatted) = apply(&template, &variables)
                {
                    value = formatted;
                    invalidation = apply(&template, &without_cache).unwrap_or_default();
                }
                attribute.data = Data::Value(coerce(output, value.into())?);
            }
            if !expression {
                serialized = attribute.value();
            }
            attribute.output = Some(Output {
                invalidation,
                dynamic: dynamic.then(|| node.uid.clone()),
                serialized,
                fresh,
            });
            let text = self.value_text(&attribute, false, &variables)?;
            variables.insert(format!("{}Value", output.name), text);
            node.outputs.push(attribute);
        }
        Ok(variables)
    }

    /// Adds `{nameValue}` for an input and, for a group, for its items.
    fn value_variables(
        &self,
        attribute: &Attribute,
        variables: &mut HashMap<String, String>,
    ) -> Result<(), Error> {
        if !attribute.enabled {
            return Ok(());
        }
        let text = self.value_text(attribute, false, variables)?;
        variables.insert(format!("{}Value", attribute.name), text);
        if let Data::Group(items) = &attribute.data {
            for item in items {
                self.value_variables(item, variables)?;
            }
        }
        Ok(())
    }

    /// A string value with `${VARIABLE}` and `{name}` resolved.
    fn expand(&self, text: &str, variables: &HashMap<String, String>) -> String {
        let text = substitute(text, |name| self.context.environment.get(name).cloned());
        match format(&text, |name| variables.get(name).cloned()) {
            Ok(expanded) => expanded,
            Err(FormatError::Missing(_)) => text,
            Err(FormatError::Brace) => String::new(),
        }
    }

    /// Upstream's `getValueStr`: the value as it appears on a command line.
    fn value_text(
        &self,
        attribute: &Attribute,
        quotes: bool,
        variables: &HashMap<String, String>,
    ) -> Result<String, Error> {
        let desc = attribute.desc;
        if desc.keyable {
            return Ok(python::json_line(&attribute.value()));
        }
        let quoted = |text: String| match quotes && !text.is_empty() {
            true => format!("\"{text}\""),
            false => text,
        };
        let join = |items: &[Attribute], quotes| {
            Ok::<_, Error>(
                items
                    .iter()
                    .map(|item| self.value_text(item, quotes, variables))
                    .collect::<Result<Vec<_>, _>>()?
                    .join(&desc.join_char),
            )
        };
        let spaced = desc.join_char == " ";
        Ok(match &attribute.data {
            Data::List(items) if spaced => join(items, quotes)?,
            Data::List(items) => quoted(join(items, false)?),
            Data::Group(items) => {
                let brackets: Vec<char> = desc.brackets.iter().flat_map(|b| b.chars()).collect();
                let mut text = join(items, spaced)?;
                if let [open, close] = brackets[..] {
                    text = format!("{open}{text}{close}");
                }
                match quotes && !spaced {
                    true => format!("\"{text}\""),
                    false => text,
                }
            }
            Data::Value(Value::Array(choices)) => {
                let choices: Vec<String> = choices.iter().map(python::str).collect();
                quoted(choices.join(&desc.join_char))
            }
            Data::Value(value) => {
                let text = match value {
                    Value::String(text) => self.expand(text, variables),
                    value => python::str(value),
                };
                match desc.kind {
                    Type::File | Type::StringParam | Type::ChoiceParam if quotes => {
                        format!("\"{text}\"")
                    }
                    _ => text,
                }
            }
        })
    }

    /// Upstream's node sizes: `desc/computation.py`, AliceVision's
    /// `parallelization.py` and the sizes of single node types.
    fn size(&mut self, node: &Node<'r>) -> Result<usize, Error> {
        let unknown = |name: &str| Error::Value(format!("size of {name} is not known"));
        let size = node
            .desc
            .size
            .as_ref()
            .ok_or_else(|| unknown(&node.desc.name))?;
        let input = |name: &str| {
            find(node.inputs.iter(), name).ok_or_else(|| Error::Value(format!("no input {name}")))
        };
        let path = |name: &str| match &input(name)?.data {
            Data::Value(Value::String(path)) => Ok(path.clone()),
            _ => Err(unknown(name)),
        };
        let int = |name: &str| input(name).map(|a| a.value().as_i64().unwrap_or(0));
        match size {
            Size::Static(size) => Ok(*size),
            Size::Dynamic(name) => self.dynamic_size(input(name)?),
            Size::MultiDynamic(names) => names
                .iter()
                .map(|name| self.dynamic_size(input(name)?))
                .sum(),
            Size::Views(name) | Size::ReconstructedViews(name) => {
                let path = path(name)?;
                let reconstructed = matches!(size, Size::ReconstructedViews(_));
                count_views(&path, reconstructed).ok_or_else(|| unknown(&path))
            }
            Size::DividedViews(name, divider) => {
                let path = path(name)?;
                let views = count_views(&path, false).ok_or_else(|| unknown(&path))?;
                Ok(views.div_ceil(int(divider)?.max(1) as usize).max(1))
            }
            Size::JsonList(name) => {
                let items = fs::read(path(name)?)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                    .and_then(|value| value.as_array().map(Vec::len));
                Ok(items.unwrap_or(1).max(1))
            }
            Size::ImagesInFolder(name) => {
                let path = path(name)?;
                let images = av_ingest::views::list_images(std::path::Path::new(&path))
                    .map_err(|_| unknown(&path))?;
                Ok(images.len().max(1))
            }
            Size::Keyframes(name) => {
                let paths = input(name)?;
                let all = self.dynamic_size(paths)?;
                let items = match &paths.data {
                    Data::List(items) => items.as_slice(),
                    _ => &[],
                };
                let frames = items
                    .iter()
                    .map(|item| self.dynamic_size(item))
                    .sum::<Result<usize, Error>>()?;
                let smart = int("selectionMethod.smartSelection.maxNbOutFrames")?.max(0) as usize;
                let regular = int("selectionMethod.regularSelection.maxNbOutFrames")?;
                let known = frames != all;
                Ok(
                    if input("selectionMethod.useSmartSelection")?.value() == true {
                        if known { frames.min(smart) } else { smart }
                    } else if regular > 0 {
                        if known {
                            frames.min(regular as usize)
                        } else {
                            regular as usize
                        }
                    } else if known {
                        frames.min(smart)
                    } else {
                        smart
                    },
                )
            }
            Size::LargestLinked(name) | Size::SumOfLinked(name) => {
                let items = match &input(name)?.data {
                    Data::List(items) => items.clone(),
                    _ => Vec::new(),
                };
                let mut sizes = Vec::new();
                for item in &items {
                    match &item.link {
                        Some(link) => sizes.push(self.linked_size(link)?),
                        // `MergeNodeSize` needs every item linked.
                        None if matches!(size, Size::SumOfLinked(_)) => {
                            return Err(Error::Value(format!("{name}: an item is not linked")));
                        }
                        None => {}
                    }
                }
                Ok(match size {
                    Size::LargestLinked(_) => sizes.into_iter().max().unwrap_or(0),
                    _ => sizes.into_iter().sum(),
                })
            }
            Size::Split360(name) => {
                let views = self.dynamic_size(input(name)?)?;
                let factor = match input("splitMode")?.value().as_str() {
                    Some("equirectangular") => {
                        int("equirectangularGroup.equirectangularNbSplits")?.max(0) as usize
                    }
                    Some("dualfisheye") => 2,
                    _ => 0,
                };
                Ok(views * factor)
            }
        }
    }

    /// Where a node's input takes its value from at the end of its links, as
    /// `Node.attribute` (upstream's `inputRootLink`).
    fn root_link(&self, node: &str, input: &str) -> Option<String> {
        let mut source = link_path(self.project.nodes().get(node)?["inputs"][input].as_str()?)?;
        loop {
            let (node, attribute) = source.split_once('.')?;
            let stored = &self.project.nodes().get(node)?["inputs"][attribute];
            match stored.as_str().and_then(link_path) {
                Some(next) => source = next,
                None => return Some(source.to_owned()),
            }
        }
    }

    /// The number of brackets of an HDR node: the user's, or what the
    /// exposures of the images of its `CameraInit` say (its `update`).
    fn brackets(&mut self, name: &str, inputs: &[Attribute<'r>]) -> i64 {
        let Some(mut root) = self.root_link(name, "input") else {
            return 0;
        };
        let user = find(inputs, "userNbBrackets").map_or(0, |a| a.value().as_i64().unwrap_or(0));
        // Upstream uses a number set by the user only when it is not valid,
        // and detects it otherwise (docs/upstream-quirks.md).
        if user != 0 {
            return user;
        }
        let type_of = |graph: &Self, node: &str| {
            let stored = &graph.project.nodes().get(node)?["nodeType"];
            graph.registry.get(stored.as_str()?)
        };
        let has = |graph: &Self, node: &str, attribute: &str| {
            type_of(graph, node).is_some_and(|t| t.inputs.iter().any(|a| a.name == attribute))
        };
        let node_of = |source: &str| source.split_once('.').map_or(source, |(n, _)| n).to_owned();
        let mut node = node_of(&root);
        if !has(self, &node, "viewpoints") && has(self, &node, "input") {
            match self.root_link(&node, "input") {
                Some(next) => root = next,
                None => return 0,
            }
            node = node_of(&root);
        }
        if !has(self, &node, "viewpoints") {
            return 0;
        }
        self.require(&node);
        let Some(Some(Ok(camera_init))) = self.done.get(&node) else {
            return 0;
        };
        let Some(Attribute {
            data: Data::List(viewpoints),
            ..
        }) = find(camera_init.inputs.iter(), "viewpoints")
        else {
            return 0;
        };
        let mut infos = Vec::new();
        for viewpoint in viewpoints {
            let value = viewpoint.value();
            let metadata: Map<String, Value> = match value["metadata"].as_str() {
                Some(text) if !text.is_empty() => serde_json::from_str(text).unwrap_or_default(),
                _ => return 0,
            };
            let Some(exposure) = hdr_exposure(&metadata) else {
                return 1;
            };
            infos.push(av_hdr::brackets::LuminanceInfo {
                view_id: value["viewId"].as_i64().unwrap_or(-1) as av_core::IndexT,
                path: value["path"].as_str().unwrap_or_default().into(),
                exposure: exposure as f32,
            });
        }
        av_hdr::brackets::estimate_groups(&infos)
            .first()
            .map_or(0, |group| group.len() as i64)
    }

    /// Upstream's `DynamicNodeSize`: the size of the linked node, a list's
    /// length, an integer's value, or 1.
    fn dynamic_size(&self, attribute: &Attribute<'r>) -> Result<usize, Error> {
        if let Some(link) = &attribute.link {
            return self.linked_size(link);
        }
        Ok(match &attribute.data {
            Data::List(items) => items.len(),
            Data::Value(value) if attribute.desc.kind == Type::IntParam => {
                value.as_u64().unwrap_or(0) as usize
            }
            _ => 1,
        })
    }

    fn linked_size(&self, link: &Link) -> Result<usize, Error> {
        let source = link.source.split_once('.').map_or("", |(node, _)| node);
        match self.done.get(source) {
            Some(Some(Ok(node))) => node.size,
            _ => None,
        }
        .ok_or_else(|| Error::Value(format!("size of {source} is not known")))
    }

    fn command(
        &self,
        node: &Node,
        mut variables: HashMap<String, String>,
    ) -> Result<String, Error> {
        let desc = node.desc;
        if desc.kind == Kind::Python || desc.command_line.is_empty() {
            return Err(Error::Unsupported(format!(
                "{} is Python code upstream",
                desc.name
            )));
        }
        let mut groups: HashMap<String, String> =
            HashMap::from([("allParams".into(), String::new())]);
        for attribute in &node.inputs {
            self.argument(node, attribute, &variables, &mut groups)?;
        }
        for attribute in &node.outputs {
            let Some(group) = attribute
                .desc
                .command_line_group
                .as_deref()
                .filter(|g| !g.is_empty())
            else {
                continue;
            };
            let text = self.value_text(attribute, true, &variables)?;
            if !text.is_empty() {
                *groups.entry(group.into()).or_default() +=
                    &format!(" --{} {text}", attribute.name);
            }
        }
        variables.extend(groups);
        let format_with = |template: &str, variables: &HashMap<String, String>| {
            format(template, |name| variables.get(name).cloned())
                .map_err(|error| Error::Value(format!("command line: {error}")))
        };
        let mut template = desc.command_line.clone();
        if HDR_NODES.contains(&desc.name.as_str()) {
            // The `processChunk` of upstream's HDR nodes: nothing to do with one
            // bracket, except merging; `--nbBrackets` only when the user set it.
            let int = |name: &str| find(node.inputs.iter(), name).map(|a| a.value());
            let brackets = int("nbBrackets");
            if brackets == Some(1.into()) && desc.name != "LdrToHdrMerge" {
                return Ok(String::new());
            }
            if int("userNbBrackets") == brackets {
                template += "{bracketsParams}";
            }
        }
        format_with(&template, &variables)
    }

    /// The command of each chunk, with its range and limits.
    fn command_lines(&self, node: &Node) -> Result<Vec<String>, Error> {
        let desc = node.desc;
        let command = node.command.clone()?;
        let size = node
            .size
            .ok_or_else(|| Error::Value("the size is not known".into()))?;
        let (block_size, full_size, blocks) = match desc.parallelization {
            Some(p) if p.block_size > 0 => (p.block_size, size, size.div_ceil(p.block_size)),
            Some(p) if p.static_nb_blocks > 0 => (1, p.static_nb_blocks, p.static_nb_blocks),
            _ => (0, size, 1),
        };
        let mut limits = String::new();
        if self.context.max_memory > 0 {
            limits += &format!(" --maxMemory={}", self.context.max_memory);
        }
        if self.context.max_cores > 0 {
            limits += &format!(" --maxCores={}", self.context.max_cores);
        }

        // Nothing to run: each chunk succeeds as it is.
        if command.is_empty() {
            return Ok(vec![String::new(); blocks]);
        }
        if !node.extra_arguments.is_empty() {
            crate::compute::split_command(&node.extra_arguments)
                .map_err(|error| Error::Value(format!("extra arguments: {error}")))?;
        }
        (0..blocks)
            .map(|iteration| {
                let mut line = command.clone();
                if desc.parallelization.is_some() && size > 1 {
                    let range = chunk_range(iteration, block_size, full_size, blocks);
                    let range = format(&desc.command_line_range, |name| range.get(name).cloned())
                        .map_err(|error| {
                        Error::Value(format!("command line range: {error}"))
                    })?;
                    line += &format!(" {range} ");
                }
                // CameraInit's own `buildCommandLine` gives it the views in a
                // file, and no limits.
                if desc.name == "CameraInit" {
                    let views = find(node.inputs.iter(), "viewpoints");
                    if matches!(views, Some(Attribute { data: Data::List(v), .. }) if !v.is_empty())
                    {
                        line += &format!(" --input \"{}/viewpoints.sfm\"", node.internal_folder);
                    }
                } else if desc.kind == Kind::AliceVision {
                    line += &limits;
                }
                // Last: after everything Meshroom gives.
                if !node.extra_arguments.is_empty() {
                    line += " ";
                    line += &node.extra_arguments;
                }
                Ok(line)
            })
            .collect()
    }

    /// Adds `--name value` for an input to its command line group.
    fn argument(
        &self,
        node: &Node,
        attribute: &Attribute,
        variables: &HashMap<String, String>,
        groups: &mut HashMap<String, String>,
    ) -> Result<(), Error> {
        if !attribute.enabled {
            return Ok(());
        }
        let group = match &attribute.desc.command_line_group_expr {
            Some(expression) => expression
                .evaluate(&mut Attributes {
                    attributes: &node.inputs,
                    outputs: &[],
                })?
                .as_str()
                .map(String::from),
            None => attribute.desc.command_line_group.clone(),
        };
        match group.filter(|g| !g.is_empty()) {
            Some(group) => {
                let text = self.value_text(attribute, true, variables)?;
                if !text.is_empty() {
                    *groups.entry(group).or_default() += &format!(" --{} {text}", attribute.name);
                }
            }
            None => {
                if let Data::Group(items) = &attribute.data {
                    for item in items {
                        self.argument(node, item, variables, groups)?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Upstream's `Range.toDict`: the variables of `commandLineRange`.
fn chunk_range(
    iteration: usize,
    block_size: usize,
    full_size: usize,
    blocks: usize,
) -> HashMap<String, String> {
    let start = iteration * block_size;
    let effective = block_size.min((full_size + 1).saturating_sub(start));
    let end = start + effective;
    [
        ("rangeIteration", iteration),
        ("rangeStart", start),
        ("rangeEnd", end),
        ("rangeLast", end.saturating_sub(1)),
        ("rangeBlockSize", block_size),
        ("rangeEffectiveBlockSize", effective),
        ("rangeFullSize", full_size),
        ("rangeBlocksCount", blocks),
    ]
    .map(|(name, value)| (name.to_string(), value.to_string()))
    .into()
}

/// `Node.attribute` of a string written as a link, `{Node.attribute}`.
pub fn link_path(value: &str) -> Option<&str> {
    let path = value.strip_prefix('{')?.strip_suffix('}')?;
    let valid = path.starts_with(|c: char| c.is_ascii_alphabetic())
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.[]".contains(c));
    valid.then_some(path)
}

/// Looks up `name`, `group.item` or `list[0]`.
pub fn find<'a, 'r: 'a>(
    attributes: impl IntoIterator<Item = &'a Attribute<'r>>,
    path: &str,
) -> Option<&'a Attribute<'r>> {
    let (head, rest) = match path.split_once('.') {
        Some((head, rest)) => (head, Some(rest)),
        None => (path, None),
    };
    let mut indices = head.split('[');
    let name = indices.next()?;
    let mut found = attributes.into_iter().find(|a| a.name == name)?;
    for index in indices {
        let index: usize = index.strip_suffix(']')?.parse().ok()?;
        match &found.data {
            Data::List(items) => found = items.get(index)?,
            _ => return None,
        }
    }
    match (rest, &found.data) {
        (None, _) => Some(found),
        (Some(rest), Data::Group(items)) => find(items, rest),
        _ => None,
    }
}

/// How a node's work is split: upstream's `NodeChunkSetup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkSetup {
    pub block_size: usize,
    pub full_size: usize,
    pub blocks: usize,
}

impl Node<'_> {
    /// Whether the work is split, so that its chunks are only known once the
    /// files the size depends on exist (upstream's `isParallelized`).
    pub fn parallelized(&self) -> bool {
        self.desc.parallelization.is_some()
    }

    /// Whether the chunks are known before computing: a node that is not split
    /// has one, a static size gives them.
    pub fn chunks_known_before(&self) -> bool {
        !self.parallelized() || matches!(self.desc.size, Some(Size::Static(_)))
    }

    /// The chunks, when the size is known (upstream's `Parallelization.getSizes`);
    /// all zero for a node that is not split, which has one chunk.
    pub fn chunk_setup(&self) -> Option<ChunkSetup> {
        let setup = |block_size, full_size, blocks| ChunkSetup {
            block_size,
            full_size,
            blocks,
        };
        match self.desc.parallelization {
            None => Some(setup(0, 0, 0)),
            Some(p) if p.block_size > 0 => {
                let size = self.size?;
                Some(setup(p.block_size, size, size.div_ceil(p.block_size)))
            }
            Some(p) if p.static_nb_blocks > 0 => {
                Some(setup(1, p.static_nb_blocks, p.static_nb_blocks))
            }
            Some(_) => None,
        }
    }
}

impl Attribute<'_> {
    /// The value, a list's or group's gathered from its parts.
    pub fn value(&self) -> Value {
        match &self.data {
            Data::Value(value) => value.clone(),
            Data::List(items) => items.iter().map(Attribute::value).collect(),
            Data::Group(items) => Value::Object(
                items
                    .iter()
                    .map(|i| (i.name.clone(), i.value()))
                    .collect::<Map<_, _>>(),
            ),
        }
    }

    /// What a project file stores for an output: none for one that the
    /// computation writes, and for an input.
    pub fn serialized_output(&self) -> Option<&Value> {
        let output = self.output.as_ref()?;
        let expandable = self.desc.kind == Type::ListAttribute || self.desc.kind.is_group();
        (output.dynamic.is_none() || expandable).then_some(&output.serialized)
    }

    /// The template the node type gives an output now, for a value with `{}`
    /// in it.
    pub fn fresh_template(&self) -> Option<&Value> {
        self.output.as_ref()?.fresh.as_ref()
    }

    fn invalidates(&self) -> bool {
        self.output.is_none() && self.desc.invalidate
    }
}

/// The scope of a node's expressions.
struct Attributes<'a, 'r> {
    attributes: &'a [Attribute<'r>],
    /// The outputs before the one being evaluated, which it may refer to.
    outputs: &'a [Attribute<'r>],
}

impl<'a, 'r> Attributes<'a, 'r> {
    fn find(&self, name: &str) -> Option<&'a Attribute<'r>> {
        find(self.attributes.iter().chain(self.outputs), name)
    }
}

impl Scope for Attributes<'_, '_> {
    fn value(&mut self, name: &str) -> Result<Value, expr::Error> {
        self.find(name)
            .map(Attribute::value)
            .ok_or_else(|| expr::Error::Value(format!("no attribute {name}")))
    }

    fn enabled(&mut self, name: &str) -> Result<bool, expr::Error> {
        let attribute = self
            .find(name)
            .ok_or_else(|| expr::Error::Value(format!("no attribute {name}")))?;
        let desc = attribute.desc;
        match &desc.enabled_expr {
            Some(condition) => Ok(expr::truthy(&condition.evaluate(self)?)),
            None => Ok(desc.enabled),
        }
    }
}

/// Evaluates `enabled` for attributes and everything inside them. `root` holds
/// the node's inputs when `attributes` is a part of them.
fn enable(attributes: &mut [Attribute], root: &[Attribute]) -> Result<(), Error> {
    let snapshot;
    let root = if root.is_empty() {
        snapshot = attributes.to_vec();
        &snapshot[..]
    } else {
        root
    };
    for attribute in attributes {
        if let Some(condition) = &attribute.desc.enabled_expr {
            let value = condition.evaluate(&mut Attributes {
                attributes: root,
                outputs: &[],
            })?;
            attribute.enabled = expr::truthy(&value);
        }
        // A linked list or group keeps the flags of its source.
        if attribute.link.is_none()
            && let Data::List(items) | Data::Group(items) = &mut attribute.data
        {
            enable(items, root)?;
        }
    }
    Ok(())
}

/// Upstream's `Attribute.uid`.
fn uid(attribute: &Attribute) -> Result<String, Error> {
    let hashes =
        |items: Vec<String>| python::hash(&python::list(items.iter().map(|h| python::repr_str(h))));
    if let Some(output) = &attribute.output {
        return Ok(match &output.dynamic {
            Some(node) => python::hash(&format!(
                "({}, {})",
                python::repr_str(&attribute.name),
                python::repr_str(node)
            )),
            None => python::hash(output.invalidation.trim_end_matches('/')),
        });
    }
    // A list follows its link to the items; anything else takes the source's id.
    if let Data::List(items) = &attribute.data {
        let items = items.iter().filter(|i| i.invalidates());
        return Ok(hashes(items.map(uid).collect::<Result<_, _>>()?));
    }
    if let Some(link) = &attribute.link {
        return Ok(link.uid.clone());
    }
    if attribute.desc.keyable {
        let pairs = attribute.value();
        let mut pairs: Vec<_> = pairs.as_object().into_iter().flatten().collect();
        // By number, and written as one.
        pairs.sort_by_key(|(key, _)| key.parse::<i64>().unwrap_or_default());
        let pairs = pairs
            .iter()
            .flat_map(|(key, value)| [key.to_string(), python::repr(value)]);
        return Ok(python::hash(&python::list(pairs)));
    }
    Ok(match &attribute.data {
        Data::Group(items) => {
            let items = items.iter().filter(|i| i.enabled && i.invalidates());
            hashes(items.map(uid).collect::<Result<_, _>>()?)
        }
        Data::Value(Value::Array(choices)) => {
            let mut choices: Vec<String> = choices.iter().map(python::str).collect();
            choices.sort();
            hashes(choices.iter().map(|c| python::hash(c)).collect())
        }
        Data::Value(value) => python::hash(&python::str(value)),
        Data::List(_) => unreachable!("handled above"),
    })
}

/// Upstream's `BaseNode._computeUid`.
fn node_uid<'a, 'r: 'a>(
    desc: &NodeType,
    attributes: impl Iterator<Item = &'a Attribute<'r>>,
) -> Result<String, Error> {
    let mut parts = Vec::new();
    for attribute in attributes.filter(|a| a.invalidates() && a.enabled) {
        let dynamic = attribute.link.as_ref().is_some_and(|l| l.dynamic);
        let ignored = match &attribute.data {
            Data::List(items) => attribute.desc.uid_ignore_value_if_empty && items.is_empty(),
            Data::Value(value) => {
                value
                    == attribute
                        .desc
                        .uid_ignore_value
                        .as_ref()
                        .unwrap_or(&Value::Null)
            }
            Data::Group(_) => false,
        };
        if !dynamic && !attribute.desc.keyable && ignored {
            continue;
        }
        parts.push((attribute.name.clone(), uid(attribute)?));
    }
    parts.sort();
    let parts = parts
        .iter()
        .map(|(name, uid)| format!("({}, {})", python::repr_str(name), python::repr_str(uid)))
        .chain([python::repr_str(&desc.name)]);
    Ok(python::hash(&python::list(parts)))
}

/// The value a parameter has when neither the project nor its description
/// gives one.
pub(crate) fn empty_value(kind: Type) -> Value {
    match kind {
        Type::BoolParam => false.into(),
        Type::IntParam => 0.into(),
        Type::FloatParam => 0.0.into(),
        Type::File | Type::StringParam | Type::ColorParam => "".into(),
        _ => Value::Null,
    }
}

/// Upstream's `validateValue`: what a stored value becomes, which its hash and
/// its text on a command line depend on.
pub(crate) fn coerce(desc: &desc::Attribute, value: Value) -> Result<Value, Error> {
    let wrong = || {
        Error::Value(format!(
            "{}: {value} does not fit a {:?}",
            desc.name, desc.kind
        ))
    };
    if value.is_null() {
        return Ok(value);
    }
    let boolean = |v: &Value| match v {
        Value::String(s) => match s.to_lowercase().as_str() {
            "y" | "yes" | "t" | "true" | "on" | "1" => Some(true),
            "n" | "no" | "f" | "false" | "off" | "0" => Some(false),
            _ => None,
        },
        v => Some(expr::truthy(v)),
    };
    let integer = |v: &Value| match v {
        Value::Bool(b) => Some(Value::from(i64::from(*b))),
        Value::Number(n) if n.is_i64() || n.is_u64() => Some(v.clone()),
        Value::Number(n) => n.as_f64().map(|f| Value::from(f.trunc() as i64)),
        Value::String(s) => s.trim().parse::<i64>().ok().map(Value::from),
        _ => None,
    };
    let float = |v: &Value| match v {
        Value::String(s) if python::non_finite(s).is_some() => Some(v.clone()),
        Value::Bool(b) => Some(Value::from(f64::from(u8::from(*b)))),
        Value::Number(n) => n.as_f64().map(Value::from),
        Value::String(s) => s.trim().parse::<f64>().ok().map(Value::from),
        _ => None,
    };
    match desc.kind {
        Type::BoolParam => boolean(&value).map(Value::from).ok_or_else(wrong),
        Type::IntParam => integer(&value).ok_or_else(wrong),
        Type::FloatParam => float(&value).ok_or_else(wrong),
        Type::File => value
            .as_str()
            .map(|path| normal_path(path).into())
            .ok_or_else(wrong),
        Type::StringParam | Type::ColorParam => {
            value.is_string().then(|| value.clone()).ok_or_else(wrong)
        }
        Type::ChoiceParam => {
            // Choices take the type of the first possible one.
            let example = desc.values.first().or(desc.value.as_ref());
            let example = match example {
                Some(Value::Array(items)) => items.first(),
                other => other,
            };
            let conform = |v: &Value| match example {
                Some(Value::Bool(_)) => boolean(v).map(Value::from),
                Some(Value::Number(n)) if n.is_i64() => integer(v),
                Some(Value::Number(_)) => float(v),
                _ => Some(Value::from(python::str(v))),
            };
            let value = value.get("__ChoiceParam_value__").unwrap_or(&value);
            if desc.exclusive {
                return conform(value).ok_or_else(wrong);
            }
            let items: Vec<Value> = match value {
                Value::String(s) => s.split(',').map(Value::from).collect(),
                Value::Array(items) => items.clone(),
                _ => return Err(wrong()),
            };
            items.iter().map(|v| conform(v).ok_or_else(wrong)).collect()
        }
        _ => Ok(value),
    }
}

/// Python's `os.path.normpath` with forward slashes; "" stays.
fn normal_path(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let path = path.replace('\\', "/");
    let root = match path.len() - path.trim_start_matches('/').len() {
        0 => "",
        2 => "//",
        _ => "/",
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if !root.is_empty() => {}
            part => parts.push(part),
        }
    }
    let joined = format!("{root}{}", parts.join("/"));
    if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

/// The node types whose number of brackets is detected.
const HDR_NODES: [&str; 3] = ["LdrToHdrCalibration", "LdrToHdrMerge", "LdrToHdrSampling"];

/// Upstream's `findMetadata`: the first of `keys` in an image's metadata, its
/// case and spaces aside, or after a `group:` or `group/` prefix.
fn find_metadata<'a>(metadata: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|key| {
        let lower = key.to_lowercase();
        metadata.get(*key).or_else(|| {
            metadata.iter().find_map(|(name, value)| {
                let name = name.to_lowercase().replace(' ', "");
                let short = name.rsplit(':').next().unwrap_or_default();
                let short = short.rsplit('/').next().unwrap_or_default();
                (name == lower || short == lower).then_some(value)
            })
        })
    })
}

/// The exposure of an image for the HDR nodes' bracket detection, from its
/// metadata; none when it gives neither an f-number nor a shutter speed.
fn hdr_exposure(metadata: &Map<String, Value>) -> Option<f64> {
    let number = |value: &Value| match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    };
    let find = |keys: &[&str]| find_metadata(metadata, keys).map(|v| number(v).unwrap_or(-1.0));
    // Upstream fails on an aperture: it halves the text (docs/upstream-quirks.md).
    let fnumber = find(&["FNumber"])
        .or_else(|| {
            find(&["Exif:ApertureValue", "ApertureValue", "Aperture"]).map(|a| 2f64.powf(a / 2.0))
        })
        .unwrap_or(-1.0);
    let shutter = find(&[
        "ExposureTime",
        "Exif:ShutterSpeedValue",
        "ShutterSpeedValue",
        "ShutterSpeed",
    ])
    .unwrap_or(-1.0);
    let iso = find(&[
        "Exif:PhotographicSensitivity",
        "PhotographicSensitivity",
        "Photographic Sensitivity",
        "ISO",
    ])
    .unwrap_or(-1.0);
    if fnumber == 0.0 && shutter == 0.0 {
        return None;
    }
    let setting = av_sfmdata::ExposureSetting {
        shutter,
        f_number: fnumber,
        iso,
    };
    Some(setting.exposure(100.0, 1.0))
}

/// The views of an SfMData file, or those with a pose and an intrinsic (upstream's
/// `isPoseAndIntrinsicDefined`); at least 1, like upstream's node sizes.
fn count_views(path: &str, reconstructed: bool) -> Option<usize> {
    let data = av_sfmdata::load(std::path::Path::new(path)).ok()?;
    let count = if reconstructed {
        data.views
            .values()
            .filter(|view| {
                let (Some(pose), Some(intrinsic)) = (view.pose, view.intrinsic) else {
                    return false;
                };
                let rig = match view.rig {
                    Some(member) if !view.independent_pose => data
                        .rigs
                        .get(&member.rig)
                        .and_then(|rig| rig.sub_poses.get(member.sub_pose as usize))
                        .is_some_and(|sub| sub.status != av_sfmdata::SubPoseStatus::Uninitialized),
                    _ => true,
                };
                data.intrinsics.contains_key(&intrinsic) && data.poses.contains_key(&pose) && rig
            })
            .count()
    } else {
        data.views.len()
    };
    Some(count.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        for (path, expected) in [
            ("", ""),
            ("a//b/./c/", "a/b/c"),
            ("/a/../../b", "/b"),
            ("../a/..", ".."),
            ("//a", "//a"),
            ("a/..", "."),
            ("${X}/y", "${X}/y"),
        ] {
            assert_eq!(normal_path(path), expected, "{path}");
        }
    }

    // `Range.toDict` of upstream, for 45 pieces in blocks of 20, and 40 in one.
    #[test]
    fn chunk_ranges() {
        let names = [
            "Iteration",
            "Start",
            "End",
            "Last",
            "BlockSize",
            "EffectiveBlockSize",
            "FullSize",
            "BlocksCount",
        ];
        for (range, expected) in [
            (chunk_range(2, 20, 45, 3), [2, 40, 46, 45, 20, 6, 45, 3]),
            (chunk_range(0, 40, 40, 1), [0, 0, 40, 39, 40, 40, 40, 1]),
        ] {
            for (name, value) in names.iter().zip(expected) {
                assert_eq!(range[&format!("range{name}")], value.to_string(), "{name}");
            }
        }
    }

    #[test]
    fn links() {
        assert_eq!(
            link_path("{CameraInit_1.output}"),
            Some("CameraInit_1.output")
        );
        assert_eq!(link_path("{\"a\": 1}"), None);
        assert_eq!(link_path("{_x}"), None);
    }
}
