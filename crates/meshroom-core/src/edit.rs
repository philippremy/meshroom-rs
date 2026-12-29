//! Changing a project as Meshroom's interface does, and saving it as Meshroom
//! saves it.
//!
//! Each change is one of upstream's `UIGraph` operations, with its side
//! effects: linking a value to a list adds an item for it, and unlinking an
//! item takes it away; a value unlinked gets back the one it had before it was
//! linked. `baseline/meshroom_edits.py` records what upstream saves after such
//! changes, and the tests compare.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::{
    desc::{self, NodeType, Registry, Type, internal_inputs},
    evaluate::{self, Context, Node, coerce, empty_value, link_path},
    expr::{self, Expr, Scope},
    project::Project,
    python,
};

mod clipboard;
mod layout;

pub use layout::Places;

/// The Meshroom release whose files are written: the one the port follows, and is called after
/// (`Cargo.toml`, with a `-`).
pub const RELEASE_VERSION: &str = "2026.1.0+develop";
/// The version of the file format written.
pub const FILE_VERSION: &str = "2.2";

/// The key of a node's extra arguments in a project file: a port addition, beside the
/// node's sections, where upstream reads past it and drops it when it saves.
pub const EXTRA_ARGUMENTS: &str = "extraArguments";

/// Upstream's layout of new and duplicated nodes, in points.
const NODE_HEIGHT: i64 = 120;
const GRID_SPACING: i64 = 40;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("no node {0}")]
    NoNode(String),
    #[error("no node type {0}")]
    NoType(String),
    #[error("{0} has no attribute {1}")]
    NoAttribute(String, String),
    #[error("{0}: {1}")]
    Value(String, String),
    #[error("there are no nodes in the clipboard")]
    NoNodesInText,
    #[error("the nodes would depend on themselves")]
    Cycle,
}

/// A step along an attribute's path, such as `viewpoints[0].path`.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Name(String),
    Index(usize),
}

fn steps(path: &str) -> Vec<Step> {
    let mut out = Vec::new();
    for part in path.split('.') {
        let (name, mut rest) = part.split_once('[').map_or((part, ""), |(n, r)| (n, r));
        if !name.is_empty() {
            out.push(Step::Name(name.into()));
        }
        while let Some((index, after)) = rest.split_once(']') {
            if let Ok(index) = index.parse() {
                out.push(Step::Index(index));
            }
            rest = after.strip_prefix('[').unwrap_or(after);
        }
    }
    out
}

fn path_text(steps: &[Step]) -> String {
    let mut out = String::new();
    for step in steps {
        match step {
            Step::Name(name) if out.is_empty() => out.push_str(name),
            Step::Name(name) => {
                out.push('.');
                out.push_str(name);
            }
            Step::Index(index) => out.push_str(&format!("[{index}]")),
        }
    }
    out
}

/// The description of the attribute at a path, among a node type's inputs,
/// outputs and internal inputs.
fn attribute_desc<'r>(node_type: &'r NodeType, path: &[Step]) -> Option<&'r desc::Attribute> {
    let (Step::Name(root), rest) = path.split_first()? else {
        return None;
    };
    let mut found = node_type
        .inputs
        .iter()
        .chain(&node_type.outputs)
        .chain(internal_inputs())
        .find(|a| &a.name == root)?;
    for step in rest {
        found = match step {
            Step::Index(_) => found.element_desc.as_deref()?,
            Step::Name(name) => found.items.iter().find(|a| &a.name == name)?,
        };
    }
    Some(found)
}

fn is_internal(root: &str) -> bool {
    internal_inputs().iter().any(|a| a.name == root)
}

/// What an attribute holds before anything is set, as a project file has it.
pub fn default_value(desc: &desc::Attribute) -> Value {
    if desc.keyable {
        return Value::Object(Map::new());
    }
    match desc.kind {
        Type::ListAttribute => Value::Array(Vec::new()),
        kind if kind.is_group() => Value::Object(
            desc.items
                .iter()
                .map(|item| (item.name.clone(), default_value(item)))
                .collect(),
        ),
        Type::Flow => Value::Null,
        _ => {
            let value = desc.value.clone().unwrap_or_else(|| empty_value(desc.kind));
            coerce(desc, value.clone()).unwrap_or(value)
        }
    }
}

