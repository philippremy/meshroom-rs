//! Nodes as text, to copy between projects: upstream's `PartialGraphSerializer` and
//! `PasteNodesCommand`. The text is a project file with only those nodes, so upstream takes ours
//! and the other way round.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::{Error, attribute_desc, default_value, relink, source_node, steps};
use crate::{
    desc::{self, NodeType, Registry, Type},
    evaluate::{Context, link_path},
    project::Project,
    python,
};

/// Takes links to nodes that are not `kept` away: an item of a list goes, any other value gets
/// its default. `None` if nothing is left of the value.
fn without_links(
    desc: Option<&desc::Attribute>,
    value: Value,
    kept: &dyn Fn(&str) -> bool,
    in_list: bool,
) -> Option<Value> {
    match value {
        Value::String(text) => match link_path(&text) {
            Some(source) if !kept(source_node(source)) => {
                (!in_list).then(|| desc.map_or(Value::Null, default_value))
            }
            _ => Some(Value::String(text)),
        },
        Value::Array(items) => {
            let element = desc.and_then(|d| d.element_desc.as_deref());
            let list = desc.is_none_or(|d| d.kind == Type::ListAttribute);
            let items = items.into_iter();
            Some(
                items
                    .filter_map(|item| without_links(element, item, kept, list))
                    .collect(),
            )
        }
        Value::Object(items) => Some(Value::Object(
            items
                .into_iter()
                .filter_map(|(name, item)| {
                    let desc = desc.and_then(|d| d.items.iter().find(|a| a.name == name));
                    Some((name, without_links(desc, item, kept, in_list)?))
                })
                .collect(),
        )),
        other => Some(other),
    }
}

fn keep_links(node_type: Option<&NodeType>, node: &mut Value, kept: &dyn Fn(&str) -> bool) {
    for section in ["inputs", "internalInputs"] {
        let Some(attributes) = node.get_mut(section).and_then(Value::as_object_mut) else {
            continue;
        };
        for (name, value) in attributes {
            let desc = node_type.and_then(|t| attribute_desc(t, &steps(name)));
            *value = without_links(desc, value.take(), kept, false).unwrap_or_default();
        }
    }
}

/// Upstream's order of nodes read from a file: by the number their names end with.
fn number(name: &str) -> i64 {
    name.rsplit('_')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(-1)
}

fn place(node: &Value) -> [f64; 2] {
    [0, 1].map(|axis| node["position"][axis].as_f64().unwrap_or(0.0))
}

impl Project {
    /// These nodes as text for the clipboard. Links between them stay, those to other nodes do
    /// not.
    pub fn copy_text(&self, registry: &Registry, context: &Context, names: &[&str]) -> String {
        let mut root = self.to_file(registry, context, Some(names));
        for (_, node) in root["graph"].as_object_mut().into_iter().flatten() {
            let node_type = registry.get(node["nodeType"].as_str().unwrap_or_default());
            keep_links(node_type, node, &|name| names.contains(&name));
            // The id depends on the links; a node of an unknown type keeps its own.
            if node_type.is_some()
                && let Some(node) = node.as_object_mut()
            {
                node.shift_remove("uid");
            }
        }
        python::json(&root)
    }

    /// Adds the nodes in a text: one copied, a project file, or only `{"Name_1": {"nodeType":
    /// ...}}`. They keep their names where those are free, and the middle of their positions goes
    /// to `position`. Returns their names.
    pub fn paste(
        &mut self,
        registry: &Registry,
        text: &str,
        position: [f64; 2],
    ) -> Result<Vec<String>, Error> {
        let root = python::parse_json(text).map_err(|_| Error::NoNodesInText)?;
        let content = root.get("graph").unwrap_or(&root);
        let mut nodes: Vec<(String, Value)> = content
            .as_object()
            .filter(|nodes| !nodes.is_empty())
            .filter(|nodes| nodes.values().all(|n| n["nodeType"].is_string()))
            .ok_or(Error::NoNodesInText)?
            .iter()
            .map(|(name, node)| (name.clone(), node.clone()))
            .collect();
        nodes.sort_by_key(|(name, _)| number(name));

        let mut taken: HashSet<String> = self.nodes().keys().cloned().collect();
        let mut renamed = HashMap::new();
        for (name, node) in &nodes {
            let usable = name.chars().all(|c| c.is_alphanumeric() || c == '_');
            let new = if usable && !name.is_empty() && !taken.contains(name) {
                name.clone()
            } else {
                let base = node["nodeType"].as_str().unwrap_or_default();
                (1..)
                    .map(|i| format!("{base}_{i}"))
                    .find(|new| !taken.contains(new))
                    .expect("a free name")
            };
            taken.insert(new.clone());
            renamed.insert(name.clone(), new);
        }

        let places: Vec<[f64; 2]> = nodes.iter().map(|(_, node)| place(node)).collect();
        let middle = [0, 1].map(|axis| {
            let along = || places.iter().map(|p| p[axis]);
            let least = along().fold(f64::INFINITY, f64::min);
            (least + along().fold(f64::NEG_INFINITY, f64::max)) / 2.0
        });
        let mut added = Vec::new();
        let mut changed = self.clone();
        for ((name, mut node), place) in nodes.into_iter().zip(places) {
            let node_type = registry.get(node["nodeType"].as_str().unwrap_or_default());
            keep_links(node_type, &mut node, &|name| renamed.contains_key(name));
            for section in ["inputs", "internalInputs"] {
                if let Some(values) = node.get_mut(section) {
                    relink(values, &renamed);
                }
            }
            let at = [0, 1].map(|axis| place[axis] + position[axis] - middle[axis]);
            node["position"] = json!(at);
            if let Some(node_type) = node_type {
                if node.get("version").is_none() {
                    node["version"] = node_type.version.clone().into();
                }
                if let Some(node) = node.as_object_mut() {
                    node.shift_remove("uid");
                }
            }
            let new = renamed[&name].clone();
            changed.graph_mut().insert(new.clone(), node);
            added.push(new);
        }
        if changed.has_cycle() {
            return Err(Error::Cycle);
        }
        *self = changed;
        Ok(added)
    }
}
