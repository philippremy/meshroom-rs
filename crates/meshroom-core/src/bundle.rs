//! Run from a package, as `tools/bundler` makes it: the templates and the
//! plugins, AliceVision among them, are in a macOS bundle's
//! `Contents/Resources` and `Contents/PlugIns`, or next to the executable. A
//! macOS bundle with an upstream installation, `Resources/aliceVision` with
//! `share/aliceVision` and `share/meshroom`, and its programs in
//! `Contents/MacOS`, is read too. Upstream's frozen Meshroom sets the same
//! variables; what the environment sets already is kept.

use std::{
    collections::HashMap,
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// Where a package keeps its data.
#[derive(Debug, PartialEq)]
enum Layout {
    /// As the bundler makes it.
    Package {
        templates: PathBuf,
        plugins: PathBuf,
    },
    /// An upstream installation: its root.
    Installation(PathBuf),
}

/// The package that an executable in `folder` is in, if it is in one.
fn layout(folder: &Path) -> Option<Layout> {
    let package = |resources: &Path, plugins: PathBuf| {
        let templates = resources.join("templates");
        (templates.is_dir() && plugins.is_dir()).then_some(Layout::Package { templates, plugins })
    };
    let contents = folder.parent()?;
    if folder.file_name()? != "MacOS" || contents.file_name()? != "Contents" {
        return package(folder, folder.join("plugins"));
    }
    let resources = contents.join("Resources");
    let root = resources.join("aliceVision");
    if root.join("share").is_dir() {
        Some(Layout::Installation(root))
    } else {
        package(&resources, contents.join("PlugIns"))
    }
}

/// The variables to set for a package: (name, value, whether it adds to a
/// list of paths, and at its start).
fn variables(folder: &Path, layout: &Layout) -> Vec<(&'static str, PathBuf, Option<bool>)> {
    match layout {
        Layout::Package { templates, plugins } => vec![
            (
                "MESHROOM_PIPELINE_TEMPLATES_PATH",
                templates.clone(),
                Some(false),
            ),
            ("MESHROOM_PLUGINS_PATH", plugins.clone(), Some(false)),
        ],
        Layout::Installation(root) => {
            let data = root.join("share/aliceVision");
            // `config.ocio` is found through `ALICEVISION_ROOT`.
            let mut variables = vec![
                // Programs are called by name: theirs first, as upstream.
                ("PATH", folder.to_owned(), Some(true)),
                ("ALICEVISION_ROOT", root.clone(), None),
                ("ALICEVISION_SENSOR_DB", data.join("cameraSensors.db"), None),
                (
                    "ALICEVISION_VOCTREE",
                    data.join("vlfeat_K80L3.SIFT.tree"),
                    None,
                ),
                (
                    "MESHROOM_PIPELINE_TEMPLATES_PATH",
                    root.join("share/meshroom"),
                    Some(false),
                ),
            ];
            variables.retain(|(_, path, _)| path.exists());
            variables
        }
    }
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

/// Sets the environment for the package this executable is in, if it is in one,
/// and what the plugins want set, and returns it. To be called first, before
/// any thread is started.
pub fn set_environment() -> Vec<(&'static str, OsString)> {
    let mut set = Vec::new();
    let mut add = |(name, value, list): (&'static str, PathBuf, Option<bool>)| {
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
    };
    if let Some(folder) = folder()
        && let Some(layout) = layout(&folder)
    {
        variables(&folder, &layout).into_iter().for_each(&mut add);
    }
    // The plugins are looked for now, where the package has them.
    for (name, path) in crate::plugins::variables() {
        add((name, path, None));
    }
    set
}

/// The process's variables, and those of what was downloaded that it does
/// not set (`downloads`).
pub fn environment() -> HashMap<String, String> {
    let mut environment = env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .collect();
    if let Some(folder) = crate::downloads::folder() {
        crate::downloads::fill(&mut environment, &folder, crate::plugins::downloads());
    }
    environment
}

/// The folder of the plugins that come with Meshroom, if this executable is in
/// a package.
pub fn plugins() -> Option<&'static Path> {
    static PLUGINS: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || match layout(&folder()?)? {
        Layout::Package { plugins, .. } => Some(plugins),
        Layout::Installation(_) => None,
    };
    PLUGINS.get_or_init(find).as_deref()
}

/// The folder this executable is in.
fn folder() -> Option<PathBuf> {
    let executable = env::current_exe().ok()?;
    // Through links to where it is; not on Windows, where that gives `\\?\`
    // paths, which many programs cannot use, and where the path is whole
    // already.
    let executable = if cfg!(windows) {
        executable
    } else {
        executable.canonicalize().ok()?
    };
    executable.parent().map(Path::to_owned)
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
        let folder =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/Installed");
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
}
