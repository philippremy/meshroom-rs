use super::*;

const NODE: &str = r#"{"name": "Mine", "version": "1.0", "kind": "commandLine",
        "mrNodeType": "COMMANDLINE", "commandLine": "mine {allParams}",
        "inputs": [], "outputs": []}"#;

fn plugin(root: &Path, folder: &str, description: &str, node: &str) -> PathBuf {
    let folder = root.join(folder);
    fs::create_dir_all(folder.join("nodes")).unwrap();
    fs::write(folder.join(DESCRIPTION), description).unwrap();
    fs::write(folder.join("nodes/Mine.json"), node).unwrap();
    folder
}

fn scratch(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/meshroom-test/plugins")
        .join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn plugins_add_nodes() {
    let root = scratch("add");
    plugin(&root, "a", r#"{"name": "A", "version": "1"}"#, NODE);
    // The same again, as if it came with Meshroom.
    plugin(&root, "b", r#"{"name": "A", "version": "0"}"#, NODE);
    plugin(&root, "c", r#"{"name": "C", "version": "1"}"#, NODE);
    let own = NODE.replace("Mine", "CameraInit");
    plugin(&root, "d", r#"{"name": "D", "version": "1"}"#, &own);
    plugin(&root, "e", "{", NODE);
    let found = find([root.clone(), root.join("none")].into_iter());
    assert_eq!(found.loaded.len(), 1);
    assert_eq!(found.loaded[0].version, "1");
    let failed: Vec<_> = found.failed.iter().map(|f| f.1.as_str()).collect();
    assert_eq!(failed.len(), 3, "{failed:?}");
    assert_eq!(failed[0], "there is a node type Mine already");
    assert_eq!(failed[1], "there is a node type CameraInit already");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn programs_are_tried_in_order() {
    let root = scratch("programs");
    let description = r#"{"name": "A", "version": "1", "library": "Mine"}"#;
    let own = plugin(&root, "own", description, NODE);
    // One that is a macOS bundle, and has programs for others.
    let bundle = root.join("Other.bundle/Contents");
    let [data, code] = [bundle.join("Resources"), bundle.join("MacOS")];
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&code).unwrap();
    let description = r#"{"name": "B", "version": "1", "library": "Other",
            "programs": "other_", "variables": {"DATA": "data.txt"}}"#;
    fs::write(data.join(DESCRIPTION), description).unwrap();
    let found = find([root.clone()].into_iter());
    assert_eq!((found.loaded.len(), found.failed.len()), (2, 0));

    let node = found.loaded.iter().find_map(|p| p.nodes.first()).unwrap();
    let worker = Path::new("/worker");
    let launches = |node, name| launches_of(&found.loaded, Some(worker), node, name);
    let on_path = |name: &str| Launch::Executable(name.into());
    assert_eq!(launches(node, "mine"), [on_path("mine")]);

    let suffix = env::consts::EXE_SUFFIX;
    let executable = own.join("bin").join(format!("mine{suffix}"));
    let (prefix, extension) = (env::consts::DLL_PREFIX, env::consts::DLL_SUFFIX);
    let library = own.join("bin").join(format!("{prefix}Mine{extension}"));
    fs::create_dir_all(own.join("bin")).unwrap();
    fs::write(&executable, "").unwrap();
    fs::write(&library, "").unwrap();
    fs::write(code.join("Other"), "").unwrap();
    let from = |library: PathBuf| Launch::Library {
        worker: worker.to_owned(),
        library,
    };
    assert_eq!(
        launches(node, "mine"),
        [
            from(library.clone()),
            Launch::Executable(executable.clone()),
            on_path("mine")
        ]
    );
    // Without a worker, the executable is left.
    assert_eq!(
        launches_of(&found.loaded, None, node, "mine"),
        [Launch::Executable(executable), on_path("mine")]
    );
    let builtin = builtin().get("CameraInit").unwrap();
    assert_eq!(launches(builtin, "mine"), [on_path("mine")]);
    let other = from(code.join("Other"));
    assert_eq!(
        launches(builtin, "other_a"),
        [other.clone(), on_path("other_a")]
    );
    assert_eq!(
        launches(node, "other_a"),
        [from(library), other.clone(), on_path("other_a")]
    );
    assert_eq!(launches(builtin, "../other_a"), [on_path("../other_a")]);

    assert!(other.failed_to_start(Some(126)) && other.failed_to_start(Some(127)));
    assert!(!other.failed_to_start(Some(1)) && !other.failed_to_start(None));
    assert!(!on_path("mine").failed_to_start(Some(127)));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_plugins_files_are_in_it() {
    let root = scratch("files");
    for (extra, good) in [
        (r#""library": "../Mine""#, false),
        (r#""programs": """#, false),
        (r#""variables": {"A": "../a"}"#, false),
        (r#""variables": {"A": "/a"}"#, false),
        (r#""variables": {"A": "data/a"}"#, true),
    ] {
        let description = format!(r#"{{"name": "A", "version": "1", {extra}}}"#);
        let folder = plugin(&root, "a", &description, NODE);
        assert_eq!(load(&folder).is_ok(), good, "{extra}");
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn downloads_stay_in_their_folder() {
    let root = scratch("downloads");
    let description = |folder: &str, file: &str, url: &str| {
        format!(
            r#"{{"name": "A", "version": "1", "downloads": [{{"name": "M", "purpose": "",
                "variable": "MODEL", "folder": "{folder}", "license": {{"name": "L",
                "file": "license.txt"}}, "files": [{{"file": "{file}", "url": "{url}",
                "sha256": "", "size": 1}}]}}]}}"#
        )
    };
    let load = |text: String| {
        let folder = plugin(&root, "a", &text, NODE);
        fs::write(folder.join("license.txt"), "Agree.").unwrap();
        load(&folder)
    };
    let good = load(description("m", "a.onnx", "https://a/b")).unwrap();
    assert_eq!(good.downloads[0].license.as_ref().unwrap().text, "Agree.");
    assert!(load(description("../m", "a.onnx", "https://a/b")).is_err());
    assert!(load(description("m", "/a.onnx", "https://a/b")).is_err());
    assert!(load(description("m", "a.onnx", "http://a/b")).is_err());
    let _ = fs::remove_dir_all(&root);
}

/// Downloads what the installed plugins need and is not there yet: set
/// `MESHROOM_DOWNLOAD_CHECK=1`, `MESHROOM_PLUGINS_PATH` and
/// `MESHROOM_DOWNLOADS`.
#[test]
#[ignore]
fn the_plugins_downloads_work() {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    assert!(
        env::var_os("MESHROOM_DOWNLOAD_CHECK").is_some(),
        "set MESHROOM_DOWNLOAD_CHECK=1"
    );
    let folder = downloads::folder().unwrap();
    for download in installed().loaded.iter().flat_map(|p| &p.downloads) {
        let received = AtomicU64::new(0);
        let path = download.fetch(&folder, &received, &AtomicBool::new(false));
        assert_eq!(path.ok(), download.find(&folder));
        assert_eq!(received.load(Ordering::Relaxed), download.size());
    }
}
