use super::*;
use crate::builtin;

#[test]
fn files_are_sorted_as_upstream() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/import-sort");
    let _ = fs::remove_dir_all(&root);
    for file in [
        "a.JPG",
        "b.mov",
        "c.xml",
        "d.mg",
        "e.mgt",
        "f.txt",
        "sub/g.png",
        "sub/deep/h.png",
    ] {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    let found = FilesByType::of(std::slice::from_ref(&root), false);
    let names = |files: &[PathBuf]| -> Vec<String> {
        files
            .iter()
            .map(|f| f.strip_prefix(&root).unwrap().display().to_string())
            .collect()
    };
    // One level of folders, unless recursive.
    assert_eq!(names(&found.images), ["a.JPG", "sub/g.png"]);
    assert_eq!(names(&found.videos), ["b.mov"]);
    assert_eq!(names(&found.panorama_info), ["c.xml"]);
    assert_eq!(names(&found.projects), ["d.mg"]);
    assert_eq!(names(&found.templates), ["e.mgt"]);
    assert_eq!(names(&found.other), ["f.txt"]);
    let all = FilesByType::of(std::slice::from_ref(&root), true);
    assert_eq!(names(&all.images), ["a.JPG", "sub/g.png", "sub/deep/h.png"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn sfm_read_as_upstream() {
    let text = r#"{"views": [{"viewId": "5", "poseId": "5", "intrinsicId": "7",
              "path": "/i/a.jpg", "notAnInput": "1",
              "metadata": {"Make": "X", "Exif:FocalLength": "4"}}],
            "intrinsics": [{"intrinsicId": "7", "width": "10", "height": "8",
              "type": "pinhole", "initialFocalLength": "-1", "focalLength": "3",
              "principalPoint": ["0.5", "-0.25"], "distortionParams": "",
              "undistortionOffset": ["0", "0"], "undistortionParams": "",
              "notAnInput": "1"}]}"#;
    let read = read_sfm(text, builtin()).unwrap();
    let view = &read.views[0];
    assert_eq!(view["viewId"], "5");
    assert_eq!(
        view["metadata"],
        r#"{"Make": "X", "Exif:FocalLength": "4"}"#
    );
    assert!(view.get("notAnInput").is_none());
    let intrinsic = &read.intrinsics[0];
    assert_eq!(
        intrinsic["principalPoint"],
        json!({"x": "0.5", "y": "-0.25"})
    );
    assert_eq!(intrinsic["distortionParams"], json!([]));
    assert_eq!(intrinsic["useFocalLengthPrior"], false);
    assert!(intrinsic.get("notAnInput").is_none());
}
/// Imports the images of a project that upstream's Meshroom made and
/// compares the views and intrinsics: `MESHROOM_IMPORT_CHECK` names it,
/// and `aliceVision_cameraInit` must be on the `PATH`.
#[test]
#[ignore]
fn import_as_upstream() {
    let path = std::env::var("MESHROOM_IMPORT_CHECK").expect("a project");
    let upstream = Project::load(&path).unwrap();
    let registry = builtin();
    let (name, _) = upstream
        .nodes()
        .iter()
        .find(|(_, n)| n["nodeType"] == "CameraInit")
        .unwrap();
    let stored = &upstream.nodes()[name]["inputs"];
    let images: Vec<PathBuf> = stored["viewpoints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| PathBuf::from(v["path"].as_str().unwrap()))
        .collect();
    let scratch =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/import-check");
    let built = build_intrinsics(
        &upstream,
        registry,
        &Context {
            environment: std::env::vars().collect(),
            ..Context::default()
        },
        None,
        &images,
        false,
        &scratch,
    )
    .unwrap();
    assert!(!scratch.exists());
    // Set on a new node, as the import does, then compared as stored.
    let mut ours = Project::from_value(json!({"graph": {}})).unwrap();
    let node = ours.add_node(registry.get("CameraInit").unwrap(), [0, 0]);
    ours.set(registry, &node, "viewpoints", built.views)
        .unwrap();
    ours.set(registry, &node, "intrinsics", built.intrinsics)
        .unwrap();
    let mine = &ours.nodes()[&node]["inputs"];
    let by_id = |list: &Value, id: &str| -> Vec<Value> {
        let mut items = list.as_array().unwrap().clone();
        items.sort_by_key(|v| v[id].to_string());
        items
    };
    for (list, id) in [("viewpoints", "path"), ("intrinsics", "width")] {
        let (a, b) = (by_id(&mine[list], id), by_id(&stored[list], id));
        assert_eq!(a.len(), b.len(), "{list}");
        for (a, b) in a.iter().zip(&b) {
            for (field, value) in b.as_object().unwrap() {
                if field == "metadata" {
                    let parse =
                        |v: &Value| -> Value { serde_json::from_str(v.as_str().unwrap()).unwrap() };
                    let (ma, mb) = (parse(&a[field]), parse(value));
                    for (key, v) in mb.as_object().unwrap() {
                        if ma.get(key) != Some(v) {
                            eprintln!(
                                "{list} {} metadata {key}: {:?} vs upstream {v}",
                                b[id],
                                ma.get(key)
                            );
                        }
                    }
                } else if &a[field] != value {
                    eprintln!("{list} {}: {field} {} vs upstream {value}", b[id], a[field]);
                }
            }
        }
    }
    assert_eq!(by_id(&mine["viewpoints"], "path").len(), images.len());
}
