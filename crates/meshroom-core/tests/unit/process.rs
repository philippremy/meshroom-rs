use super::*;

const INTRINSIC: &str = r#"{"intrinsicId": "0", "width": "100", "height": "100",
        "sensorWidth": "4.89", "sensorHeight": "3.6675", "serialNumber": "s", "type": "pinhole",
        "offsetLocked": "false", "scaleLocked": "false", "distortionLocked": "false",
        "initializationMode": "estimated", "initialFocalLength": "4", "focalLength": "4",
        "pixelRatio": "1", "pixelRatioLocked": "true", "principalPoint": ["0", "0"],
        "distortionInitializationMode": "none", "distortionParams": ["0", "0", "0"],
        "undistortionOffset": ["0", "0"], "undistortionParams": "",
        "distortionType": "radialk3", "undistortionType": "none", "locked": "false"}"#;

fn view(id: u32, pose: Option<u32>, rig: Option<(u32, u32)>) -> String {
    let pose = pose.map_or(String::new(), |p| format!(r#""poseId": "{p}","#));
    let rig = rig.map_or(String::new(), |(r, s)| {
        format!(r#""rigId": "{r}", "subPoseId": "{s}", "isPoseIndependant": "false","#)
    });
    format!(
        r#"{{"viewId": "{id}", {pose} {rig} "intrinsicId": "0",
                "path": "/i/{id}.jpg", "width": "100", "height": "100", "metadata": {{}}}}"#
    )
}

fn pose(rotation: [f64; 9], center: [f64; 3]) -> String {
    format!(r#"{{"rotation": {rotation:?}, "center": {center:?}}}"#)
}

const TURNED: [f64; 9] = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const SAME: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// Two views on a rig turned about z, one on its own, one without pose.
fn scene(folder: &Path, name: &str, poses: bool, status: &str) -> PathBuf {
    let views = [
        view(1, Some(10), Some((0, 0))),
        view(2, Some(10), Some((0, 1))),
        view(3, Some(20), None),
        view(4, None, None),
    ];
    let poses = if poses {
        format!(
            r#"[{{"poseId": "10", "pose": {{"transform": {}, "locked": "1"}}}},
                    {{"poseId": "20", "pose": {{"transform": {}}}}}]"#,
            pose(TURNED, [1.0, 2.0, 3.0]),
            pose(SAME, [5.0, 5.0, 5.0])
        )
    } else {
        "[]".into()
    };
    // Seen by a view with a camera and one without; by the latter alone.
    let observation = |view: u32| {
        format!(r#"{{"observationId": "{view}", "featureId": "0", "x": ["1", "2"], "scale": "1"}}"#)
    };
    let landmark = |id: u32, views: &[u32]| {
        let observations: Vec<String> = views.iter().map(|&v| observation(v)).collect();
        format!(
            r#"{{"landmarkId": "{id}", "descType": "sift", "color": ["1", "2", "3"],
                    "X": ["0", "0", "1"], "observations": [{}]}}"#,
            observations.join(",")
        )
    };
    let structure = format!("[{}, {}]", landmark(1, &[1, 4]), landmark(2, &[4]));
    let text = format!(
        r#"{{"version": ["1", "2", "14"], "views": [{}], "intrinsics": [{INTRINSIC}],
                "structure": {structure}, "poses": {poses}, "rigs": [{{"rigId": "0", "subPoses": [
                    {{"status": "{status}", "pose": {}}},
                    {{"status": "{status}", "pose": {}}}]}}]}}"#,
        views.join(","),
        pose(SAME, [0.0, 0.0, 0.0]),
        pose(SAME, [1.0, 0.0, 0.0]),
    );
    let path = folder.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/test-process")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn poses_flattened() {
    let dir = folder("flatten");
    let mut data = av_sfmdata::load(&scene(&dir, "in.sfm", true, "estimated")).unwrap();
    flatten(&mut data);
    save(&data, &dir.join("out.sfm")).unwrap();
    let data = av_sfmdata::load(&dir.join("out.sfm")).unwrap();
    assert!(data.rigs.is_empty());
    assert!(data.views.values().all(|v| v.rig.is_none()));
    assert_eq!(Vec::from_iter(data.poses.keys().copied()), [1, 2, 3]);
    assert_eq!(data.views[&4].pose, Some(4));
    // The rig's pose and flags, and for the second view its place in the rig:
    // one unit along the rig's x, which is the world's -y.
    let rig = &data.poses[&1];
    assert!(rig.locked);
    assert_eq!(rig.pose.center, nalgebra::Vector3::new(1.0, 2.0, 3.0));
    let second = &data.poses[&2].pose;
    assert_eq!(second.rotation, rig.pose.rotation);
    assert!((second.center - nalgebra::Vector3::new(1.0, 1.0, 3.0)).norm() < 1e-12);
    assert_eq!(
        data.poses[&3].pose.center,
        nalgebra::Vector3::new(5.0, 5.0, 5.0)
    );
}

