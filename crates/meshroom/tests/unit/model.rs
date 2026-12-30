use super::*;

fn document(graph: &str) -> Document {
    let project = Project::parse(&format!(r#"{{"graph": {graph}}}"#)).unwrap();
    let source = Source::Pipeline {
        path: "test.mgt".into(),
        outputs: true,
    };
    Document::new(project, source, HashMap::new())
}

/// Every node type at once, as upstream saved them.
#[test]
fn opens_a_saved_project() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../meshroom-core/tests/data/all_nodes.mg");
    let document = Document::open(&path).unwrap();
    assert_eq!(document.nodes.len(), 338);
    assert_eq!(document.order.len(), 338);
    assert!(!document.edges.is_empty());
    assert_eq!(
        document.cache_dir,
        path.parent().map(|p| p.join("MeshroomCache"))
    );
    assert_eq!(document.title(), "all_nodes");
    assert_eq!(document.reload().unwrap().edges, document.edges);
}

#[test]
fn metadata_by_name() {
    let metadata = serde_json::json!({
        "Exif:LensMake": "Apple",
        "Exif:LensModel": "iPhone 7 back camera",
        "ICCProfile:model": "sRGB",
        "Make": "Apple",
        "Model": "iPhone 7",
        "Exif:FocalLength": "3.99",
        "Exif:FocalLengthIn35mmFilm": "28",
        "Exif:BodySerialNumber": "",
    });
    let view = Viewpoint {
        metadata: metadata.as_object().unwrap().clone(),
        ..Default::default()
    };
    assert_eq!(view.metadata("Model").as_deref(), Some("iPhone 7"));
    assert_eq!(view.metadata("make").as_deref(), Some("Apple"));
    assert_eq!(view.metadata("FocalLength").as_deref(), Some("3.99"));
    assert_eq!(
        view.metadata("FocalLengthIn35mmFilm").as_deref(),
        Some("28")
    );
    assert_eq!(view.metadata("BodySerialNumber"), None);
    assert_eq!(view.metadata("LensSerialNumber"), None);
}

#[test]
fn image_files_of_a_view() {
    let view = Viewpoint {
        view_id: 12,
        pose_id: 12,
        path: "/images/IMG_1.JPG".into(),
        ..Default::default()
    };
    let file = |template: &str| image_file(template, &view).map(|p| p.display().to_string());
    assert_eq!(file("/c/<VIEW_ID>.exr").unwrap(), "/c/12.exr");
    assert_eq!(file("/c/<FILESTEM>_x.png").unwrap(), "/c/IMG_1_x.png");
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let pattern = format!("{}/mo*.rs", here.display());
    assert!(file(&pattern).unwrap().ends_with("src/model.rs"));
    assert_eq!(file(&format!("{}/none*.rs", here.display())), None);
}

#[test]
fn files_of_the_3d_viewer() {
    for file in ["cameraInit.sfm", "sfm.USDA", "mesh.obj", "cloud.ply"] {
        assert!(is_scene(Path::new(file)), "{file}");
    }
    // Tracks, not a scene.
    for file in ["tracksFile.json", "matches.txt", "image.exr", "folder"] {
        assert!(!is_scene(Path::new(file)), "{file}");
    }
}

#[test]
fn output_nodes_of_a_template() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/outputs.mgt");
    for (document, nodes) in [
        (Document::open(&path).unwrap(), 2),
        (Document::from_pipeline(&path).unwrap(), 1),
    ] {
        assert_eq!(document.nodes.len(), nodes);
        assert_eq!(document.reload().unwrap().nodes.len(), nodes);
    }
}

#[test]
fn pins_and_edges() {
    let document = document(
        r##"{
            "CameraInit_1": {"nodeType": "CameraInit", "position": [1, 2]},
            "FeatureExtraction_1": {"nodeType": "FeatureExtraction",
                "inputs": {"input": "{CameraInit_1.output}"},
                "internalInputs": {"color": "#ff8000", "label": "Features"}},
            "FeatureMatching_1": {"nodeType": "FeatureMatching",
                "inputs": {"input": "{FeatureExtraction_1.input}",
                           "featuresFolders": ["{FeatureExtraction_1.output}",
                                               "{FeatureExtraction_1.output}"]},
                "internalInputs": {"flowInputs": ["{CameraInit_1.flowOutput}"]}},
            "Other_1": {"nodeType": "Unheard",
                "inputs": {"a": "{FeatureMatching_1.output}"}}
        }"##,
    );
    let [camera, extraction, matching, other] = &document.nodes[..] else {
        panic!("four nodes");
    };
    assert_eq!(camera.position, [1.0, 2.0]);
    assert_eq!(extraction.label, "Features");
    assert_eq!(extraction.color, Some([255, 128, 0]));
    assert!(other.result.is_err());
    assert_eq!(other.inputs.len(), 1);
    assert_eq!(document.title(), "New test project");
    assert!(document.cache_dir.is_none());
    assert_eq!(document.order, [0, 1, 2, 3]);
    assert_eq!(order(3, &[]), [0, 1, 2]);
    let backwards = |from, to| Edge {
        from: (from, Anchor::Node),
        to: (to, Anchor::Node),
        source: String::new(),
        target: String::new(),
    };
    assert_eq!(order(3, &[backwards(2, 1), backwards(1, 0)]), [2, 1, 0]);

    let pin = |pins: &[Pin], name: &str| pins.iter().position(|p| p.name == name).unwrap();
    let output = |node: &GraphNode, name: &str| Anchor::Output(pin(&node.outputs, name));
    let input = |node: &GraphNode, name: &str| Anchor::Input(pin(&node.inputs, name));
    let edge = |from, a, to, b| ((from, a), (to, b));
    let ends: Vec<_> = document.edges.iter().map(|e| (e.from, e.to)).collect();
    assert_eq!(
        ends,
        [
            edge(0, output(camera, "output"), 1, input(extraction, "input")),
            // From an input, which passes its value on.
            edge(1, input(extraction, "input"), 2, input(matching, "input")),
            edge(
                1,
                output(extraction, "output"),
                2,
                input(matching, "featuresFolders")
            ),
            edge(0, Anchor::Node, 2, Anchor::Node),
            edge(2, output(matching, "output"), 3, input(other, "a")),
        ]
    );
}