/// A value as upstream stores it once set: converted to the attribute's type,
/// with what a group or a list's items leave out at its default.
fn complete(desc: &desc::Attribute, value: Option<Value>) -> Result<Value, Error> {
    if let Some(text) = value.as_ref().and_then(Value::as_str)
        && link_path(text).is_some()
    {
        return Ok(value.expect("a link"));
    }
    let wrong = |error: evaluate::Error| Error::Value(desc.name.clone(), error.to_string());
    match (desc.kind, value) {
        (_, None) | (_, Some(Value::Null)) => Ok(default_value(desc)),
        _ if desc.keyable => Ok(value_or_default(desc, None)),
        (kind, Some(Value::Object(mut given))) if kind.is_group() => desc
            .items
            .iter()
            .map(|item| Ok((item.name.clone(), complete(item, given.remove(&item.name))?)))
            .collect::<Result<Map<_, _>, _>>()
            .map(Value::Object),
        (Type::ListAttribute, Some(Value::Array(items))) => {
            let element = desc.element_desc.as_deref();
            items
                .into_iter()
                .map(|item| match element {
                    Some(element) => complete(element, Some(item)),
                    None => Ok(item),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array)
        }
        (_, Some(value)) => coerce(desc, value).map_err(wrong),
    }
}

fn value_or_default(desc: &desc::Attribute, value: Option<Value>) -> Value {
    value.unwrap_or_else(|| default_value(desc))
}

/// Every link in a value: (path from the value, `Node.attribute`).
fn links_in(value: &Value, at: &mut Vec<Step>, out: &mut Vec<(Vec<Step>, String)>) {
    match value {
        Value::String(text) => {
            if let Some(source) = link_path(text) {
                out.push((at.clone(), source.into()));
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                at.push(Step::Index(i));
                links_in(item, at, out);
                at.pop();
            }
        }
        Value::Object(items) => {
            for (name, item) in items {
                at.push(Step::Name(name.clone()));
                links_in(item, at, out);
                at.pop();
            }
        }
        _ => {}
    }
}

/// A list as Python writes it, such as `['a', 'b']`.
fn python_list(text: &str) -> Option<Value> {
    struct Nothing;
    impl Scope for Nothing {
        fn value(&mut self, name: &str) -> Result<Value, expr::Error> {
            Err(expr::Error::Value(name.into()))
        }
        fn enabled(&mut self, name: &str) -> Result<bool, expr::Error> {
            Err(expr::Error::Value(name.into()))
        }
    }
    Expr::parse(text).ok()?.evaluate(&mut Nothing).ok()
}

fn source_node(source: &str) -> &str {
    source.split_once('.').map_or(source, |(node, _)| node)
}

/// What the interface's undo stack names a change after.
pub fn node_type_of(name: &str) -> &str {
    name.rsplit_once('_')
        .filter(|(_, n)| n.parse::<u32>().is_ok())
        .map_or(name, |(t, _)| t)
}

impl Project {
    fn graph_mut(&mut self) -> &mut Map<String, Value> {
        self.root["graph"]
            .as_object_mut()
            .expect("checked when parsing")
    }

    fn node_type<'r>(&self, registry: &'r Registry, node: &str) -> Result<&'r NodeType, Error> {
        let stored = self
            .nodes()
            .get(node)
            .ok_or_else(|| Error::NoNode(node.into()))?;
        let name = stored["nodeType"].as_str().unwrap_or_default();
        registry.get(name).ok_or_else(|| Error::NoType(name.into()))
    }

    /// The description of an attribute of a node, input, output or internal.
    pub fn attribute_desc<'r>(
        &self,
        registry: &'r Registry,
        node: &str,
        path: &str,
    ) -> Result<&'r desc::Attribute, Error> {
        let node_type = self.node_type(registry, node)?;
        attribute_desc(node_type, &steps(path))
            .ok_or_else(|| Error::NoAttribute(node.into(), path.into()))
    }

    /// The stored value at a path of a node's inputs, which may be a link.
    pub fn stored(&self, node: &str, path: &str) -> Option<&Value> {
        let steps = steps(path);
        let Some(Step::Name(root)) = steps.first() else {
            return None;
        };
        let section = if is_internal(root) {
            "internalInputs"
        } else {
            "inputs"
        };
        let mut value = self.nodes().get(node)?.get(section)?;
        for step in &steps {
            value = match step {
                Step::Name(name) => value.get(name)?,
                Step::Index(index) => value.get(index)?,
            };
        }
        Some(value)
    }

    /// Where the value at a path is stored. A value left out of the file is the default: the last
    /// one is for the caller to fill in, a group on the way is made here.
    fn slot(
        &mut self,
        registry: &Registry,
        node: &str,
        steps: &[Step],
    ) -> Result<&mut Value, Error> {
        let missing = || Error::NoAttribute(node.into(), path_text(steps));
        let node_type = self.node_type(registry, node)?;
        let Some(Step::Name(root)) = steps.first() else {
            return Err(missing());
        };
        let section = if is_internal(root) {
            "internalInputs"
        } else {
            "inputs"
        };
        let stored = self
            .graph_mut()
            .get_mut(node)
            .ok_or_else(|| Error::NoNode(node.into()))?;
        if !stored.get(section).is_some_and(Value::is_object) {
            stored[section] = Value::Object(Map::new());
        }
        let mut value = &mut stored[section];
        for (i, step) in steps.iter().enumerate() {
            value = match step {
                Step::Name(name) => {
                    let map = value.as_object_mut().ok_or_else(missing)?;
                    let mut default = Value::Null;
                    if i + 1 < steps.len() && !map.contains_key(name) {
                        let desc = attribute_desc(node_type, &steps[..=i]);
                        default = default_value(desc.ok_or_else(missing)?);
                    }
                    map.entry(name.clone()).or_insert(default)
                }
                Step::Index(index) => value.get_mut(*index).ok_or_else(missing)?,
            };
        }
        Ok(value)
    }

    /// Sets an input, as upstream's `SetAttributeCommand`.
    pub fn set(
        &mut self,
        registry: &Registry,
        node: &str,
        path: &str,
        value: Value,
    ) -> Result<(), Error> {
        let desc = self.attribute_desc(registry, node, path)?;
        let value = complete(desc, Some(value))?;
        let before = self.current(registry, node, path);
        *self.slot(registry, node, &steps(path))? = value;
        self.held.remove(&(node.into(), path.into()));
        self.changed(registry, node, path, before)
    }

    /// Sets an input to a value given as text, on a command line: a list or a group as JSON or as
    /// Python writes a list.
    pub fn set_text(
        &mut self,
        registry: &Registry,
        node: &str,
        path: &str,
        text: &str,
    ) -> Result<(), Error> {
        let desc = self.attribute_desc(registry, node, path)?;
        let value = match desc.kind {
            _ if link_path(text).is_some() => text.into(),
            kind if kind == Type::ListAttribute || kind.is_group() => python::parse_json(text)
                .ok()
                .or_else(|| python_list(text))
                .filter(|v| v.is_array() || v.is_object())
                .ok_or_else(|| Error::Value(path.into(), format!("not a list or group: {text}")))?,
            _ => text.into(),
        };
        self.set(registry, node, path, value)
    }

    /// The node that an expression means, as upstream's `findNode`: the one of that name, else the
    /// only one whose name starts with what it, a regular expression, matches.
    pub fn find_node(&self, expression: &str) -> Result<String, Error> {
        if self.nodes().contains_key(expression) {
            return Ok(expression.into());
        }
        let wrong = |what: String| Error::Value(expression.into(), what);
        let pattern = regex::Regex::new(&format!("^(?:{expression})"))
            .map_err(|_| wrong("not a node's name".into()))?;
        let names = self.nodes().keys();
        let found: Vec<&str> = names
            .map(String::as_str)
            .filter(|n| pattern.is_match(n))
            .collect();
        match found[..] {
            [] => Err(Error::NoNode(expression.into())),
            [one] => Ok(one.into()),
            _ => Err(wrong(format!("may be any of {}", found.join(", ")))),
        }
    }

    /// Sets an input back to its default, and unlinks it.
    pub fn reset(&mut self, registry: &Registry, node: &str, path: &str) -> Result<(), Error> {
        let desc = self.attribute_desc(registry, node, path)?;
        let before = self.current(registry, node, path);
        *self.slot(registry, node, &steps(path))? = default_value(desc);
        self.held.remove(&(node.into(), path.into()));
        self.changed(registry, node, path, before)
    }

    /// The value of an input as it is set: stored, else its default.
    fn current(&self, registry: &Registry, node: &str, path: &str) -> Option<Value> {
        let desc = self.attribute_desc(registry, node, path).ok()?;
        Some(value_or_default(desc, self.stored(node, path).cloned()))
    }

    /// What upstream's node types do when one of their values changes (their
    /// `on<Attribute>Changed`), once it has: a value set to what it was
    /// changes nothing.
    fn changed(
        &mut self,
        registry: &Registry,
        node: &str,
        path: &str,
        before: Option<Value>,
    ) -> Result<(), Error> {
        if before == self.current(registry, node, path) {
            return Ok(());
        }
        let node_type = self.node_type(registry, node)?.name.clone();
        let on = |project: &Project, name: &str| {
            project
                .current(registry, node, name)
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        };
        match (node_type.as_str(), path) {
            // Local bundle adjustment and temporal constraints exclude each other.
            ("SfMExpanding", "useTemporalConstraint") if on(self, path) => {
                self.set(registry, node, "useLocalBA", false.into())
            }
            ("SfMExpanding", "useLocalBA") if on(self, path) => {
                self.set(registry, node, "useTemporalConstraint", false.into())
            }
            // A shot that is not cropped has the lens grid's sensor.
            (
                "InputCalibration",
                "shotIsCropped"
                | "lensGridSensorWidth"
                | "lensGridSensorHeight"
                | "shotSensorWidth"
                | "shotSensorHeight",
            ) if !on(self, "shotIsCropped") => {
                for (shot, grid) in [
                    ("shotSensorWidth", "lensGridSensorWidth"),
                    ("shotSensorHeight", "lensGridSensorHeight"),
                ] {
                    // A link is followed by upstream; its value is not known here.
                    if let Some(value) = self.current(registry, node, grid).filter(Value::is_number)
                    {
                        self.set(registry, node, shot, value)?;
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Adds an item at the end of a list, with what `value` gives of it.
    pub fn append(
        &mut self,
        registry: &Registry,
        node: &str,
        path: &str,
        value: Option<Value>,
    ) -> Result<(), Error> {
        let desc = self.attribute_desc(registry, node, path)?;
        let element = desc
            .element_desc
            .as_deref()
            .ok_or_else(|| Error::Value(path.into(), "not a list".into()))?;
        let item = complete(element, value)?;
        let slot = self.slot(registry, node, &steps(path))?;
        if !slot.is_array() {
            *slot = Value::Array(Vec::new());
        }
        slot.as_array_mut().expect("a list").push(item);
        Ok(())
    }

    /// Takes an item, `list[i]`, out of its list.
    pub fn remove_item(
        &mut self,
        registry: &Registry,
        node: &str,
        path: &str,
    ) -> Result<(), Error> {
        let steps = steps(path);
        let Some((Step::Index(index), list)) = steps.split_last() else {
            return Err(Error::Value(path.into(), "not an item of a list".into()));
        };
        let items = self
            .slot(registry, node, list)?
            .as_array_mut()
            .ok_or_else(|| Error::Value(path.into(), "not an item of a list".into()))?;
        if *index >= items.len() {
            return Err(Error::NoAttribute(node.into(), path.into()));
        }
        items.remove(*index);
        Ok(())
    }

    /// Links an input to `source`, `Node.attribute`, as upstream's
    /// `UIGraph.addEdge`: from a list, to its first item; to a list from what
    /// is not one, to a new item of it.
    pub fn connect(
        &mut self,
        registry: &Registry,
        source: &str,
        node: &str,
        path: &str,
    ) -> Result<(), Error> {
        let (from_node, from_path) = source
            .split_once('.')
            .ok_or_else(|| Error::NoAttribute(source.into(), String::new()))?;
        let from = self.attribute_desc(registry, from_node, from_path)?;
        let to = self.attribute_desc(registry, node, path)?;
        let from_list = from.kind == Type::ListAttribute;
        let to_list = to.kind == Type::ListAttribute;
        let mut source = source.to_owned();
        let mut path = path.to_owned();
        if from_list && !to_list {
            source.push_str("[0]");
        } else if to_list && !from_list {
            self.append(registry, node, &path, None)?;
            let count = self
                .stored(node, &path)
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            path = format!("{path}[{}]", count - 1);
        }
        let key = (node.to_owned(), path.clone());
        let slot = self.slot(registry, node, &steps(&path))?;
        let current = std::mem::replace(slot, Value::from(format!("{{{source}}}")));
        let linked = current.as_str().and_then(link_path).is_some();
        // A link in place of another keeps the value from before the first.
        if !linked {
            self.held.insert(key, current);
        }
        Ok(())
    }

    /// Unlinks an input, as upstream's `UIGraph.removeEdge`: an item of a list
    /// goes with its link, and anything else gets back its value from before.
    pub fn disconnect(&mut self, registry: &Registry, node: &str, path: &str) -> Result<(), Error> {
        let all = steps(path);
        if matches!(all.last(), Some(Step::Index(_))) {
            return self.remove_item(registry, node, path);
        }
        let desc = self.attribute_desc(registry, node, path)?;
        let before = self
            .held
            .remove(&(node.into(), path.into()))
            .unwrap_or_else(|| default_value(desc));
        *self.slot(registry, node, &all)? = before;
        Ok(())
    }

    /// The links of other nodes' inputs to a node: (node, path).
    fn links_to(&self, name: &str) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for (other, stored) in self.nodes() {
            for section in ["inputs", "internalInputs"] {
                let mut links = Vec::new();
                links_in(&stored[section], &mut Vec::new(), &mut links);
                for (path, source) in links {
                    if source_node(&source) == name {
                        found.push((other.clone(), path_text(&path)));
                    }
                }
            }
        }
        found
    }

    /// Takes a node out, unlinking what was linked to it, as upstream's
    /// `Graph.removeNode`.
    pub fn remove_node(&mut self, registry: &Registry, name: &str) -> Result<(), Error> {
        if !self.nodes().contains_key(name) {
            return Err(Error::NoNode(name.into()));
        }
        let mut links = self.links_to(name);
        // Items of a list from the last, so that the others keep their place.
        links.sort_by_key(|(node, path)| {
            let index = match steps(path).last() {
                Some(Step::Index(i)) => *i,
                _ => 0,
            };
            (node.clone(), std::cmp::Reverse(index))
        });
        for (node, path) in links {
            if node != name {
                self.disconnect(registry, &node, &path)?;
            }
        }
        self.graph_mut().shift_remove(name);
        self.held.retain(|(node, _), _| node != name);
        Ok(())
    }

    /// Takes nodes out, with those that depend on them.
    pub fn remove_nodes_from(&mut self, registry: &Registry, names: &[&str]) -> Result<(), Error> {
        let mut all = self.descendants(names);
        all.reverse();
        for name in all {
            self.remove_node(registry, &name)?;
        }
        Ok(())
    }

    /// The nodes given and all that depend on them, each once, in the order
    /// found going down the links from each.
    pub fn descendants(&self, names: &[&str]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut next: Vec<String> = names.iter().rev().map(|n| (*n).to_owned()).collect();
        while let Some(name) = next.pop() {
            if out.contains(&name) || !self.nodes().contains_key(&name) {
                continue;
            }
            let mut users: Vec<String> = Vec::new();
            for (other, _) in self.links_to(&name) {
                if !users.contains(&other) {
                    users.push(other);
                }
            }
            out.push(name);
            next.extend(users.into_iter().rev());
        }
        out
    }

    /// Moves a node.
    pub fn move_node(&mut self, name: &str, position: [i64; 2]) -> Result<(), Error> {
        let stored = self
            .graph_mut()
            .get_mut(name)
            .ok_or_else(|| Error::NoNode(name.into()))?;
        stored["position"] = json!(position);
        Ok(())
    }

    /// The words added to the end of a node's command lines, as typed.
    pub fn extra_arguments(&self, name: &str) -> &str {
        self.nodes()
            .get(name)
            .and_then(|n| n[EXTRA_ARGUMENTS].as_str())
            .unwrap_or_default()
    }

    /// Sets them; empty takes them away.
    pub fn set_extra_arguments(&mut self, name: &str, text: &str) -> Result<(), Error> {
        let stored = self
            .graph_mut()
            .get_mut(name)
            .and_then(Value::as_object_mut)
            .ok_or_else(|| Error::NoNode(name.into()))?;
        match text.trim() {
            "" => stored.remove(EXTRA_ARGUMENTS),
            text => stored.insert(EXTRA_ARGUMENTS.into(), text.into()),
        };
        Ok(())
    }

    pub fn position(&self, name: &str) -> [i64; 2] {
        let stored = &self.nodes()[name]["position"];
        let axis = |i: usize| {
            stored[i]
                .as_i64()
                .or_else(|| stored[i].as_f64().map(|v| v as i64))
                .unwrap_or(0)
        };
        [axis(0), axis(1)]
    }

    /// The first `Type_N` not taken, as upstream names nodes.
    fn unique_name(&self, base: &str) -> String {
        (1..)
            .map(|i| format!("{base}_{i}"))
            .find(|name| !self.nodes().contains_key(name))
            .expect("a free name")
    }

    /// Adds a node of a type with its default values, as upstream's
    /// `Graph.addNewNode`, and returns its name.
    pub fn add_node(&mut self, node_type: &NodeType, position: [i64; 2]) -> String {
        let name = self.unique_name(&node_type.name);
        let inputs: Map<String, Value> = node_type
            .inputs
            .iter()
            .map(|a| (a.name.clone(), default_value(a)))
            .filter(|(_, v)| !v.is_null())
            .collect();
        let internal: Map<String, Value> = internal_inputs()
            .iter()
            .filter(|a| a.name != "flowInputs")
            .map(|a| (a.name.clone(), default_value(a)))
            .collect();
        let stored = json!({
            "nodeType": node_type.name,
            "version": node_type.version,
            "position": position,
            "inputs": inputs,
            "internalInputs": internal,
        });
        self.graph_mut().insert(name.clone(), stored);
        name
    }

    /// Copies nodes, as upstream's `UIGraph.duplicateNodes`: links between
    /// the nodes copied go between the copies, others stay as they are, and
    /// the copies go below the nodes copied. Returns the copies' names.
    pub fn duplicate(
        &mut self,
        registry: &Registry,
        context: &Context,
        names: &[&str],
    ) -> Result<Vec<String>, Error> {
        let evaluation = evaluate::evaluate(self, registry, context);
        let evaluated: HashMap<&str, &Node> = evaluation
            .iter()
            .filter_map(|(name, node)| Some((name.as_str(), node.as_ref().ok()?)))
            .collect();
        let mut copies = Vec::new();
        let mut renamed = HashMap::new();
        for &name in names {
            if !self.nodes().contains_key(name) {
                return Err(Error::NoNode(name.into()));
            }
            let mut stored = self.node_dict(name, evaluated.get(name).copied());
            if let Some(map) = stored.as_object_mut() {
                map.remove("uid");
            }
            let base = stored["nodeType"].as_str().unwrap_or("Node").to_owned();
            let copy = self.unique_name(&base);
            self.graph_mut().insert(copy.clone(), stored);
            renamed.insert(name.to_owned(), copy.clone());
            copies.push(copy);
        }
        for copy in &copies {
            let stored = self.graph_mut().get_mut(copy).expect("just added");
            for section in ["inputs", "internalInputs"] {
                relink(&mut stored[section], &renamed);
            }
        }

        // Below the nodes copied, by as much as they take up, stepping down
        // further while the place is taken.
        let mut taken: Vec<[i64; 2]> = self
            .nodes()
            .keys()
            .filter(|n| !copies.contains(n))
            .map(|n| self.position(n))
            .collect();
        let sources: Vec<[i64; 2]> = names.iter().map(|n| self.position(n)).collect();
        let top = sources.iter().map(|p| p[1]).min().unwrap_or(0);
        let bottom = sources.iter().map(|p| p[1]).max().unwrap_or(0);
        let height = bottom - top + NODE_HEIGHT;
        for copy in &copies {
            let [x, y] = self.position(copy);
            let mut y = y + GRID_SPACING + height;
            while taken.contains(&[x, y]) {
                y += GRID_SPACING + NODE_HEIGHT;
            }
            self.move_node(copy, [x, y])?;
            taken.push([x, y]);
        }
        Ok(copies)
    }

    /// The nodes given and all that depend on them, copied.
    pub fn duplicate_from(
        &mut self,
        registry: &Registry,
        context: &Context,
        names: &[&str],
    ) -> Result<Vec<String>, Error> {
        let all = self.descendants(names);
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        self.duplicate(registry, context, &all)
    }

    /// A node as upstream's `Node.toDict` gives it; as stored for one whose
    /// type is unknown or that could not be worked out.
    fn node_dict(&self, name: &str, evaluated: Option<&Node>) -> Value {
        let stored = &self.nodes()[name];
        let Some(node) = evaluated else {
            return stored.clone();
        };
        let desc = node.desc;
        let serialized = |a: &desc::Attribute, value: Option<&Value>| {
            complete(a, value.cloned()).unwrap_or_else(|_| value.cloned().unwrap_or_default())
        };
        let mut inputs = Map::new();
        for a in &desc.inputs {
            let value = serialized(a, stored["inputs"].get(&a.name));
            if !value.is_null() {
                inputs.insert(a.name.clone(), value);
            }
        }
        let mut internal = Map::new();
        for a in internal_inputs() {
            let given = stored["internalInputs"].get(&a.name);
            let value = serialized(a, given);
            // Only the order of computation is left out when it is empty.
            if a.name == "flowInputs" && value.as_array().is_some_and(Vec::is_empty) {
                continue;
            }
            if !value.is_null() {
                internal.insert(a.name.clone(), value);
            }
        }
        let mut outputs = Map::new();
        for output in &node.outputs {
            if let Some(value) = output.serialized_output() {
                outputs.insert(output.name.clone(), value.clone());
            }
        }
        let parallelization = match desc.parallelization {
            Some(p) => json!({"blockSize": p.block_size, "size": 0, "split": 0}),
            None => json!({"blockSize": 0, "size": 0, "split": 1}),
        };
        let position = stored.get("position").cloned().unwrap_or(json!([0, 0]));
        let mut dict = json!({
            "nodeType": desc.name,
            "version": desc.version,
            "position": position,
            "parallelization": parallelization,
            "uid": node.uid,
            "inputs": inputs,
            "internalInputs": internal,
            "outputs": outputs,
        });
        if !node.extra_arguments.is_empty() {
            dict[EXTRA_ARGUMENTS] = node.extra_arguments.clone().into();
        }
        dict
    }

    /// The file upstream writes for the project, as `Graph.save` does.
    pub fn saved_text(&self, registry: &Registry, context: &Context) -> String {
        python::json(&self.to_file(registry, context, None))
    }

    /// What `saved_text` writes, of all nodes or only these.
    fn to_file(&self, registry: &Registry, context: &Context, only: Option<&[&str]>) -> Value {
        let wanted = |name: &str| only.is_none_or(|only| only.contains(&name));
        let evaluation = evaluate::evaluate(self, registry, context);
        let mut header = Map::new();
        header.insert("releaseVersion".into(), RELEASE_VERSION.into());
        header.insert("fileVersion".into(), FILE_VERSION.into());
        let stored = self.root.get("header");
        for key in ["cacheDir", "sourceTemplate"] {
            if let Some(value) = stored.and_then(|h| h.get(key)).filter(|v| !v.is_null()) {
                header.insert(key.into(), value.clone());
            }
        }

        // Of each type, the last node's description: expressions give values
        // that depend on the node.
        let mut descriptions: BTreeMap<String, Value> = BTreeMap::new();
        for (name, node) in &evaluation {
            let Ok(node) = node else { continue };
            if !wanted(name) {
                continue;
            }
            let Some(mut described) = node.desc.file_description.clone() else {
                continue;
            };
            for output in &node.outputs {
                if output.desc.value_expr.is_none() {
                    continue;
                }
                let Some(entry) = described["outputs"].get_mut(&output.name) else {
                    continue;
                };
                let entry = entry.as_object_mut().expect("an attribute");
                match output.fresh_template() {
                    Some(value) => entry.insert("value".into(), value.clone()),
                    None => entry.remove("value"),
                };
            }
            descriptions.insert(
                node.desc.name.clone(),
                json!({ node.desc.version.clone(): described }),
            );
        }

        let evaluated: HashMap<&str, &Node> = evaluation
            .iter()
            .filter_map(|(name, node)| Some((name.as_str(), node.as_ref().ok()?)))
            .collect();
        let mut names: Vec<&String> = self.nodes().keys().filter(|n| wanted(n)).collect();
        names.sort();
        let graph: Map<String, Value> = names
            .into_iter()
            .map(|name| {
                (
                    name.clone(),
                    self.node_dict(name, evaluated.get(name.as_str()).copied()),
                )
            })
            .collect();
        json!({
            "header": header,
            "nodeDescriptions": descriptions,
            "graph": graph,
        })
    }

    /// Whether the nodes' links make a cycle, which upstream refuses.
    pub fn has_cycle(&self) -> bool {
        let names: Vec<&String> = self.nodes().keys().collect();
        let mut state: HashMap<&str, u8> = HashMap::new();
        fn visit<'a>(
            project: &'a Project,
            name: &'a str,
            state: &mut HashMap<&'a str, u8>,
        ) -> bool {
            match state.get(name) {
                Some(1) => return true,
                Some(_) => return false,
                None => {}
            }
            state.insert(name, 1);
            for (_, source) in project.links(name) {
                let from = source_node(&source).to_owned();
                if let Some((key, _)) = project.nodes().get_key_value(&from)
                    && visit(project, key, state)
                {
                    return true;
                }
            }
            state.insert(name, 2);
            false
        }
        names.into_iter().any(|n| visit(self, n, &mut state))
    }

    /// The nodes upstream of a node, itself left out.
    pub fn ancestors(&self, name: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        let mut next = vec![name.to_owned()];
        while let Some(current) = next.pop() {
            for (_, source) in self.links(&current) {
                let from = source_node(&source).to_owned();
                if out.insert(from.clone()) {
                    next.push(from);
                }
            }
        }
        out
    }
}

/// Points links to renamed nodes at their new names.
fn relink(value: &mut Value, renamed: &HashMap<String, String>) {
    match value {
        Value::String(text) => {
            if let Some(source) = link_path(text)
                && let Some((node, rest)) = source.split_once('.')
                && let Some(new) = renamed.get(node)
            {
                *text = format!("{{{new}.{rest}}}");
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| relink(v, renamed)),
        Value::Object(items) => items.values_mut().for_each(|v| relink(v, renamed)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_name_this_version() {
        assert_eq!(RELEASE_VERSION, env!("CARGO_PKG_VERSION").replace('-', "+"));
    }

    #[test]
    fn paths() {
        let all = steps("viewpoints[2].path");
        assert_eq!(
            all,
            [
                Step::Name("viewpoints".into()),
                Step::Index(2),
                Step::Name("path".into())
            ]
        );
        assert_eq!(path_text(&all), "viewpoints[2].path");
        assert_eq!(path_text(&steps("a[0][1]")), "a[0][1]");
        assert_eq!(node_type_of("SfMTransform_12"), "SfMTransform");
    }
}