#[test]
fn rig_applied() {
    let dir = folder("rig");
    let input = scene(&dir, "in.sfm", false, "uninitialized");
    let calibrated = scene(&dir, "rig.sfm", true, "estimated");
    let mut data = av_sfmdata::load(&input).unwrap();
    // As many sub-poses as views, as upstream wants.
    data.views.retain(|&id, _| id <= 2);
    let rig = av_sfmdata::load(&calibrated).unwrap();
    apply_rig(&mut data, rig.clone()).unwrap();
    assert_eq!(
        data.poses[&2].pose.center,
        nalgebra::Vector3::new(1.0, 0.0, 0.0)
    );
    assert_eq!(data.views[&2].pose, Some(2));
    assert!(data.views.values().all(|v| v.rig.is_none()));

    let mut uncalibrated = rig.clone();
    uncalibrated.rigs.get_mut(&0).unwrap().sub_poses[1].status = SubPoseStatus::Uninitialized;
    let mut data = av_sfmdata::load(&input).unwrap();
    data.views.retain(|&id, _| id <= 2);
    assert_eq!(
        apply_rig(&mut data.clone(), uncalibrated),
        Err("Rig is not calibrated".into())
    );
    let mut all = av_sfmdata::load(&input).unwrap();
    assert_eq!(
        apply_rig(&mut all, rig),
        Err("Invalid number of views".into())
    );
}

/// Through the node: views with a camera, against `poseCompletion`.
#[test]
fn sfm_checked() {
    let dir = folder("checking");
    let input = scene(&dir, "in.sfm", true, "estimated");
    let check = |completion: f64| {
        let project = crate::Project::parse(&format!(
            r#"{{"header": {{}}, "graph": {{"SfMChecking_1": {{"nodeType": "SfMChecking",
                    "inputs": {{"input": {:?}, "poseCompletion": {completion}}}}}}}}}"#,
            input.to_str().unwrap()
        ))
        .unwrap();
        let context = crate::Context {
            cache_dir: dir.join("cache").to_str().unwrap().into(),
            ..crate::Context::default()
        };
        let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
        let node = node.unwrap();
        assert!(ported(&node));
        let mut log = Vec::new();
        let result = run(&node, 0, &mut log);
        (
            result,
            String::from_utf8(log).unwrap(),
            path(&node, "output").unwrap(),
        )
    };
    // Three of the four views have a camera.
    let (result, log, output) = check(75.0);
    assert_eq!(result, Ok(()), "{log}");
    assert!(
        log.contains("[info] Percentage of reconstructed views: 75.0"),
        "{log}"
    );
    assert_eq!(av_sfmdata::load(&output).unwrap().views.len(), 4);
    std::fs::remove_file(&output).unwrap();
    let (result, log, output) = check(80.0);
    assert_eq!(result, Err("Expected 80.0, got 75.0.".into()));
    assert!(log.contains("[error] Percentage of reconstructed views is insufficient."));
    assert!(!output.exists());
}

/// Through the node: the views split, each part without what it does
/// not use.
#[test]
fn sfm_filtered() {
    let dir = folder("filter");
    let input = scene(&dir, "in.sfm", true, "estimated");
    let project = crate::Project::parse(&format!(
        r#"{{"header": {{}}, "graph": {{"SfMFilter_1": {{"nodeType": "SfMFilter",
                "inputs": {{"inputFile": {:?}, "expression": "id <= 2 or contains(path, '/4.')"}}}}}}}}"#,
        input.to_str().unwrap()
    ))
    .unwrap();
    let context = crate::Context {
        cache_dir: dir.join("cache").to_str().unwrap().into(),
        ..crate::Context::default()
    };
    let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
    let node = node.unwrap();
    let mut log = Vec::new();
    let result = run(&node, 0, &mut log);
    let log = String::from_utf8(log).unwrap();
    assert_eq!(result, Ok(()), "{log}");
    assert!(log.contains("[info] 3/4 views selected."), "{log}");
    assert!(log.contains("[info] - contains\n"), "{log}");
    let part = |name: &str| av_sfmdata::load(&path(&node, name).unwrap()).unwrap();
    let selected = part("outputSfMData_selected");
    assert_eq!(Vec::from_iter(selected.views.keys().copied()), [1, 2, 4]);
    assert_eq!(Vec::from_iter(selected.poses.keys().copied()), [10]);
    assert_eq!(selected.rigs.len(), 1);
    // Observations by views without a camera go, and landmarks left without any.
    assert_eq!(Vec::from_iter(selected.landmarks.keys().copied()), [1]);
    assert_eq!(
        Vec::from_iter(selected.landmarks[&1].observations.keys().copied()),
        [1]
    );
    let unselected = part("outputSfMData_unselected");
    assert_eq!(Vec::from_iter(unselected.views.keys().copied()), [3]);
    assert_eq!(Vec::from_iter(unselected.poses.keys().copied()), [20]);
    assert_eq!(unselected.intrinsics.len(), 1);
    assert!(unselected.landmarks.is_empty());
}

