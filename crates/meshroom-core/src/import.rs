//! Importing images, as upstream's `UIGraph.buildIntrinsics`: the program of
//! a copy of a `CameraInit`, run outside the project's cache, gives its views
//! and intrinsics with the new images added.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::Stdio,
};

use serde_json::{Map, Value, json};

use crate::{
    compute::split_command,
    desc::Registry,
    evaluate::{self, Context},
    process,
    project::Project,
};

/// Upstream's `imageExtensions`.
const IMAGES: &[&str] = &[
    "bmp", "cin", "dds", "dpx", "gif", "hdr", "rgbe", "heic", "heif", "avif", "ico", "iff", "z",
    "jpg", "jpe", "jpeg", "jif", "jfif", "jfi", "jp2", "j2k", "j2c", "exr", "sxr", "mxr", "png",
    "ppm", "pgm", "pbm", "pnm", "pfm", "psd", "pdd", "psb", "ptex", "ptx", "bay", "bmq", "cr2",
    "cr3", "crw", "cs1", "dc2", "dcr", "dng", "erf", "fff", "k25", "kdc", "mdc", "mos", "mrw",
    "nef", "orf", "pef", "pxn", "raf", "raw", "rdc", "sr2", "srf", "x3f", "arw", "3fr", "cine",
    "ia", "kc2", "mef", "nrw", "qtk", "rw2", "sti", "rwl", "srw", "drf", "dsc", "cap", "iiq",
    "rwz", "rla", "sgi", "rgb", "rgba", "bw", "int", "inta", "socket", "pic", "tiff", "tif", "tx",
    "env", "sm", "vsm", "tga", "tpic", "webp", "zfile", "osl", "oso", "oslgroup", "oslbody",
];
/// Upstream's `videoExtensions`.
const VIDEOS: &[&str] = &[
    "avi", "mov", "qt", "mkv", "webm", "mp4", "mpg", "mpeg", "m2v", "m4v", "wmv", "ogv", "ogg",
    "mxf",
];

/// Files sorted by what they are, as upstream's `FilesByType`.
#[derive(Debug, Default, PartialEq)]
pub struct FilesByType {
    pub images: Vec<PathBuf>,
    pub videos: Vec<PathBuf>,
    /// Panorama descriptions for `PanoramaInit`.
    pub panorama_info: Vec<PathBuf>,
    pub projects: Vec<PathBuf>,
    pub templates: Vec<PathBuf>,
    pub other: Vec<PathBuf>,
}

impl FilesByType {
    pub fn add(&mut self, file: PathBuf) {
        let extension = file
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let list = match extension.as_str() {
            _ if file.is_dir() => &mut self.other,
            e if IMAGES.contains(&e) => &mut self.images,
            e if VIDEOS.contains(&e) => &mut self.videos,
            "xml" => &mut self.panorama_info,
            "mg" => &mut self.projects,
            "mgt" => &mut self.templates,
            _ => &mut self.other,
        };
        list.push(file);
    }

    /// Files as they are, and those of folders: as upstream's
    /// `findFilesByTypeInFolder`, the files of a folder and of the folders in
    /// it, or with `recursive` of all the folders below it.
    pub fn of(paths: &[PathBuf], recursive: bool) -> Self {
        let mut found = Self::default();
        for path in paths {
            let path = std::path::absolute(path).unwrap_or_else(|_| path.clone());
            if path.is_file() {
                found.add(path);
            } else if path.is_dir() {
                found.add_folder(&path, if recursive { usize::MAX } else { 1 });
            }
        }
        found
    }

