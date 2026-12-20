//! What upstream's nodes do in Python when they are computed: the files they
//! write before their program runs, and the nodes that are Python code.

use serde_json::{Map, Value, json};

use crate::evaluate::{Attribute, Data, Node, find};

/// Whether an attribute has its default value: a list when empty, a group
/// when all its parts have theirs (upstream's `isDefault`).
fn is_default(attribute: &Attribute) -> bool {
    match &attribute.data {
        Data::List(items) => items.is_empty(),
        Data::Group(items) => items.iter().all(is_default),
        Data::Value(value) => {
            let default = attribute.desc.value.as_ref().unwrap_or(&Value::Null);
            match (value.as_f64(), default.as_f64()) {
                (Some(a), Some(b)) => a == b,
                _ => value == default,
            }
        }
    }
}

/// Upstream's `getPrimitiveValue`: the value, or with `all` false only what
/// differs from the defaults.
fn primitive(attribute: &Attribute, all: bool) -> Value {
    let kept = |item: &&Attribute| all || !is_default(item);
    match &attribute.data {
        Data::Value(value) => value.clone(),
        Data::List(items) => items
            .iter()
            .filter(kept)
            .map(|i| primitive(i, all))
            .collect(),
        Data::Group(items) => Value::Object(
            items
                .iter()
                .filter(kept)
                .map(|i| (i.name.clone(), primitive(i, all)))
                .collect::<Map<_, _>>(),
        ),
    }
}

/// The `viewpoints.sfm` that `CameraInit` reads, made from its viewpoints and
/// intrinsics (upstream's `createViewpointsFile`); none without viewpoints.
pub fn viewpoints_file(node: &Node) -> Option<Value> {
    let viewpoints = find(node.inputs.iter(), "viewpoints")?;
    if matches!(&viewpoints.data, Data::List(items) if items.is_empty()) {
        return None;
    }
    let pair = |value: &Value| json!([value["x"], value["y"]]);
    let mut intrinsics = Vec::new();
    if let Some(attribute) = find(node.inputs.iter(), "intrinsics") {
        for mut intrinsic in primitive(attribute, true)
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            let Some(fields) = intrinsic.as_object_mut() else {
                continue;
            };
            for name in ["principalPoint", "undistortionOffset"] {
                let value = pair(&fields[name]);
                fields.insert(name.into(), value);
            }
            fields.insert("undistortionType".into(), "none".into());
            // The prior is kept as an initial focal length, -1 when unused.
            let prior = fields.remove("useFocalLengthPrior") == Some(Value::Bool(true));
            let initial = if prior {
                fields["focalLength"].clone()
            } else {
                json!(-1.0)
            };
            fields.insert("initialFocalLength".into(), initial);
            intrinsics.push(intrinsic);
        }
    }
    let mut views = primitive(viewpoints, false)
        .as_array()
        .cloned()
        .unwrap_or_default();
    for view in &mut views {
        if let Some(metadata) = view.get_mut("metadata") {
            let parsed = metadata.as_str().and_then(|t| serde_json::from_str(t).ok());
            *metadata = parsed.unwrap_or(Value::Object(Map::new()));
        }
    }
    Some(json!({
        "version": [1, 2, 13],
        "views": views,
        "intrinsics": intrinsics,
        "featureFolder": "",
        "matchingFolder": "",
    }))
}

/// Whether a node that is Python code upstream can be computed here.
pub fn ported(_node: &Node) -> bool {
    false
}

/// Computes a chunk of a node that is Python code upstream, writing to its log.
pub fn run(node: &Node, _chunk: usize, _log: &mut dyn std::io::Write) -> Result<(), String> {
    Err(format!("{} is not ported yet", node.desc.name))
}
