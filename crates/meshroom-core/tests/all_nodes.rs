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
    assert!(compared >= 330, "only {compared} nodes compared");
    let shown = failures.iter().take(12).cloned().collect::<Vec<_>>();
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        shown.join("\n")
    );
}
