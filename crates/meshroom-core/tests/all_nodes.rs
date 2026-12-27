//! Compares with what upstream Meshroom computed for a graph with every node
//! type: as added, with every value changed, and linked. Written by
//! `baseline/meshroom.sh reference crates/meshroom-core/tests/data`.

use std::collections::HashMap;

use meshroom_core::{Context, Project, builtin, evaluate};
use serde_json::Value;

#[test]
fn same_ids_and_commands_as_upstream() {
    let file = include_str!("data/all_nodes.mg");
    let project = Project::parse(file).unwrap();
    // The file is Python's `json.dump`.
    assert!(project.to_text() == file, "saving changes the file");
    let expected: Value = serde_json::from_str(include_str!("data/all_nodes.json")).unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_string();
    let context = Context {
        environment: expected["environment"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, value)| (name.clone(), text(value)))
            .collect::<HashMap<_, _>>(),
        ..Context::default()
    };

    let mut failures = Vec::new();
    let evaluation = evaluate(&project, builtin(), &context);
    let mut compared = 0;
    for (name, node) in evaluation {
        // Left out where upstream does not use its own description of a node.
        let Some(expected) = expected["nodes"].get(&name) else {
            continue;
        };
        // Their `update` counts the brackets with bindings the baseline lacks, so
        // the reference has it turned off, and their `processChunk` adds to the
        // command line; `meshroom-core` does both.
        if name.starts_with("LdrToHdr") {
            continue;
        }
        compared += 1;
        let node = match node {
            Ok(node) => node,
            Err(error) => {
                failures.push(format!("{name}: {error}"));
                continue;
            }
        };
        if node.uid != text(&expected["uid"]) {
            failures.push(format!("{name}: another id"));
        }
        match (expected["command"].as_str(), node.command) {
            (None, _) => {}
            (Some(expected), Ok(command)) if command == expected => {}
            (Some(expected), command) => failures.push(format!(
                "{name}: command\n  ours     {command:?}\n  upstream {expected:?}"
            )),
        }
    }
    assert!(compared >= 320, "only {compared} nodes compared");
    let shown = failures.iter().take(12).cloned().collect::<Vec<_>>();
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        shown.join("\n")
    );
}

/// Meshroom's own nodes that are ported, recorded the same way.
#[test]
fn same_ids_for_meshrooms_own_nodes() {
    let project = Project::parse(include_str!("data/own_nodes.mg")).unwrap();
    let expected: Value = serde_json::from_str(include_str!("data/own_nodes.json")).unwrap();
    let evaluation = evaluate(&project, builtin(), &Context::default());
    assert_eq!(evaluation.len(), 3);
    for (name, node) in evaluation {
        assert_eq!(node.unwrap().uid, expected["nodes"][&name]["uid"], "{name}");
    }
}

/// A project from a template stores no outputs: every one is then worked out
/// from the descriptions, and has to come to what upstream stored.
#[test]
fn outputs_from_the_descriptions() {
    let stored = Project::parse(include_str!("data/all_nodes.mg")).unwrap();
    let mut file: Value = serde_json::from_str(include_str!("data/all_nodes.mg")).unwrap();
    for node in file["graph"].as_object_mut().unwrap().values_mut() {
        node.as_object_mut().unwrap().remove("outputs");
    }
    let fresh = Project::parse(&file.to_string()).unwrap();
    let expected: Value = serde_json::from_str(include_str!("data/all_nodes.json")).unwrap();
    let context = Context {
        environment: serde_json::from_value(expected["environment"].clone()).unwrap(),
        ..Context::default()
    };

    let mut failures = Vec::new();
    let both = evaluate(&stored, builtin(), &context)
        .into_iter()
        .zip(evaluate(&fresh, builtin(), &context));
    for ((name, stored), (_, fresh)) in both {
        if expected["nodes"].get(&name).is_none() {
            continue;
        }
        let (stored, fresh) = match (stored, fresh) {
            (Ok(stored), Ok(fresh)) => (stored, fresh),
            (_, fresh) => {
                failures.push(format!("{name}: {:?}", fresh.err()));
                continue;
            }
        };
        for (a, b) in stored.outputs.iter().zip(&fresh.outputs) {
            if a.value() != b.value() {
                failures.push(format!(
                    "{name}.{}: {} instead of {}",
                    a.name,
                    b.value(),
                    a.value()
                ));
            }
        }
        if stored.uid != fresh.uid {
            failures.push(format!("{name}: another id"));
        }
    }
    let shown = failures.iter().take(20).cloned().collect::<Vec<_>>();
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        shown.join("\n")
    );
}
