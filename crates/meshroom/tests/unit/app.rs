#[test]
fn new_nodes_go_below_the_others() {
    let project = meshroom_core::Project::parse(
        r#"{"graph": {"A": {"position": [40, 0]}, "B": {"position": [200, 300]}}}"#,
    )
    .unwrap();
    assert_eq!(super::below_graph(&project), [40, 420]);
    let empty = meshroom_core::Project::parse(r#"{"graph": {}}"#).unwrap();
    assert_eq!(super::below_graph(&empty), [0, 0]);
}

use super::*;

#[test]
fn new_versions_are_named_as_upstream() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/versions");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let next = |name: &str| {
        next_version(&dir.join(name))
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    assert_eq!(next("scene.mg"), "scene1.mg");
    assert_eq!(next("scene1.mg"), "scene2.mg");
    assert_eq!(next("scene_001.mg"), "scene_002.mg");
    assert_eq!(next("scene_099.mg"), "scene_100.mg");
    assert_eq!(next("v9.mg"), "v10.mg");
    // The first character is never the number.
    assert_eq!(next("7.mg"), "71.mg");
    assert_eq!(next("123.mg"), "124.mg");
    std::fs::write(dir.join("scene2.mg"), "").unwrap();
    std::fs::write(dir.join("scene3.mg"), "").unwrap();
    assert_eq!(next("scene1.mg"), "scene4.mg");
}
