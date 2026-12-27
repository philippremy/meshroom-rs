//! Run from an installed package: AliceVision's programs are next to the
//! executable, and its data, as `tools/bundler` stages it, is either in a
//! macOS bundle's `Contents/Resources` or, on Windows, next to the
//! executables: `cameraSensors.db`, `config.ocio` with its `luts` and the
//! `templates` and `plugins`. The vocabulary tree is downloaded instead. A macOS bundle
//! laid out as an upstream installation, `Resources/aliceVision` with
//! `share/aliceVision` and `share/meshroom`, is read too. Upstream's frozen
//! Meshroom sets the same variables; what the environment sets already is
//! kept.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Where a package keeps its data.
#[derive(Debug, PartialEq)]
enum Layout {
    /// In this folder itself: a bundle's `Contents/Resources`, or the
    /// executable's folder.
    Flat(PathBuf),
    /// An upstream installation: its root.
    Installation(PathBuf),
}

/// The package's data, for an executable in `folder`: a bundle's, if that
/// is its `Contents/MacOS`, or what is next to it, if it has the templates
/// and the camera database.
fn layout(folder: &Path) -> Option<Layout> {
    if folder.join("templates").is_dir() && folder.join("cameraSensors.db").is_file() {
        return Some(Layout::Flat(folder.to_owned()));
    }
    let contents = folder.parent()?;
    if folder.file_name()? != "MacOS" || contents.file_name()? != "Contents" {
        return None;
    }
    let resources = contents.join("Resources");
    let root = resources.join("aliceVision");
    if root.join("share").is_dir() {
        Some(Layout::Installation(root))
    } else {
        resources.is_dir().then_some(Layout::Flat(resources))
    }
}

/// The variables to set for a bundle: (name, value, whether it adds to a
/// list of paths, and at its start).
fn variables(folder: &Path, layout: &Layout) -> Vec<(&'static str, PathBuf, Option<bool>)> {
    // Programs are called by name: theirs first, as upstream.
    let mut variables = vec![("PATH", folder.to_owned(), Some(true))];
    let (data, templates) = match layout {
        Layout::Flat(resources) => (resources.clone(), resources.join("templates")),
        Layout::Installation(root) => {
            variables.push(("ALICEVISION_ROOT", root.clone(), None));
            let share = root.join("share");
            (share.join("aliceVision"), share.join("meshroom"))
        }
    };
    let files = [
        ("ALICEVISION_SENSOR_DB", "cameraSensors.db"),
        ("ALICEVISION_VOCTREE", "vlfeat_K80L3.SIFT.tree"),
        // An installation's is found through `ALICEVISION_ROOT`.
        ("ALICEVISION_OCIO", "config.ocio"),
    ];
    for (name, file) in files {
        let path = data.join(file);
        let installed = matches!(layout, Layout::Installation(_)) && name == "ALICEVISION_OCIO";
        if path.is_file() && !installed {
            variables.push((name, path, None));
        }
    }
    if templates.is_dir() {
        variables.push(("MESHROOM_PIPELINE_TEMPLATES_PATH", templates, Some(false)));
    }
    if let Layout::Flat(resources) = layout {
        let plugins = resources.join("plugins");
        if plugins.is_dir() {
            variables.push(("MESHROOM_PLUGINS_PATH", plugins, Some(false)));
        }
    }
    variables
}

/// `value` added to the list of paths in `current`, at its start or its end,
/// unless it is in it already.
fn joined(current: Option<OsString>, value: &Path, first: bool) -> Option<OsString> {
    let mut paths: Vec<PathBuf> = current
        .as_deref()
        .map(|c| {
            env::split_paths(c)
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default();
    if paths.iter().any(|p| p == value) {
        return None;
    }
    if first {
        paths.insert(0, value.to_owned());
    } else {
        paths.push(value.to_owned());
    }
    env::join_paths(paths).ok()
}

/// Sets the environment for a bundle, if this executable is in one, and
/// returns what it set. To be called first, before any thread is started.
pub fn use_bundle() -> Vec<(&'static str, OsString)> {
    let mut set = Vec::new();
    let Some(folder) = env::current_exe()
        .ok()
        // Through links to where it is; not on Windows, where that gives
        // `\\?\` paths, which many programs cannot use, and where the path
        // is whole already.
        .and_then(|e| {
            if cfg!(windows) {
                Some(e)
            } else {
                e.canonicalize().ok()
            }
        })
        .and_then(|e| e.parent().map(Path::to_owned))
    else {
        return set;
    };
    let Some(layout) = layout(&folder) else {
        return set;
    };
    for (name, value, list) in variables(&folder, &layout) {
        let new = match list {
            Some(first) => joined(env::var_os(name), &value, first),
            None if env::var_os(name).is_some_and(|v| !v.is_empty()) => None,
            None => Some(value.into_os_string()),
        };
        if let Some(new) = new {
            // SAFETY: called at the start of `main`, while no other thread
            // reads or writes the environment.
            unsafe { env::set_var(name, &new) };
            set.push((name, new));
        }
    }
    set
}

#[cfg(test)]
mod tests {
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
    fn a_flat_bundle_is_described() {
        let app = bundle("Flat.app");
        let resources = app.join("Resources");
        std::fs::create_dir_all(resources.join("templates")).unwrap();
        std::fs::create_dir_all(resources.join("plugins")).unwrap();
        std::fs::write(resources.join("cameraSensors.db"), "").unwrap();
        std::fs::write(resources.join("config.ocio"), "").unwrap();
        let folder = app.join("MacOS");
        assert_eq!(layout(&folder), Some(Layout::Flat(resources)));
        // No vocabulary tree in this one.
        assert_eq!(
            names(&folder),
            [
                "PATH",
                "ALICEVISION_SENSOR_DB",
                "ALICEVISION_OCIO",
                "MESHROOM_PIPELINE_TEMPLATES_PATH",
                "MESHROOM_PLUGINS_PATH"
            ]
        );
        // Only a bundle's own folder is one.
        assert_eq!(layout(&app), None);
        let _ = std::fs::remove_dir_all(app.parent().unwrap());
    }

    #[test]
    fn data_next_to_the_executable_is_found() {
        let folder =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/Installed");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        // Not without the templates: a build's own folder is not a package.
        std::fs::write(folder.join("cameraSensors.db"), "").unwrap();
        assert_eq!(layout(&folder), None);
        std::fs::create_dir_all(folder.join("templates")).unwrap();
        assert_eq!(layout(&folder), Some(Layout::Flat(folder.clone())));
        assert_eq!(
            names(&folder),
            [
                "PATH",
                "ALICEVISION_SENSOR_DB",
                "MESHROOM_PIPELINE_TEMPLATES_PATH"
            ]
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
}
