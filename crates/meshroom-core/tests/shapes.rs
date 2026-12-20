//! MeshResection's observations, written before it runs as upstream's
//! `preprocess` writes them; `data/shapes` was made by upstream (see the
//! commit that added it).

use std::path::Path;

use meshroom_core::{Context, Project, builtin, evaluate, process};

#[test]
fn shapes_file_as_upstream() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/shapes");
    let project = Project::load(&data.join("shapes.mg")).unwrap();
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-shapes");
    let _ = std::fs::remove_dir_all(&cache);
    let context = Context {
        cache_dir: cache.to_str().unwrap().into(),
        ..Context::default()
    };
    let (_, node) = evaluate(&project, builtin(), &context).remove(0);
    let node = node.unwrap();
    process::preprocess(&node).unwrap();
    let written = std::fs::read_to_string(Path::new(&node.internal_folder).join("output.json"));
    let expected = std::fs::read_to_string(data.join("output.json")).unwrap();
    assert_eq!(written.unwrap(), expected);
}
