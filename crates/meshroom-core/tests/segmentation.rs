//! Computes the segmentation plugin's nodes and what uses their masks, through Meshroom's engine.
//! Needs a GPU, the camera RAW test images in `tmp/datasets/raw`, the port's links, the plugin
//! as `cargo bundler plugins` makes it and the model: set `RDS_SAM3_MODEL_PATH` to its folder.

use std::{collections::HashMap, fs, path::PathBuf, process::Command, sync::mpsc, time::Duration};

use meshroom_core::{
    Context, Project,
    compute::{Computation, Event, Options, Outcome, plan},
    evaluate, plugins, registry,
};
use serde_json::json;

fn port() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let link = format!("aliceVision_exportImages{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .find(|folder| folder.join(&link).exists())
        .map(PathBuf::from)
}

#[test]
#[ignore = "needs a GPU, camera RAW images, and the segmentation plugin with its model"]
fn the_plugins_masks_are_used() {
    let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp")
        .canonicalize()
        .unwrap();
    let images = tmp.join("datasets/raw");
    let (built, model) = (tmp.join("bundle/plugins"), "RDS_SAM3_MODEL_PATH");
    let bin = port().expect("the port's programs, which `cargo build` makes");
    let model_path = std::env::var(model).expect("RDS_SAM3_MODEL_PATH");
    assert!(images.is_dir(), "no {}", images.display());
    assert!(built.is_dir(), "no plugin: run `cargo bundler plugins`");
    let work = tmp.join("test-segmentation");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(work.join("images")).unwrap();
    // Camera RAW, so that the plugin reads those too.
    for name in ["D750.NEF", "EOS_R6.CR3", "X_T3.RAF"] {
        fs::hard_link(images.join(name), work.join("images").join(name)).unwrap();
    }
    let scene = work.join("scene.sfm");
    let made = Command::new(bin.join("aliceVision_cameraInit"))
        .arg("--imageFolder")
        .arg(work.join("images"))
        .arg("--output")
        .arg(&scene)
        .args(["--defaultFieldOfView", "45", "--allowSingleView", "1"])
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );

    let paths = std::env::var_os("PATH").unwrap_or_default();
    let mut all = vec![bin];
    all.extend(std::env::split_paths(&paths));
    // SAFETY: this test binary has one test, and nothing else reads them.
    unsafe {
        std::env::set_var("PATH", std::env::join_paths(all).unwrap());
        std::env::set_var("MESHROOM_PLUGINS_PATH", &built);
        // The one built with the plugin.
        let worker = format!("release/meshroom-worker{}", std::env::consts::EXE_SUFFIX);
        std::env::set_var("MESHROOM_WORKER", tmp.join("../target").join(worker));
        std::env::set_var(
            "ALICEVISION_OCIO",
            tmp.join("../plugins/alicevision/data/config.ocio"),
        );
    }
    assert_eq!(plugins::installed().failed, []);
    let node = registry().get("ImageSegmentationSam3").expect("the plugin");

    // The template that follows cars through a video has the node.
    let template = tmp.join("../tools/bundler/data/templates/cameraTrackingLidar.mgt");
    let template = Project::load(&template).unwrap();
    let nodes: HashMap<_, _> = evaluate(&template, registry(), &Context::default())
        .into_iter()
        .collect();
    assert!(nodes["VideoSegmentationSam3_1"].is_ok());

    let path = work.join("project.mg");
    let graph = json!({
        "ImageSegmentationSam3_1": {
            "nodeType": "ImageSegmentationSam3", "position": [0, 0],
            "inputs": {
                "input": scene, "prompt": "ball\nsculpture\n\nplush toy", "maskInvert": true
            }
        },
        "VideoSegmentationSam3_1": {
            "nodeType": "VideoSegmentationSam3", "position": [0, 100],
            "inputs": {"input": scene, "prompt": "ball", "combineFwdAndBwdSeg": true}
        },
        "ExportImages_1": {
            "nodeType": "ExportImages", "position": [200, 0],
            "inputs": {
                "input": scene, "target": scene, "maskExtension": "exr",
                "masksFolders": ["{ImageSegmentationSam3_1.output}"]
            }
        }
    });
    let header = json!({
        "releaseVersion": "2025.1.0", "fileVersion": "2.0",
        "nodesVersions": {
            "ImageSegmentationSam3": node.version, "VideoSegmentationSam3": "2.0",
            "ExportImages": "1.1"
        },
    });
    let text = json!({"header": header, "graph": graph}).to_string();
    fs::write(&path, text).unwrap();
    let project = Project::load(&path).unwrap();
    let context = Context {
        cache_dir: project.cache_dir(&path).to_str().unwrap().into(),
        environment: HashMap::from([(model.into(), model_path)]),
        ..Context::default()
    };
    let target = ["ExportImages_1", "VideoSegmentationSam3_1"].map(str::to_owned);
    let nodes = plan(&project, registry(), &context, &target, Options::default()).unwrap();
    let mut sorted = nodes.clone();
    sorted.sort();
    let expected = [
        "ExportImages_1",
        "ImageSegmentationSam3_1",
        "VideoSegmentationSam3_1",
    ];
    assert_eq!(sorted, expected);
    let (sender, events) = mpsc::channel();
    let computation = Computation::start(
        project.clone(),
        registry(),
        context.clone(),
        nodes,
        Options::default(),
        av_telemetry::Interval::Auto,
        sender,
    );
    let outcome = loop {
        if let Event::Done(outcome) = events.recv_timeout(Duration::from_secs(600)).unwrap() {
            break outcome;
        }
    };
    let evaluation: HashMap<_, _> = evaluate(&project, registry(), &context)
        .into_iter()
        .collect();
    let folder = |name: &str| PathBuf::from(&evaluation[name].as_ref().unwrap().internal_folder);
    let log = fs::read_to_string(folder("ImageSegmentationSam3_1").join("0.log")).unwrap();
    println!("{log}");
    assert_eq!(outcome, Outcome::Finished);
    let telemetry = computation.telemetry.clone().expect("a listener");
    telemetry
        .with("ImageSegmentationSam3_1", 0, |live| {
            assert_eq!(live.program, "imageSegmentationSam3");
            assert_eq!(live.progress.as_ref().expect("progress").fraction, 1.0);
        })
        .expect("the plugin reported");
    for name in ["D750", "EOS_R6", "X_T3"] {
        let mask = folder("ImageSegmentationSam3_1").join(format!("{name}.exr"));
        assert!(mask.is_file(), "{name}");
        for file in [format!("{name}.exr"), format!("colorMask_{name}.png")] {
            let mask = folder("VideoSegmentationSam3_1").join(&file);
            assert!(mask.is_file(), "{file}");
        }
    }
    let exported = fs::read_dir(folder("ExportImages_1")).unwrap().flatten();
    let images = exported.filter(|e| e.path().extension().is_some_and(|e| e == "exr"));
    assert_eq!(images.count(), 3);
}
