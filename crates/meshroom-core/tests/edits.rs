//! Edits as upstream's interface makes them, compared with what upstream saves:
//! `baseline/meshroom.sh edits tests/data/edits` records both.

use std::{fs, path::Path};

use meshroom_core::{Context, Project, builtin, edit};
use serde_json::Value;

fn apply(project: &mut Project, change: &[Value]) {
    let registry = builtin();
    let context = Context::default();
    let text = |i: usize| change[i].as_str().expect("a name");
    let attribute = |i: usize| text(i).split_once('.').expect("Node.attribute");
    let names = |i: usize| -> Vec<&str> {
        change[i]
            .as_array()
            .expect("names")
            .iter()
            .map(|n| n.as_str().unwrap())
            .collect()
    };
    let position = |i: usize| {
        let p = change[i].as_array().expect("a position");
        [p[0].as_i64().unwrap(), p[1].as_i64().unwrap()]
    };
    match text(0) {
        "set" => {
            let (node, path) = attribute(1);
            project
                .set(registry, node, path, change[2].clone())
                .unwrap();
        }
        "reset" => {
            let (node, path) = attribute(1);
            project.reset(registry, node, path).unwrap();
        }
        "append" => {
            let (node, path) = attribute(1);
            project
                .append(registry, node, path, change.get(2).cloned())
                .unwrap();
        }
        "remove" => {
            let (node, path) = attribute(1);
            project.remove_item(node, path).unwrap();
        }
        "add" => {
            project.add_node(registry.get(text(1)).unwrap(), position(2));
        }
        "move" => project.move_node(text(1), position(2)).unwrap(),
        "connect" => {
            let (node, path) = attribute(2);
            project.connect(registry, text(1), node, path).unwrap();
        }
        "disconnect" => {
            let (node, path) = attribute(1);
            project.disconnect(registry, node, path).unwrap();
        }
        "remove_nodes" => {
            for name in names(1) {
                project.remove_node(registry, name).unwrap();
            }
        }
        "remove_from" => project.remove_nodes_from(registry, &names(1)).unwrap(),
        "duplicate" => {
            project.duplicate(registry, &context, &names(1)).unwrap();
        }
        "duplicate_from" => {
            project
                .duplicate_from(registry, &context, &names(1))
                .unwrap();
        }
        other => panic!("unknown edit {other}"),
    }
}

#[test]
fn saved_as_upstream_saves() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/edits");
    let start = Project::load(data.join("start.mg")).unwrap();
    let mut failed = Vec::new();
    for scenario in [
        "nothing",
        "values",
        "lists",
        "nodes",
        "edges",
        "outputs",
        "duplicate",
    ] {
        let edits: Vec<Vec<Value>> = serde_json::from_str(
            &fs::read_to_string(data.join(format!("{scenario}.edits.json"))).unwrap(),
        )
        .unwrap();
        let mut project = start.clone();
        for change in &edits {
            apply(&mut project, change);
        }
        let saved = project.saved_text(builtin(), &Context::default());
        let expected = fs::read_to_string(data.join(format!("{scenario}.saved.mg"))).unwrap();
        if saved != expected {
            let out = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tmp/meshroom-test")
                .join(format!("{scenario}.saved.mg"));
            fs::create_dir_all(out.parent().unwrap()).unwrap();
            fs::write(&out, &saved).unwrap();
            failed.push(format!("{scenario}: written to {}", out.display()));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    let _ = edit::RELEASE_VERSION;
}