/// Runs a node of a type on the test scene with these inputs.
fn run_node(dir: &Path, node_type: &str, inputs: &str) -> (Result<(), String>, String, PathBuf) {
    let project = crate::Project::parse(&format!(
        r#"{{"header": {{}}, "graph": {{"{node_type}_1": {{"nodeType": "{node_type}",
                "inputs": {inputs}}}}}}}"#
    ))
    .unwrap();
    let context = crate::Context {
        cache_dir: dir.join("cache").to_str().unwrap().into(),
        ..crate::Context::default()
    };
    let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
    let node = node.unwrap();
    let mut log = Vec::new();
    let result = run(&node, 0, &mut log);
    (
        result,
        String::from_utf8(log).unwrap(),
        path(&node, "output").unwrap(),
    )
}

#[test]
fn intrinsic_edited() {
    let dir = folder("intrinsics");
    let input = scene(&dir, "in.sfm", true, "estimated");
    let input = format!("{:?}", input.to_str().unwrap());
    // The sensor twice as wide, the focal length twice as long: the same
    // focal length in pixels, 4 mm over 4.89 for 100 pixels.
    let (result, log, output) = run_node(
        &dir,
        "IntrinsicsEditing",
        &format!(
            r#"{{"input": {input}, "sensorWidth": 9.78, "focalLength": 8.0,
                    "principalPoint": {{"x": 2.5}}, "focalLengthLocked": "lock",
                    "intrinsicLocked": "unlock"}}"#
        ),
    );
    assert_eq!(result, Ok(()), "{log}");
    assert!(
        log.contains("[info] Focal length (mm): 4.0 -> 8.0"),
        "{log}"
    );
    assert!(
        log.contains("[info] Focal length locked: False -> True"),
        "{log}"
    );
    let data = av_sfmdata::load(&output).unwrap();
    let intrinsic = &data.intrinsics[&0];
    let pixels = 8.0 * 100.0 / 9.78;
    assert_eq!(intrinsic.scale, Vector2::new(pixels, pixels));
    assert_eq!(intrinsic.initial_scale, intrinsic.scale);
    assert_eq!(intrinsic.offset, Vector2::new(2.5, 0.0));
    assert_eq!(intrinsic.sensor_width, 9.78);
    assert!(intrinsic.scale_locked && !intrinsic.locked);
    assert!((intrinsic.focal_length() - 8.0).abs() < 1e-12);

    let (result, ..) = run_node(
        &dir,
        "IntrinsicsEditing",
        &format!(r#"{{"input": {input}, "focalLength": -5.0}}"#),
    );
    assert_eq!(
        result,
        Err("Invalid value for focalLength: -5.0 (must be positive).".into())
    );
    let (result, ..) = run_node(
        &dir,
        "IntrinsicsEditing",
        &format!(r#"{{"input": {input}, "cameraType": "equidistant"}}"#),
    );
    assert_eq!(
        result,
        Err("The input intrinsic 0 is of type 'pinhole', but the selected camera type is 'equidistant'.".into())
    );
}

/// With a stand-in for ExifTool that lists what it is given.
#[cfg(unix)]
#[test]
fn metadata_extracted() {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder("metadata");
    let input = scene(&dir, "in.sfm", true, "estimated");
    let exiftool = dir.join("exiftool");
    std::fs::write(
        &exiftool,
        "#!/bin/sh\nprintf 'ExifTool Version Number : 13.0\\nMake : Ap:ple\\nArgs : %s\\n' \"$*\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&exiftool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let project = crate::Project::parse(&format!(
        r#"{{"header": {{}}, "graph": {{"ExtractMetadata_1": {{"nodeType": "ExtractMetadata",
                "inputs": {{"input": {:?}, "insertInSfm": true, "keepFilename": true,
                            "arguments": "-a 'two words'"}}}}}}}}"#,
        input.to_str().unwrap()
    ))
    .unwrap();
    let context = crate::Context {
        cache_dir: dir.join("cache").to_str().unwrap().into(),
        ..crate::Context::default()
    };
    let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
    let node = node.unwrap();
    let mut log = Vec::new();
    let result = extract_metadata(&node, &mut Log(&mut log), exiftool.to_str().unwrap());
    let log = String::from_utf8(log).unwrap();
    assert_eq!(result, Ok(()), "{log}");
    let output = path(&node, "output").unwrap();
    let listed = std::fs::read_to_string(output.join("3.txt")).unwrap();
    assert_eq!(
        listed,
        "ExifTool Version Number : 13.0\nMake : Ap:ple\nArgs : -a two words /i/3.jpg\n"
    );
    let data = av_sfmdata::load(&output.join("in.sfm")).unwrap();
    let metadata = &data.views[&3].image.metadata;
    assert_eq!(metadata["ExifTool:Make"], "Ap:ple");
    assert_eq!(metadata["ExifTool:Args"], "-a two words /i/3.jpg");
    assert!(!metadata.contains_key("ExifTool:ExifTool Version Number"));
    assert!(log.contains("[info] Metadata extraction end"));
}