    fn add_folder(&mut self, folder: &Path, depth: usize) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        let (folders, files): (Vec<PathBuf>, Vec<PathBuf>) =
            entries.into_iter().partition(|p| p.is_dir());
        for file in files.into_iter().filter(|p| p.is_file()) {
            self.add(file);
        }
        if depth > 0 {
            for folder in folders {
                self.add_folder(&folder, depth - 1);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
            && self.videos.is_empty()
            && self.panorama_info.is_empty()
            && self.projects.is_empty()
            && self.templates.is_empty()
    }
}

/// Views and intrinsics as the inputs of `CameraInit` take them.
#[derive(Debug, Clone, PartialEq)]
pub struct Intrinsics {
    pub views: Value,
    pub intrinsics: Value,
}

/// What a `CameraInit` has, with `additional` images, and with `rebuild` its
/// intrinsics made again from the images' metadata; `node` is a `CameraInit`
/// of `project`, or none for a new one. Runs its program with `scratch` as the
/// cache, then removes what it wrote there.
pub fn build_intrinsics(
    project: &Project,
    registry: &Registry,
    context: &Context,
    node: Option<&str>,
    additional: &[PathBuf],
    rebuild: bool,
    scratch: &Path,
) -> Result<Intrinsics, String> {
    // A project of the node alone, its inputs as they are.
    let stored = match node {
        Some(name) => project
            .nodes()
            .get(name)
            .cloned()
            .ok_or_else(|| format!("no node {name}"))?,
        None => {
            let desc = registry
                .get("CameraInit")
                .ok_or("no CameraInit node type")?;
            let mut empty = Project::from_value(json!({"graph": {}})).expect("a graph");
            let name = empty.add_node(desc, [0, 0]);
            empty.nodes()[&name].clone()
        }
    };
    let mut copy = Project::from_value(json!({"graph": {"CameraInit_1": stored}}))
        .map_err(|e| e.to_string())?;
    let name = "CameraInit_1";
    if rebuild {
        // Upstream's `rebuildIntrinsics`: no intrinsics, and views without
        // theirs or their metadata.
        let count = copy.nodes()[name]["inputs"]["viewpoints"]
            .as_array()
            .map_or(0, Vec::len);
        for i in 0..count {
            for field in ["intrinsicId", "metadata"] {
                copy.reset(registry, name, &format!("viewpoints[{i}].{field}"))
                    .map_err(|e| e.to_string())?;
            }
        }
        copy.reset(registry, name, "intrinsics")
            .map_err(|e| e.to_string())?;
    }
    for path in additional {
        let view = json!({"path": path.display().to_string()});
        copy.append(registry, name, "viewpoints", Some(view))
            .map_err(|e| e.to_string())?;
    }

    fs::create_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    let context = Context {
        cache_dir: scratch.display().to_string(),
        ..context.clone()
    };
    let result = run(&copy, registry, &context, name);
    let _ = fs::remove_dir_all(scratch);
    result
}

fn run(
    project: &Project,
    registry: &Registry,
    context: &Context,
    name: &str,
) -> Result<Intrinsics, String> {
    let evaluation = evaluate::evaluate(project, registry, context);
    let (_, node) = evaluation
        .iter()
        .find(|(n, _)| n == name)
        .ok_or("the copy was not evaluated")?;
    let node = node.as_ref().map_err(|e| e.to_string())?;
    let folder = Path::new(&node.internal_folder);
    fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    if let Some(views) = process::viewpoints_file(node) {
        let text = serde_json::to_string_pretty(&views).expect("JSON");
        fs::write(folder.join("viewpoints.sfm"), text).map_err(|e| e.to_string())?;
    }
    let line = node
        .command_lines
        .as_ref()
        .map_err(|e| e.to_string())?
        .first()
        .cloned()
        .unwrap_or_default();
    let words = split_command(&line)?;
    let (program, arguments) = words.split_first().ok_or("no command line")?;
    let log_path = folder.join("log");
    // One log for every way tried: it says why a library was not loaded.
    let log = File::create(&log_path).map_err(|e| e.to_string())?;
    let mut ended = Err(format!("{program} cannot be run"));
    for launch in crate::plugins::launches(node.desc, program) {
        ended = launch
            .command(program)
            .args(arguments)
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(|e| e.to_string())?)
            .stderr(log.try_clone().map_err(|e| e.to_string())?)
            .status()
            .map_err(|e| format!("{program}: {e}"));
        let started = ended
            .as_ref()
            .is_ok_and(|s| !launch.failed_to_start(s.code()));
        if started {
            break;
        }
    }
    let status = ended?;
    if !status.success() {
        let log = fs::read_to_string(&log_path).unwrap_or_default();
        let last: Vec<&str> = log.lines().rev().take(5).collect();
        let last: Vec<&str> = last.into_iter().rev().collect();
        return Err(format!(
            "CameraInit failed ({status}). Command was: \"{line}\"\n{}",
            last.join("\n")
        ));
    }
    let output = evaluate::find(node.outputs.iter(), "output")
        .and_then(|a| a.value().as_str().map(str::to_owned))
        .ok_or("CameraInit has no output")?;
    let text = fs::read(&output).map_err(|e| format!("{output}: {e}"))?;
    read_sfm(&String::from_utf8_lossy(&text), registry)
}

