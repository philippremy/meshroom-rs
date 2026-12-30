use super::*;

fn bundle(name: &str) -> PathBuf {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/meshroom-test")
        .join(name)
        .join("Contents");
    let _ = std::fs::remove_dir_all(&app);
    std::fs::create_dir_all(app.join("MacOS")).unwrap();
    app
}

fn names(folder: &Path) -> Vec<&'static str> {
    variables(folder, &layout(folder).unwrap())
        .iter()
        .map(|v| v.0)
        .collect()
}

#[test]
fn a_macos_bundle_is_described() {
    let app = bundle("Package.app");
    let (templates, plugins) = (app.join("Resources/templates"), app.join("PlugIns"));
    std::fs::create_dir_all(&templates).unwrap();
    std::fs::create_dir_all(&plugins).unwrap();
    let folder = app.join("MacOS");
    assert_eq!(
        layout(&folder),
        Some(Layout::Package { templates, plugins })
    );
    assert_eq!(
        names(&folder),
        ["MESHROOM_PIPELINE_TEMPLATES_PATH", "MESHROOM_PLUGINS_PATH"]
    );
    // Only a bundle's own folder is one.
    assert_eq!(layout(&app), None);
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

#[test]
fn a_package_next_to_the_executable_is_found() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/Installed");
    let _ = std::fs::remove_dir_all(&folder);
    let (templates, plugins) = (folder.join("templates"), folder.join("plugins"));
    std::fs::create_dir_all(&templates).unwrap();
    // Not without both: a build's own folder is not a package.
    assert_eq!(layout(&folder), None);
    std::fs::create_dir_all(&plugins).unwrap();
    assert_eq!(
        layout(&folder),
        Some(Layout::Package { templates, plugins })
    );
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn an_installation_in_a_bundle_is_described() {
    let app = bundle("Installation.app");
    let share = app.join("Resources/aliceVision/share");
    std::fs::create_dir_all(share.join("aliceVision")).unwrap();
    std::fs::create_dir_all(share.join("meshroom")).unwrap();
    std::fs::write(share.join("aliceVision/cameraSensors.db"), "").unwrap();
    std::fs::write(share.join("aliceVision/vlfeat_K80L3.SIFT.tree"), "").unwrap();
    std::fs::write(share.join("aliceVision/config.ocio"), "").unwrap();
    assert_eq!(
        names(&app.join("MacOS")),
        [
            "PATH",
            "ALICEVISION_ROOT",
            "ALICEVISION_SENSOR_DB",
            "ALICEVISION_VOCTREE",
            "MESHROOM_PIPELINE_TEMPLATES_PATH"
        ]
    );
    let _ = std::fs::remove_dir_all(app.parent().unwrap());
}

#[test]
fn paths_are_added_once() {
    let list = env::join_paths(["/a", "/b"]).unwrap();
    let first = joined(Some(list.clone()), Path::new("/c"), true).unwrap();
    assert_eq!(first, env::join_paths(["/c", "/a", "/b"]).unwrap());
    let last = joined(Some(list.clone()), Path::new("/c"), false).unwrap();
    assert_eq!(last, env::join_paths(["/a", "/b", "/c"]).unwrap());
    assert!(joined(Some(list), Path::new("/b"), true).is_none());
    assert_eq!(joined(None, Path::new("/c"), true).unwrap(), "/c");
}
