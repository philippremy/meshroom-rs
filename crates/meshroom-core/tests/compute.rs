//! Computes the first nodes of the project upstream computed on the baseline
//! (see `upstream.rs`), in a copy of it, with the baseline's programs, and
//! compares what was written with what upstream wrote.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

use meshroom_core::{
    Context, Project, Status, builtin,
    compute::{ChunkStatus, Computation, Event, Options, Outcome, plan},
    evaluate, node_status,
};

/// The project's `tmp`, or another one (a worktree's has no baseline).
fn root() -> PathBuf {
    std::env::var_os("ALICEVISION_TMP").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp"),
        PathBuf::from,
    )
}

fn status(folder: &Path, file: &str) -> ChunkStatus {
    serde_json::from_slice(&fs::read(folder.join(file)).unwrap()).unwrap()
}

#[test]
#[ignore = "needs upstream's build and a project it computed"]
fn computes_as_upstream() {
    let (source, install) = (
        root().join("meshroom/projects/shots/shots.mg"),
        root().join("baseline/install"),
    );
    assert!(
        source.exists() && install.join("bin/aliceVision_cameraInit").exists(),
        "needs upstream's build (baseline/README.md) and its project:\n    \
         baseline/meshroom.sh shots project tmp/datasets/monstree/mini6 SfMExpanding"
    );
    let work = root().join("test-compute");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let path = work.join("shots.mg");
    fs::copy(&source, &path).unwrap();
    let project = Project::load(&path).unwrap();
    let cache = project.cache_dir(&path);
    let share = install.join("share/aliceVision");
    let context = Context {
        cache_dir: cache.to_str().unwrap().into(),
        environment: HashMap::from([
            (
                "ALICEVISION_SENSOR_DB".into(),
                share.join("cameraSensors.db").to_str().unwrap().into(),
            ),
            (
                "ALICEVISION_VOCTREE".into(),
                share
                    .join("vlfeat_K80L3.SIFT.tree")
                    .to_str()
                    .unwrap()
                    .into(),
            ),
            ("ALICEVISION_LENS_PROFILE_INFO".into(), String::new()),
        ]),
        ..Context::default()
    };
    // The programs are found as upstream finds them, on the path.
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let mut all = vec![install.join("bin")];
    all.extend(std::env::split_paths(&paths));
    // SAFETY: this test binary has one test, and nothing else reads it.
    unsafe {
        std::env::set_var("PATH", std::env::join_paths(all).unwrap());
        std::env::set_var("ALICEVISION_ROOT", &install);
    }

    let target = ["FeatureExtraction_1".to_owned()];
    let nodes = plan(&project, builtin(), &context, &target, Options::default()).unwrap();
    assert_eq!(nodes, ["CameraInit_1", "FeatureExtraction_1"]);

    let (sender, events) = mpsc::channel();
    let computation = Computation::start(
        project.clone(),
        builtin(),
        context.clone(),
        nodes,
        Options::default(),
        av_telemetry::Interval::Auto,
        sender,
    );
    let outcome = loop {
        match events.recv_timeout(Duration::from_secs(600)).unwrap() {
            Event::Done(outcome) => break outcome,
            Event::Started(_) | Event::Changed | Event::Reported => {}
        }
    };
    drop(computation);
    assert_eq!(outcome, Outcome::Finished);

    // The same folders, command lines and results as upstream's.
    let upstream = source.parent().unwrap().join("MeshroomCache");
    let evaluation: HashMap<_, _> = evaluate(&project, builtin(), &context)
        .into_iter()
        .collect();
    for (name, result) in [
        ("CameraInit_1", "cameraInit.sfm"),
        ("FeatureExtraction_1", "0.status"),
    ] {
        let node = evaluation[name].as_ref().unwrap();
        let ours = Path::new(&node.internal_folder);
        assert_eq!(node_status(ours).status, Status::Success, "{name}");
        let theirs = upstream.join(&node.desc.name).join(&node.uid);
        assert!(theirs.exists(), "{name}: another folder than upstream's");
        let (a, b) = (status(ours, "0.status"), status(&theirs, "0.status"));
        // Where the project was when upstream computed it.
        let before = b.command_line.split_once("/MeshroomCache").unwrap().0;
        let was = &before[before.rfind('"').unwrap() + 1..];
        let old_tmp = was.strip_suffix("/meshroom/projects/shots").unwrap();
        let expected = (b.command_line.replace(was, work.to_str().unwrap()))
            .replace(old_tmp, root().to_str().unwrap());
        assert_eq!(a.command_line, expected, "{name}");
        assert_eq!(
            (a.status.as_str(), a.exec_mode.as_str()),
            ("SUCCESS", "LOCAL")
        );
        assert!(ours.join(result).exists(), "{name}: {result}");
        // Upstream's programs do not report: they are sampled from outside.
        let statistics: serde_json::Value =
            serde_json::from_slice(&fs::read(ours.join("0.statistics")).unwrap()).unwrap();
        assert_eq!(statistics["fileVersion"], 2.0, "{name}");
    }
    // CameraInit gives the same views as upstream's.
    let views = |folder: &Path| {
        let data: serde_json::Value =
            serde_json::from_slice(&fs::read(folder.join("cameraInit.sfm")).unwrap()).unwrap();
        data["views"].clone()
    };
    let camera = evaluation["CameraInit_1"].as_ref().unwrap();
    assert_eq!(
        views(Path::new(&camera.internal_folder)),
        views(&upstream.join("CameraInit").join(&camera.uid))
    );
    // Computed nodes are left out of the next plan.
    let again = plan(&project, builtin(), &context, &target, Options::default()).unwrap();
    assert!(again.is_empty(), "{again:?}");
}
