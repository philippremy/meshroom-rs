//! Node descriptions: the files in `nodes`, written from upstream's Python by
//! `baseline/meshroom.sh export`.

use std::{collections::BTreeMap, path::PathBuf, sync::OnceLock};

use serde::{Deserialize, Deserializer, de};
use serde_json::Value;

use crate::expr::Expr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Type {
    File,
    BoolParam,
    IntParam,
    FloatParam,
    StringParam,
    ChoiceParam,
    ColorParam,
    /// Upstream's `ShapeList` is a list.
    #[serde(alias = "ShapeList")]
    ListAttribute,
    GroupAttribute,
    /// The shapes of the 2D viewer and their parts: groups with a class of
    /// their own, which upstream writes in its shape files.
    Geometry,
    SurveyPoint,
    Circle,
    Vec2d,
    Flow,
}

impl Type {
    /// Whether it holds named parts: a group, or a shape.
    pub fn is_group(self) -> bool {
        matches!(
            self,
            Type::GroupAttribute | Type::Geometry | Type::SurveyPoint | Type::Circle | Type::Vec2d
        )
    }

    /// Upstream's name of the class.
    pub fn name(self) -> String {
        format!("{self:?}")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attribute {
    #[serde(rename = "type")]
    pub kind: Type,
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub advanced: bool,
    #[serde(default)]
    pub semantic: String,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub exposed: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default, deserialize_with = "expression")]
    pub enabled_expr: Option<Expr>,
    /// The command line variable the parameter is added to; none for `null` or "".
    #[serde(default = "all_params")]
    pub command_line_group: Option<String>,
    #[serde(default, deserialize_with = "expression")]
    pub command_line_group_expr: Option<Expr>,
    /// Whether the value is part of the node's unique id.
    #[serde(default = "yes")]
    pub invalidate: bool,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default, deserialize_with = "expression")]
    pub value_expr: Option<Expr>,
    #[serde(default)]
    pub uid_ignore_value: Option<Value>,
    #[serde(default)]
    pub uid_ignore_value_if_empty: bool,
    #[serde(default)]
    pub keyable: bool,
    #[serde(default)]
    pub range: Option<Vec<Value>>,
    /// The value that means "computed" or "kept" (upstream's `autoValue`).
    #[serde(default)]
    pub auto_value: Option<Value>,
    #[serde(default)]
    pub values: Vec<Value>,
    #[serde(default = "yes")]
    pub exclusive: bool,
    #[serde(default = "space")]
    pub join_char: String,
    #[serde(default)]
    pub brackets: Option<String>,
    #[serde(default)]
    pub items: Vec<Attribute>,
    #[serde(default)]
    pub element_desc: Option<Box<Attribute>>,
}

fn yes() -> bool {
    true
}

fn space() -> String {
    " ".into()
}

fn all_params() -> Option<String> {
    Some("allParams".into())
}

fn expression<'de, D: Deserializer<'de>>(input: D) -> Result<Option<Expr>, D::Error> {
    Option::<String>::deserialize(input)?
        .map(|text| Expr::parse(&text).map_err(de::Error::custom))
        .transpose()
}

/// How many pieces of work a node has.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Size {
    Static(usize),
    /// The length of a list, an integer, or the size of the linked node.
    Dynamic(String),
    MultiDynamic(Vec<String>),
    /// The number of views in an SfMData file.
    Views(String),
    /// The number of reconstructed views in an SfMData file.
    ReconstructedViews(String),
    /// The views of an SfMData file over an integer input, rounded up.
    DividedViews(String, String),
    /// The items of a JSON file's array; 1 for any other file.
    JsonList(String),
    /// The images in a folder and those in it, or 1 for an image file.
    ImagesInFolder(String),
    /// `KeyframeSelection`'s: the frames to keep, of the input lists.
    Keyframes(String),
    /// The largest size of the nodes a list's items are linked to.
    LargestLinked(String),
    /// The sum of the sizes of the nodes a list's items are linked to.
    SumOfLinked(String),
    /// `Split360Images`': the views in, by the images each one is split into.
    Split360(String),
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parallelization {
    pub block_size: usize,
    pub static_nb_blocks: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A program of AliceVision.
    AliceVision,
    CommandLine,
    /// Computed by Python code upstream.
    Python,
}

