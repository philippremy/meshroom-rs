//! Runs programs of a small library through the worker, by itself and as Meshroom does.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::mpsc,
    time::Duration,
};

use meshroom_core::{
    Context, Project,
    compute::{Computation, Event, Options, Outcome, plan},
    evaluate, plugins, registry,
};
use serde_json::json;

const WORKER: &str = env!("CARGO_BIN_EXE_meshroom-worker");

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/worker-test")
        .join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder.canonicalize().unwrap()
}

fn compile(kind: &str, source: &Path, to: &Path) {
    let rustc = env::var_os("RUSTC").unwrap_or("rustc".into());
    let status = Command::new(rustc)
        .args(["--edition", "2024", "--crate-type", kind, "-o"])
        .args([to, source])
        .status()
        .unwrap();
    assert!(status.success());
}

fn library(folder: &Path) -> PathBuf {
    let name = format!("{}Mine{}", env::consts::DLL_PREFIX, env::consts::DLL_SUFFIX);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/plugin.rs");
    let library = folder.join(name);
    compile("cdylib", &source, &library);
    library
}

fn work(library: &Path, arguments: &[&str]) -> Output {
    let mut command = Command::new(WORKER);
    command.arg(library).args(arguments).output().unwrap()
}

#[test]
fn a_librarys_programs_run() {
    let folder = folder("alone");
    let library = library(&folder);
    let code = |arguments: &[&str]| work(&library, arguments).status.code();

    let said = work(&library, &["say", "a b", "--ü", ""]);
    assert_eq!(said.status.code(), Some(0));
    let text = String::from_utf8(said.stdout).unwrap();
    assert_eq!(text.trim_end(), r#"library: ["a b", "--ü", ""]"#);
    assert_eq!(code(&["fail"]), Some(3));
    assert_eq!(code(&["other"]), Some(127));
    assert_eq!(code(&[]), Some(2));
    // Ended by a signal, on unix.
    assert_eq!(code(&["crash"]).is_none(), cfg!(unix));
    let file = String::from_utf8(work(&library, &["file"]).stdout).unwrap();
    assert_eq!(Path::new(file.trim_end()), library);

    // From the folder it is in.
    let name = library.file_name().unwrap();
    let mut command = Command::new(WORKER);
    let output = command.current_dir(&folder).arg(name).arg("file").output();
    let file = String::from_utf8(output.unwrap().stdout).unwrap();
    assert_eq!(Path::new(file.trim_end()), library);

    // No library, and one without the function: the system's own.
    for wrong in [folder.join("none"), PathBuf::from(WORKER)] {
        let output = work(&wrong, &["say"]);
        assert_eq!(output.status.code(), Some(126));
        assert!(String::from_utf8_lossy(&output.stderr).contains("cannot run a program of"));
    }
}

#[test]
fn meshroom_tries_the_library_first() {
    let root = folder("meshroom");
    let plugin = root.join("plugins/Mine");
    fs::create_dir_all(plugin.join("bin")).unwrap();
    fs::create_dir_all(plugin.join("nodes")).unwrap();
    library(&plugin.join("bin"));
    let description = r#"{"name": "Mine", "version": "1", "library": "Mine"}"#;
    fs::write(plugin.join("plugin.json"), description).unwrap();
    let source = root.join("executable.rs");
    fs::write(&source, r#"fn main() { println!("executable") }"#).unwrap();
    let programs = ["say", "fail", "backup", "nowhere"];
    for program in programs {
        let node = json!({
            "name": format!("Node{program}"), "version": "1.0", "kind": "commandLine",
            "mrNodeType": "COMMANDLINE", "commandLine": format!("{program} hello"),
            "size": {"static": 1}, "inputs": [], "outputs": []
        });
        let path = plugin.join(format!("nodes/{program}.json"));
        fs::write(path, node.to_string()).unwrap();
    }
    // An executable for one that the library has, and for one that it lacks.
    let first = plugin.join(format!("bin/say{}", env::consts::EXE_SUFFIX));
    compile("bin", &source, &first);
    fs::copy(
        &first,
        plugin.join(format!("bin/backup{}", env::consts::EXE_SUFFIX)),
    )
    .unwrap();

    // SAFETY: the other test reads no environment that this changes.
    unsafe {
        env::set_var("MESHROOM_PLUGINS_PATH", root.join("plugins"));
        env::set_var("MESHROOM_WORKER", WORKER);
    }
    assert_eq!(plugins::installed().failed, []);

    let compute = |program: &str| {
        let name = format!("Node{program}_1");
        let graph = json!({(name.as_str()): {
            "nodeType": format!("Node{program}"), "position": [0, 0], "inputs": {}
        }});
        let header = json!({
            "releaseVersion": "2025.1.0", "fileVersion": "2.0",
            "nodesVersions": {(format!("Node{program}")): "1.0"}
        });
        let path = root.join(format!("{program}.mg"));
        fs::write(&path, json!({"header": header, "graph": graph}).to_string()).unwrap();
        let project = Project::load(&path).unwrap();
        let context = Context {
            cache_dir: project.cache_dir(&path).to_str().unwrap().into(),
            ..Context::default()
        };
        let target = [name.clone()];
        let nodes = plan(&project, registry(), &context, &target, Options::default()).unwrap();
        let (sender, events) = mpsc::channel();
        let _computation = Computation::start(
            project.clone(),
            registry(),
            context.clone(),
            nodes,
            Options::default(),
            av_telemetry::Interval::Auto,
            sender,
        );
        let outcome = loop {
            if let Event::Done(outcome) = events.recv_timeout(Duration::from_secs(60)).unwrap() {
                break outcome;
            }
        };
        let evaluation = evaluate(&project, registry(), &context);
        let (_, node) = evaluation.iter().find(|(n, _)| *n == name).unwrap();
        let folder = Path::new(&node.as_ref().unwrap().internal_folder);
        let logs = ["0.log", "log"].map(|log| fs::read_to_string(folder.join(log)));
        let log = logs.into_iter().flatten().next();
        let log = log.unwrap_or_else(|| panic!("no log: {outcome:?}"));
        (matches!(outcome, Outcome::Finished), log)
    };
    let (finished, log) = compute("say");
    assert!(finished && log.contains(r#"library: ["hello"]"#), "{log}");
    // The library's own failure is the program's: nothing else is tried.
    let (finished, _) = compute("fail");
    assert!(!finished);
    let (finished, log) = compute("backup");
    assert!(finished && log.contains("executable"), "{log}");
    let (finished, _) = compute("nowhere");
    assert!(!finished);
}