/// Upstream's `readSfMData`: the views and intrinsics of an `.sfm` file, with
/// the fields `CameraInit`'s inputs have.
pub fn read_sfm(text: &str, registry: &Registry) -> Result<Intrinsics, String> {
    let data: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let desc = registry
        .get("CameraInit")
        .ok_or("no CameraInit node type")?;
    let fields = |list: &str| -> Vec<String> {
        desc.inputs
            .iter()
            .find(|a| a.name == list)
            .and_then(|a| a.element_desc.as_deref())
            .map(|e| e.items.iter().map(|i| i.name.clone()).collect())
            .unwrap_or_default()
    };
    let keep = |item: &Value, names: &[String]| -> Map<String, Value> {
        item.as_object()
            .map(|o| {
                o.iter()
                    .filter(|(k, _)| names.contains(k))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let items = |name: &str| data[name].as_array().cloned().unwrap_or_default();

    let intrinsic_fields = fields("intrinsics");
    let mut intrinsics = Vec::new();
    for item in items("intrinsics") {
        let mut intrinsic = keep(&item, &intrinsic_fields);
        // The `.sfm` keeps the prior as an initial focal length, -1 if unused.
        let initial = match &item["initialFocalLength"] {
            Value::String(text) => text.parse().unwrap_or(-1.0),
            value => value.as_f64().unwrap_or(-1.0),
        };
        intrinsic.insert("useFocalLengthPrior".into(), (initial > 0.0).into());
        for name in ["principalPoint", "undistortionOffset"] {
            let pair = intrinsic.get(name).and_then(Value::as_array).cloned();
            let at = |i: usize| {
                pair.as_ref()
                    .and_then(|p| p.get(i).cloned())
                    .unwrap_or(0.into())
            };
            intrinsic.insert(name.into(), json!({"x": at(0), "y": at(1)}));
        }
        // A pinhole has "" for its parameters.
        for name in ["distortionParams", "undistortionParams"] {
            if intrinsic.get(name).is_none_or(|v| v == "") {
                intrinsic.insert(name.into(), json!([]));
            }
        }
        intrinsics.push(Value::Object(intrinsic));
    }

    let view_fields = fields("viewpoints");
    let views: Vec<Value> = items("views")
        .iter()
        .map(|item| {
            let mut view = keep(item, &view_fields);
            let metadata = view.get("metadata").cloned().unwrap_or(Value::Null);
            view.insert(
                "metadata".into(),
                crate::python::json_line(&metadata).into(),
            );
            Value::Object(view)
        })
        .collect();
    Ok(Intrinsics {
        views: Value::Array(views),
        intrinsics: Value::Array(intrinsics),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin;

    #[test]
    fn files_are_sorted_as_upstream() {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/import-sort");
        let _ = fs::remove_dir_all(&root);
        for file in [
            "a.JPG",
            "b.mov",
            "c.xml",
            "d.mg",
            "e.mgt",
            "f.txt",
            "sub/g.png",
            "sub/deep/h.png",
        ] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let found = FilesByType::of(std::slice::from_ref(&root), false);
        let names = |files: &[PathBuf]| -> Vec<String> {
            files
                .iter()
                .map(|f| f.strip_prefix(&root).unwrap().display().to_string())
                .collect()
        };
        // One level of folders, unless recursive.
        assert_eq!(names(&found.images), ["a.JPG", "sub/g.png"]);
        assert_eq!(names(&found.videos), ["b.mov"]);
        assert_eq!(names(&found.panorama_info), ["c.xml"]);
        assert_eq!(names(&found.projects), ["d.mg"]);
        assert_eq!(names(&found.templates), ["e.mgt"]);
        assert_eq!(names(&found.other), ["f.txt"]);
        let all = FilesByType::of(std::slice::from_ref(&root), true);
        assert_eq!(names(&all.images), ["a.JPG", "sub/g.png", "sub/deep/h.png"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sfm_read_as_upstream() {
        let text = r#"{"views": [{"viewId": "5", "poseId": "5", "intrinsicId": "7",
              "path": "/i/a.jpg", "notAnInput": "1",
              "metadata": {"Make": "X", "Exif:FocalLength": "4"}}],
            "intrinsics": [{"intrinsicId": "7", "width": "10", "height": "8",
              "type": "pinhole", "initialFocalLength": "-1", "focalLength": "3",
              "principalPoint": ["0.5", "-0.25"], "distortionParams": "",
              "undistortionOffset": ["0", "0"], "undistortionParams": "",
              "notAnInput": "1"}]}"#;
        let read = read_sfm(text, builtin()).unwrap();
        let view = &read.views[0];
        assert_eq!(view["viewId"], "5");
        assert_eq!(
            view["metadata"],
            r#"{"Make": "X", "Exif:FocalLength": "4"}"#
        );
        assert!(view.get("notAnInput").is_none());
        let intrinsic = &read.intrinsics[0];
        assert_eq!(
            intrinsic["principalPoint"],
            json!({"x": "0.5", "y": "-0.25"})
        );
        assert_eq!(intrinsic["distortionParams"], json!([]));
        assert_eq!(intrinsic["useFocalLengthPrior"], false);
        assert!(intrinsic.get("notAnInput").is_none());
    }
    /// Imports the images of a project that upstream's Meshroom made and
    /// compares the views and intrinsics: `MESHROOM_IMPORT_CHECK` names it,
    /// and `aliceVision_cameraInit` must be on the `PATH`.
    #[test]
    #[ignore]
    fn import_as_upstream() {
        let path = std::env::var("MESHROOM_IMPORT_CHECK").expect("a project");
        let upstream = Project::load(&path).unwrap();
        let registry = builtin();
        let (name, _) = upstream
            .nodes()
            .iter()
            .find(|(_, n)| n["nodeType"] == "CameraInit")
            .unwrap();
        let stored = &upstream.nodes()[name]["inputs"];
        let images: Vec<PathBuf> = stored["viewpoints"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| PathBuf::from(v["path"].as_str().unwrap()))
            .collect();
        let scratch =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/import-check");
        let built = build_intrinsics(
            &upstream,
            registry,
            &Context {
                environment: std::env::vars().collect(),
                ..Context::default()
            },
            None,
            &images,
            false,
            &scratch,
        )
        .unwrap();
        assert!(!scratch.exists());
        // Set on a new node, as the import does, then compared as stored.
        let mut ours = Project::from_value(json!({"graph": {}})).unwrap();
        let node = ours.add_node(registry.get("CameraInit").unwrap(), [0, 0]);
        ours.set(registry, &node, "viewpoints", built.views)
            .unwrap();
        ours.set(registry, &node, "intrinsics", built.intrinsics)
            .unwrap();
        let mine = &ours.nodes()[&node]["inputs"];
        let by_id = |list: &Value, id: &str| -> Vec<Value> {
            let mut items = list.as_array().unwrap().clone();
            items.sort_by_key(|v| v[id].to_string());
            items
        };
        for (list, id) in [("viewpoints", "path"), ("intrinsics", "width")] {
            let (a, b) = (by_id(&mine[list], id), by_id(&stored[list], id));
            assert_eq!(a.len(), b.len(), "{list}");
            for (a, b) in a.iter().zip(&b) {
                for (field, value) in b.as_object().unwrap() {
                    if field == "metadata" {
                        let parse = |v: &Value| -> Value {
                            serde_json::from_str(v.as_str().unwrap()).unwrap()
                        };
                        let (ma, mb) = (parse(&a[field]), parse(value));
                        for (key, v) in mb.as_object().unwrap() {
                            if ma.get(key) != Some(v) {
                                eprintln!(
                                    "{list} {} metadata {key}: {:?} vs upstream {v}",
                                    b[id],
                                    ma.get(key)
                                );
                            }
                        }
                    } else if &a[field] != value {
                        eprintln!("{list} {}: {field} {} vs upstream {value}", b[id], a[field]);
                    }
                }
            }
        }
        assert_eq!(by_id(&mine["viewpoints"], "path").len(), images.len());
    }
}
