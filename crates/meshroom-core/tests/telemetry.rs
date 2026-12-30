//! Computes the first nodes of the baseline's project with the port's programs, which report
//! to Meshroom while they run: hello, progress, samples and logs, and the statistics file
//! they write themselves.

use std::{collections::HashMap, fs, path::PathBuf, sync::mpsc, time::Duration};

use meshroom_core::{
    Context, Project, builtin,
    compute::{Computation, Event, Options, Outcome, plan},
    evaluate,
};

/// The project's `tmp`, or another one (a worktree's has no baseline).
fn root() -> PathBuf {
    std::env::var_os("ALICEVISION_TMP").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp"),
        PathBuf::from,
    )
}

/// Where Cargo put the port's binary and its `aliceVision_` links: the profile's folder,
/// which this test's binary is somewhere below.
fn port() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let link = format!(
        "aliceVision_featureExtraction{}",
        std::env::consts::EXE_SUFFIX
    );
    exe.ancestors()
        .find(|folder| folder.join(&link).exists())
        .map(PathBuf::from)
}

#[test]
#[ignore = "needs a project upstream computed and the port's programs built"]
fn the_ports_programs_report() {
    let (source, install) = (
        root().join("meshroom/projects/shots/shots.mg"),
        root().join("baseline/install"),
    );
    assert!(
        source.exists(),
        "needs upstream's project:\n    \
         baseline/meshroom.sh shots project tmp/datasets/monstree/mini6 SfMExpanding"
    );
    let bin = port().expect("the port's programs, which `cargo build` makes");
    let work = root().join("test-telemetry");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let path = work.join("shots.mg");
    fs::copy(&source, &path).unwrap();
    let project = Project::load(&path).unwrap();
    let share = install.join("share/aliceVision");
    let context = Context {
        cache_dir: project.cache_dir(&path).to_str().unwrap().into(),
        environment: HashMap::from([(
            "ALICEVISION_SENSOR_DB".into(),
            share.join("cameraSensors.db").to_str().unwrap().into(),
        )]),
        ..Context::default()
    };
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let mut all = vec![bin];
    all.extend(std::env::split_paths(&paths));
    // SAFETY: this test binary has one test, and nothing else reads it.
    unsafe { std::env::set_var("PATH", std::env::join_paths(all).unwrap()) };

    let target = ["FeatureExtraction_1".to_owned()];
    let nodes = plan(&project, builtin(), &context, &target, Options::default()).unwrap();
    let (sender, events) = mpsc::channel();
    let computation = Computation::start(
        project.clone(),
        builtin(),
        context.clone(),
        nodes,
        Options::default(),
        av_telemetry::Interval::Every(Duration::from_millis(500)),
        sender,
    );
    let mut reported = 0;
    let outcome = loop {
        match events.recv_timeout(Duration::from_secs(600)).unwrap() {
            Event::Done(outcome) => break outcome,
            Event::Reported => reported += 1,
            Event::Started(_) | Event::Changed => {}
        }
    };
    assert_eq!(outcome, Outcome::Finished);
    assert!(reported > 0);

    let telemetry = computation.telemetry.clone().expect("a listener");
    telemetry
        .with("FeatureExtraction_1", 0, |live| {
            assert!(live.greeted);
            assert_eq!(live.program, "aliceVision_featureExtraction");
            let progress = live.progress.as_ref().expect("progress");
            assert_eq!(progress.fraction, 1.0);
            assert_eq!(progress.steps[1].name, "Extract features");
            assert!(progress.steps[1].total > 0);
            assert!(!live.samples.is_empty());
            assert!(
                live.logs
                    .iter()
                    .any(|l| l.message.contains("features extracted"))
            );
        })
        .expect("FeatureExtraction reported");
    drop(computation);

    let evaluation: HashMap<_, _> = evaluate(&project, builtin(), &context)
        .into_iter()
        .collect();
    let node = evaluation["FeatureExtraction_1"].as_ref().unwrap();
    let statistics: serde_json::Value = serde_json::from_slice(
        &fs::read(PathBuf::from(&node.internal_folder).join("0.statistics")).unwrap(),
    )
    .unwrap();
    assert_eq!(statistics["fileVersion"], 2.0);
    assert!(statistics["process"]["duration"].as_f64().unwrap() > 0.0);
    let _ = fs::remove_dir_all(&work);
}
