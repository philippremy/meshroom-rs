//! Compares with a project that upstream Meshroom computed on the baseline:
//!
//!     baseline/meshroom.sh shots project tmp/datasets/monstree/mini6 SfMExpanding
//!
//! It is not checked in, as the image paths are part of the ids. Without it the
//! test says so and passes.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use meshroom_core::{Context, Project, Status, builtin, evaluate, evaluate::Error, node_status};

fn project_path() -> PathBuf {
    match std::env::var_os("MESHROOM_REFERENCE") {
        Some(path) => path.into(),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/meshroom/projects/shots/shots.mg"),
    }
}

/// The recorded command lines of a computed node, by chunk.
fn recorded(cache: &std::path::Path, node_type: &str, uid: &str) -> Vec<String> {
    let folder = cache.join(node_type).join(uid);
    let mut lines = Vec::new();
    while let Ok(status) = fs::read_to_string(folder.join(format!("{}.status", lines.len()))) {
        let status: serde_json::Value = serde_json::from_str(&status).unwrap();
        lines.push(status["commandLine"].as_str().unwrap().to_string());
    }
    lines
}

/// The quoted value of `--name "value"`.
fn argument<'a>(line: &'a str, name: &str) -> &'a str {
    let start = line.split_once(&format!("--{name} \"")).unwrap().1;
    start.split_once('"').unwrap().0
}

#[test]
fn same_ids_and_command_lines() {
    let path = project_path();
    let Ok(text) = fs::read_to_string(&path) else {
        eprintln!("skipped: no {}", path.display());
        return;
    };
    let project = Project::parse(&text).unwrap();
    assert_eq!(project.to_text(), text, "saving changes the file");

    // Upstream was told where the cache and its data files are; take both from
    // what it wrote.
    let cache = path.parent().unwrap().join("MeshroomCache");
    assert_eq!(project.cache_dir(&path), cache);
    let stored_uid = |name: &str| project.nodes()[name]["uid"].as_str().unwrap().to_string();
    let camera = recorded(&cache, "CameraInit", &stored_uid("CameraInit_1"));
    let matching = recorded(&cache, "ImageMatching", &stored_uid("ImageMatching_1"));
    let output = argument(&camera[0], "output");
    // The project may have moved since upstream computed it.
    let was = output.split_once("/CameraInit/").unwrap().0;
    let now = cache.to_str().unwrap();
    let context = Context {
        cache_dir: now.into(),
        environment: HashMap::from([
            (
                "ALICEVISION_SENSOR_DB".into(),
                argument(&camera[0], "sensorDatabase").into(),
            ),
            (
                "ALICEVISION_VOCTREE".into(),
                argument(&matching[0], "tree").into(),
            ),
            ("ALICEVISION_LENS_PROFILE_INFO".into(), String::new()),
        ]),
        ..Context::default()
    };

    let mut failures = Vec::new();
    let mut compared = 0;
    for (name, node) in evaluate(&project, builtin(), &context) {
        let node = match node {
            Ok(node) => node,
            Err(error) => {
                failures.push(format!("{name}: {error}"));
                continue;
            }
        };
        if node.uid != stored_uid(&name) {
            failures.push(format!(
                "{name}: id {} instead of {}",
                node.uid,
                stored_uid(&name)
            ));
        }
        let expected: Vec<String> = recorded(&cache, &node.desc.name, &stored_uid(&name))
            .iter()
            .map(|line| line.replace(was, now))
            .collect();
        if expected.is_empty() {
            continue;
        }
        compared += 1;
        let status = node_status(&cache.join(&node.desc.name).join(&node.uid));
        if status.status != Status::Success {
            failures.push(format!("{name}: {status:?}"));
        }
        match node.command_lines {
            Ok(lines) if lines == expected => {}
            other => failures.push(format!(
                "{name}:\n  ours     {other:?}\n  upstream {expected:?}"
            )),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(project.nodes().len(), 17);
    assert_eq!(compared, 8, "computed nodes");
}

/// Every pipeline that is shipped (upstream's) evaluates, but for the node types
/// that are Meshroom's own.
#[test]
fn installed_templates() {
    let folder = std::env::var_os("MESHROOM_PIPELINE_TEMPLATES_PATH").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/bundler/data/templates"),
        PathBuf::from,
    );
    let Ok(entries) = std::fs::read_dir(&folder) else {
        println!("skipped: no {}", folder.display());
        return;
    };
    let registry = builtin();
    let mut unknown = std::collections::BTreeSet::new();
    let mut count = 0;
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|e| e != "mgt") {
            continue;
        }
        let project = Project::load(&path).unwrap();
        assert!(project.is_template(&path), "{}", path.display());
        count += 1;
        for (name, node) in evaluate(&project, registry, &Context::default()) {
            let mut error = node.err();
            while let Some(Error::Dependency(_, source)) = error {
                error = Some(*source);
            }
            match error {
                None => {}
                Some(Error::UnknownType(kind)) => {
                    unknown.insert(kind);
                }
                Some(other) => panic!("{} {name}: {other}", path.display()),
            }
        }
    }
    println!("{count} templates, unknown types {unknown:?}");
    assert!(count > 0);
}