/// Runs `CopyFiles` on these inputs.
fn copy(dir: &Path, inputs: &[&str], output: &Path) -> (Result<(), String>, String) {
    let inputs: Vec<PathBuf> = inputs.iter().map(|i| dir.join(i)).collect();
    let project = crate::Project::parse(
        &json!({"header": {}, "graph": {"CopyFiles_1": {"nodeType": "CopyFiles",
            "inputs": {"inputFiles": inputs, "output": output}}}})
        .to_string(),
    )
    .unwrap();
    let context = crate::Context {
        cache_dir: dir.join("cache").to_str().unwrap().into(),
        ..crate::Context::default()
    };
    let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
    let node = node.unwrap();
    assert!(ported(&node));
    let mut log = Vec::new();
    let result = run(&node, 0, &mut log);
    (result, String::from_utf8(log).unwrap())
}

#[test]
fn files_copied() {
    let dir = folder("copy");
    std::fs::create_dir_all(dir.join("in/sub")).unwrap();
    for name in [
        "in/mesh.obj",
        "in/t_1001.exr",
        "in/t_1002.exr",
        "in/t.mtl",
        "in/sub/a",
    ] {
        std::fs::write(dir.join(name), name).unwrap();
    }
    let read = |path: &str| std::fs::read_to_string(dir.join(path)).unwrap();
    let list = |path: &str| {
        let mut names: Vec<_> = std::fs::read_dir(dir.join(path))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };

    // Files and patterns, into a folder that is made; what is missing is told.
    let out = dir.join("new/out");
    let (result, log) = copy(&dir, &["in/mesh.obj", "in/t_*.exr", "in/none"], &out);
    assert_eq!(result, Ok(()), "{log}");
    assert_eq!(list("new/out"), ["mesh.obj", "t_1001.exr", "t_1002.exr"]);
    assert_eq!(read("new/out/t_1002.exr"), "in/t_1002.exr");
    assert!(log.contains("[warning] Nothing found at"), "{log}");

    // What a folder contains, over what is there.
    std::fs::write(dir.join("in/mesh.obj"), "changed").unwrap();
    assert_eq!(copy(&dir, &["in"], &out).0, Ok(()));
    assert_eq!(
        list("new/out"),
        ["mesh.obj", "sub", "t.mtl", "t_1001.exr", "t_1002.exr"]
    );
    assert_eq!(read("new/out/mesh.obj"), "changed");
    assert_eq!(read("new/out/sub/a"), "in/sub/a");

    // Nothing is lost by copying onto itself, into itself or over another input.
    assert!(copy(&dir, &["in/mesh.obj"], &dir.join("in")).0.is_err());
    assert_eq!(read("in/mesh.obj"), "changed");
    assert!(copy(&dir, &["in"], &dir.join("in/sub/deep")).0.is_err());
    let (result, _) = copy(&dir, &["in/mesh.obj", "new/out/mesh.obj"], &dir.join("two"));
    assert!(result.unwrap_err().contains("would both be copied"));

    assert!(copy(&dir, &["in/none"], &out).0.is_err());
    assert_eq!(copy(&dir, &[], &out).0, Ok(()));
    assert_eq!(copy(&dir, &["in"], Path::new("")).0, Ok(()));
}

#[test]
fn wildcards() {
    let matches = |pattern: &str, name: &str| wildcard(pattern).unwrap().is_match(name);
    assert!(matches("t_*.exr", "t_1001.exr"));
    assert!(!matches("t_*.exr", "t_1001xexr"));
    assert!(matches("a?c", "a\u{e9}c") && !matches("a?c", "ac"));
    assert!(matches("[a-c]1", "b1") && !matches("[!a-c]1", "b1"));
    assert!(matches("[]x]1", "]1") && matches("[!]]1", "x1"));
    assert!(matches("a[b", "a[b"));
}

/// Every node that is Python code is computed here, but for those named.
#[test]
fn python_nodes_ported() {
    let missing: Vec<&str> = crate::builtin()
        .iter()
        .filter(|t| t.mr_node_type == crate::desc::MrNodeType::Node)
        .filter(|t| process(&t.name).is_none())
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(missing, ["SketchfabUpload"]);
}