/// Upstream's `MrNodeType`, which status files name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MrNodeType {
    /// Runs a program.
    Commandline,
    /// Python code upstream, run in a process of its own.
    Node,
    /// Not computed.
    Init,
}

impl MrNodeType {
    pub fn name(self) -> &'static str {
        match self {
            MrNodeType::Commandline => "COMMANDLINE",
            MrNodeType::Node => "NODE",
            MrNodeType::Init => "INIT",
        }
    }

    pub fn is_computed(self) -> bool {
        self != MrNodeType::Init
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeType {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub documentation: String,
    pub kind: Kind,
    pub mr_node_type: MrNodeType,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub command_line: String,
    #[serde(default)]
    pub command_line_range: String,
    #[serde(default)]
    pub size: Option<Size>,
    #[serde(default)]
    pub parallelization: Option<Parallelization>,
    #[serde(default)]
    pub python_methods: Vec<String>,
    pub inputs: Vec<Attribute>,
    pub outputs: Vec<Attribute>,
    /// What a project file says of the type, in `nodeDescriptions`.
    #[serde(default)]
    pub file_description: Option<Value>,
    /// What the export could not translate.
    #[serde(default)]
    pub unsupported: Vec<String>,
    /// The folder of the plugin it is from.
    #[serde(skip)]
    pub plugin: Option<PathBuf>,
}

/// The attributes every node has on top of its own, in a project's
/// `internalInputs`.
pub fn internal_inputs() -> &'static [Attribute] {
    static INPUTS: OnceLock<Vec<Attribute>> = OnceLock::new();
    INPUTS.get_or_init(|| {
        serde_json::from_str(
            r#"[
                {"type": "StringParam", "name": "invalidation", "value": "", "uidIgnoreValue": ""},
                {"type": "StringParam", "name": "comment", "value": "", "invalidate": false},
                {"type": "StringParam", "name": "label", "value": "", "invalidate": false},
                {"type": "ChoiceParam", "name": "nodeDefaultLogLevel", "value": "info", "invalidate": false},
                {"type": "ColorParam", "name": "color", "value": "", "invalidate": false},
                {"type": "ListAttribute", "name": "flowInputs", "uidIgnoreValueIfEmpty": true,
                 "commandLineGroup": "",
                 "elementDesc": {"type": "Flow", "name": "flowInput"}}
            ]"#,
        )
        .expect("internal inputs")
    })
}

/// The node types a graph can be made of.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    types: BTreeMap<String, NodeType>,
}

impl Registry {
    pub fn add(&mut self, description: &str) -> Result<(), serde_json::Error> {
        self.insert(serde_json::from_str(description)?);
        Ok(())
    }

    pub fn insert(&mut self, node: NodeType) {
        self.types.insert(node.name.clone(), node);
    }

    pub fn get(&self, name: &str) -> Option<&NodeType> {
        self.types.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = &NodeType> {
        self.types.values()
    }
}

/// AliceVision's nodes, and those of Meshroom's own that are ported. With the
/// plugins' nodes: [`crate::plugins::registry`].
pub fn builtin() -> &'static Registry {
    static FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/nodes.rs"));
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut registry = Registry::default();
        for (file, description) in FILES {
            registry
                .add(description)
                .unwrap_or_else(|error| panic!("{file}: {error}"));
        }
        registry
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtin_nodes_load() {
        assert_eq!(builtin().iter().count(), 113);
        assert_eq!(internal_inputs().len(), 6);
    }
}
