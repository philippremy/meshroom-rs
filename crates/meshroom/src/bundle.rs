//! Run from an application bundle, as upstream's frozen Meshroom: AliceVision's
//! programs are next to the executable and its data in
//! `../Resources/aliceVision`, laid out as an installation (`share/aliceVision`,
//! `share/meshroom`). What the environment sets already is kept.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Where the bundled data is, for an executable in `folder`.
fn root_of(folder: &Path) -> Option<PathBuf> {
    let root = folder.parent()?.join("Resources").join("aliceVision");
    root.is_dir().then_some(root)
}

/// The variables to set for a bundle: (name, value, whether it adds to a
/// list of paths, and at its start).
fn variables(folder: &Path, root: &Path) -> Vec<(&'static str, PathBuf, Option<bool>)> {
    let share = root.join("share").join("aliceVision");
    let mut variables = vec![
        // Programs are called by name: theirs first, as upstream.
        ("PATH", folder.to_owned(), Some(true)),
        ("ALICEVISION_ROOT", root.to_owned(), None),
    ];
    for (name, file) in [
        ("ALICEVISION_SENSOR_DB", "cameraSensors.db"),
        ("ALICEVISION_VOCTREE", "vlfeat_K80L3.SIFT.tree"),
    ] {
        let path = share.join(file);
        if path.is_file() {
            variables.push((name, path, None));
        }
    }
    let templates = root.join("share").join("meshroom");
    if templates.is_dir() {
        variables.push(("MESHROOM_PIPELINE_TEMPLATES_PATH", templates, Some(false)));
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
        .and_then(|e| e.canonicalize().ok())
        .and_then(|e| e.parent().map(Path::to_owned))
    else {
        return set;
    };
    let Some(root) = root_of(&folder) else {
        return set;
    };
    for (name, value, list) in variables(&folder, &root) {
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

    #[test]
    fn a_bundle_is_found_and_described() {
        let app = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/meshroom-test/Bundle.app/Contents");
        let _ = std::fs::remove_dir_all(&app);
        let share = app.join("Resources/aliceVision/share");
        std::fs::create_dir_all(share.join("aliceVision")).unwrap();
        std::fs::create_dir_all(share.join("meshroom")).unwrap();
        std::fs::write(share.join("aliceVision/cameraSensors.db"), "").unwrap();
        let folder = app.join("MacOS");
        std::fs::create_dir_all(&folder).unwrap();

        let root = root_of(&folder).unwrap();
        let names: Vec<&str> = variables(&folder, &root).iter().map(|v| v.0).collect();
        // No vocabulary tree in this one.
        assert_eq!(
            names,
            [
                "PATH",
                "ALICEVISION_ROOT",
                "ALICEVISION_SENSOR_DB",
                "MESHROOM_PIPELINE_TEMPLATES_PATH"
            ]
        );
        assert!(root_of(&app).is_none());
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
