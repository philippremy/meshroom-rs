//! Node sizes that upstream computes in Python, against what it gave on the
//! graph and files of `tests/data/sizes`, made by a script run on the baseline
//! (the linked `CameraInit`s sized first, as when computing).

use std::{fs, path::PathBuf};

use meshroom_core::{Context, Project, builtin, evaluate};

#[test]
fn sizes_as_upstream() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sizes");
    fs::create_dir_all(&out).unwrap();
    // Seven views, and a JSON list of three.
    let views: Vec<_> = (0..7)
        .map(|i| serde_json::json!({"viewId": i.to_string(), "poseId": i.to_string(), "path": format!("/x/{i}.jpg")}))
        .collect();
    let sfm = serde_json::json!({"version": ["1", "2", "12"], "views": views});
    fs::write(out.join("views.sfm"), sfm.to_string()).unwrap();
    fs::write(out.join("list.json"), r#"[{"a": 1}, {"b": 2}, {"c": 3}]"#).unwrap();

    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/sizes");
    let text = fs::read_to_string(data.join("sizes.mg")).unwrap();
    let project = Project::parse(&text.replace("OUT", out.to_str().unwrap())).unwrap();
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(data.join("sizes.json")).unwrap()).unwrap();
    let evaluation = evaluate(&project, builtin(), &Context::default());
    for (case, want) in expected.as_object().unwrap() {
        let name = want["node"].as_str().unwrap();
        let (_, node) = evaluation.iter().find(|(n, _)| n == name).unwrap();
        let node = node.as_ref().unwrap_or_else(|e| panic!("{case}: {e}"));
        assert_eq!(
            node.size,
            want["size"].as_u64().map(|s| s as usize),
            "{case}"
        );
    }
}

/// The brackets of the HDR nodes come from the exposures of the images of the
/// `CameraInit` at the end of their links, and decide their size.
#[test]
fn hdr_brackets_from_metadata() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("brackets");
    fs::create_dir_all(&out).unwrap();
    // Nine images, three exposures each, in an order that rises.
    let viewpoints: Vec<_> = (0..9)
        .map(|i| {
            let path = out.join(format!("{i:02}.jpg"));
            fs::write(&path, b"").unwrap();
            let shutter = [0.01, 0.04, 0.16][i % 3];
            let metadata = serde_json::json!({"Exif:ExposureTime": shutter.to_string(), "FNumber": "4", "Exif:PhotographicSensitivity": "100"});
            serde_json::json!({"viewId": i, "path": path, "metadata": metadata.to_string()})
        })
        .collect();
    let project = serde_json::json!({
        "header": {"releaseVersion": "2026.1.0+develop", "fileVersion": "2.2"},
        "graph": {
            "CameraInit_1": {"nodeType": "CameraInit", "inputs": {"viewpoints": viewpoints}},
            "LdrToHdrSampling_1": {"nodeType": "LdrToHdrSampling", "inputs": {"input": "{CameraInit_1.output}"}},
            "LdrToHdrMerge_1": {"nodeType": "LdrToHdrMerge", "inputs": {"input": "{LdrToHdrSampling_1.input}", "userNbBrackets": 0}},
            "LdrToHdrMerge_2": {"nodeType": "LdrToHdrMerge", "inputs": {"input": "{CameraInit_1.output}", "userNbBrackets": 9}},
        }
    });
    let project = Project::from_value(project).unwrap();
    let context = Context {
        cache_dir: out.to_str().unwrap().into(),
        ..Context::default()
    };
    let evaluation = evaluate(&project, builtin(), &context);
    let node = |name: &str| {
        let (_, node) = evaluation.iter().find(|(n, _)| n == name).unwrap();
        node.as_ref().unwrap().clone()
    };
    let brackets = |name: &str| {
        let node = node(name);
        let found = node.inputs.iter().find(|a| a.name == "nbBrackets").unwrap();
        found.value()
    };
    assert_eq!(brackets("LdrToHdrSampling_1"), 3);
    assert_eq!(
        brackets("LdrToHdrMerge_1"),
        3,
        "through another node's input"
    );
    // Set by the user: used, and passed on.
    assert_eq!(brackets("LdrToHdrMerge_2"), 9);
    let command = node("LdrToHdrMerge_2").command.unwrap();
    assert!(command.ends_with(" --nbBrackets 9"), "{command}");
    assert!(
        !node("LdrToHdrMerge_1")
            .command
            .unwrap()
            .contains("--nbBrackets")
    );
}
