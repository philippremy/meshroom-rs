//! What upstream's nodes do in Python when they are computed: the files they
//! write before their program runs, and the nodes that are Python code.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::{Component, Path, PathBuf},
};

use av_camera::{CameraModel, FocalAxis, Projection};
use av_core::IndexT;
use av_sfmdata::{CameraPose, Parts, SfmData, SubPoseStatus};
use nalgebra::Vector2;
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::{
    evaluate::{Attribute, Data, Node, find},
    filter::{self, Filter},
    python,
};

/// Whether an attribute has its default value: a list when empty, a group
/// when all its parts have theirs (upstream's `isDefault`).
fn is_default(attribute: &Attribute) -> bool {
    match &attribute.data {
        Data::List(items) => items.is_empty(),
        Data::Group(items) => items.iter().all(is_default),
        Data::Value(value) => {
            let default = attribute.desc.value.as_ref().unwrap_or(&Value::Null);
            match (value.as_f64(), default.as_f64()) {
                (Some(a), Some(b)) => a == b,
                _ => value == default,
            }
        }
    }
}

/// Upstream's `getPrimitiveValue`: the value, or with `all` false only what
/// differs from the defaults.
fn primitive(attribute: &Attribute, all: bool) -> Value {
    let kept = |item: &&Attribute| all || !is_default(item);
    match &attribute.data {
        Data::Value(value) => value.clone(),
        Data::List(items) => items
            .iter()
            .filter(kept)
            .map(|i| primitive(i, all))
            .collect(),
        Data::Group(items) => Value::Object(
            items
                .iter()
                .filter(kept)
                .map(|i| (i.name.clone(), primitive(i, all)))
                .collect::<Map<_, _>>(),
        ),
    }
}

/// The `viewpoints.sfm` that `CameraInit` reads, made from its viewpoints and
/// intrinsics (upstream's `createViewpointsFile`); none without viewpoints.
pub fn viewpoints_file(node: &Node) -> Option<Value> {
    let viewpoints = find(node.inputs.iter(), "viewpoints")?;
    if matches!(&viewpoints.data, Data::List(items) if items.is_empty()) {
        return None;
    }
    let pair = |value: &Value| json!([value["x"], value["y"]]);
    let mut intrinsics = Vec::new();
    if let Some(attribute) = find(node.inputs.iter(), "intrinsics") {
        for mut intrinsic in primitive(attribute, true)
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            let Some(fields) = intrinsic.as_object_mut() else {
                continue;
            };
            for name in ["principalPoint", "undistortionOffset"] {
                let value = pair(&fields[name]);
                fields.insert(name.into(), value);
            }
            fields.insert("undistortionType".into(), "none".into());
            // The prior is kept as an initial focal length, -1 when unused.
            let prior = fields.remove("useFocalLengthPrior") == Some(Value::Bool(true));
            let initial = if prior {
                fields["focalLength"].clone()
            } else {
                json!(-1.0)
            };
            fields.insert("initialFocalLength".into(), initial);
            intrinsics.push(intrinsic);
        }
    }
    let mut views = primitive(viewpoints, false)
        .as_array()
        .cloned()
        .unwrap_or_default();
    for view in &mut views {
        if let Some(metadata) = view.get_mut("metadata") {
            let parsed = metadata.as_str().and_then(|t| serde_json::from_str(t).ok());
            *metadata = parsed.unwrap_or(Value::Object(Map::new()));
        }
    }
    Some(json!({
        "version": [1, 2, 13],
        "views": views,
        "intrinsics": intrinsics,
        "featureFolder": "",
        "matchingFolder": "",
    }))
}

/// What a node's Python `preprocess` does before its chunks: for
/// `MeshResection`, its observations written as a shapes file.
pub fn preprocess(node: &Node) -> Result<(), String> {
    if node.desc.name != "MeshResection" {
        return Ok(());
    }
    let shapes = find(&node.inputs, "observations")
        .map(|list| shapes(list, "observations"))
        .unwrap_or_default();
    let file = path(node, "json")?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    std::fs::write(&file, python::json_line(&Value::Array(shapes)))
        .map_err(|e| format!("{}: {e}", file.display()))
}

/// The shapes of a shape list as upstream's `getShapeAsDict` gives them.
fn shapes(list: &Attribute, name: &str) -> Vec<Value> {
    let Data::List(items) = &list.data else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, shape) in items.iter().enumerate() {
        let Data::Group(parts) = &shape.data else {
            continue;
        };
        let part = |name: &str| parts.iter().find(|p| p.name == name);
        let text = |name: &str| part(name).and_then(|p| p.value().as_str().map(str::to_owned));
        let user_name = text("userName").filter(|n| !n.is_empty());
        let mut entry = Map::new();
        entry.insert(
            "name".into(),
            user_name.unwrap_or_else(|| format!("{name}[{i}]")).into(),
        );
        entry.insert("type".into(), shape.desc.kind.name().into());
        let mut properties = Map::new();
        properties.insert("color".into(), text("userColor").unwrap_or_default().into());
        let geometry = part("geometry");
        match geometry {
            Some(geometry) if keyable(geometry) => {
                entry.insert("properties".into(), properties.into());
                entry.insert("observations".into(), observations(geometry).into());
            }
            Some(geometry) => {
                if let Value::Object(values) = geometry.value() {
                    properties.extend(values);
                }
                entry.insert("properties".into(), properties.into());
            }
            None => {
                entry.insert("properties".into(), properties.into());
            }
        }
        out.push(Value::Object(entry));
    }
    out
}

/// Whether all parts of a geometry have a value per key (upstream's
/// `observationKeyable`).
fn keyable(geometry: &Attribute) -> bool {
    let Data::Group(parts) = &geometry.data else {
        return false;
    };
    parts.iter().all(|p| match p.data {
        Data::Group(_) => keyable(p),
        _ => p.desc.keyable,
    })
}

/// A keyable geometry by key: each key with each part's value there, NaN as
/// `"nan"` (upstream's `getValueAsDict`).
fn observations(geometry: &Attribute) -> Map<String, Value> {
    let mut out: Map<String, Value> = Map::new();
    let Data::Group(parts) = &geometry.data else {
        return out;
    };
    for part in parts {
        let values: Map<String, Value> = match &part.data {
            Data::Group(_) => observations(part),
            _ => match part.value() {
                Value::Object(pairs) => pairs,
                _ => Map::new(),
            },
        };
        for (key, value) in values {
            let nan = value
                .as_str()
                .and_then(python::non_finite)
                .is_some_and(|(token, _)| token == "NaN");
            let value = if nan { "nan".into() } else { value };
            let slot = out.entry(key).or_insert_with(|| Map::new().into());
            if let Value::Object(slot) = slot {
                slot.insert(part.name.clone(), value);
            }
        }
    }
    out
}

type Process = fn(&Node, &mut Log) -> Result<(), String>;

/// What computes a node type that is Python code upstream, if it is ported.
fn process(node_type: &str) -> Option<Process> {
    Some(match node_type {
        "CopyFiles" => copy_files,
        "ExtractMetadata" => |node, log| extract_metadata(node, log, "exiftool"),
        "IntrinsicsEditing" => intrinsics_editing,
        "SfMChecking" => sfm_checking,
        "SfMFilter" => sfm_filter,
        "SfMPoseFlattening" => sfm_pose_flattening,
        "SfMRigApplying" => sfm_rig_applying,
        _ => return None,
    })
}

/// Whether a node that is Python code upstream can be computed here.
pub fn ported(node: &Node) -> bool {
    process(&node.desc.name).is_some()
}

/// Computes a chunk of a node that is Python code upstream, telling its log.
pub fn run(node: &Node, _chunk: usize, log: &mut dyn Write) -> Result<(), String> {
    let mut log = Log(log);
    let result = match process(&node.desc.name) {
        Some(process) => process(node, &mut log),
        None => Err(format!("{} is not ported yet", node.desc.name)),
    };
    if let Err(error) = &result {
        log.line("error", error);
    }
    result
}

/// A chunk's log, its lines as AliceVision's programs write theirs.
struct Log<'a>(&'a mut dyn Write);

impl Log<'_> {
    fn line(&mut self, level: &str, text: &str) {
        let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
        let now = now.strftime("%H:%M:%S.%6f");
        let _ = writeln!(self.0, "[{now}][{level}] {text}");
    }

    fn info(&mut self, text: &str) {
        self.line("info", text);
    }
}

/// An attribute's path value: an input or an output.
fn path(node: &Node, name: &str) -> Result<PathBuf, String> {
    let attribute = find(node.inputs.iter().chain(&node.outputs), name)
        .ok_or_else(|| format!("no attribute {name}"))?;
    match attribute.value() {
        Value::String(text) if !text.is_empty() => Ok(text.into()),
        _ => Err(format!("{name} is not given")),
    }
}

fn load(file: &Path, log: &mut Log) -> Result<SfmData, String> {
    let data =
        av_sfmdata::load(file).map_err(|e| format!("Cannot open {}: {e}", file.display()))?;
    log.info(&format!("Opened sfmData at {}", file.display()));
    Ok(data)
}

fn save(data: &SfmData, file: &Path) -> Result<(), String> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    av_sfmdata::save(data, file, Parts::ALL).map_err(|e| format!("{}: {e}", file.display()))
}

/// Copies files, and what folders contain, into a folder.
fn copy_files(node: &Node, log: &mut Log) -> Result<(), String> {
    let inputs: Vec<String> = match find(&node.inputs, "inputFiles").map(Attribute::value) {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    if inputs.is_empty() {
        log.line("warning", "No file to copy.");
        return Ok(());
    }
    let Ok(output) = path(node, "output") else {
        log.line("warning", "No output folder is given: nothing is copied.");
        return Ok(());
    };
    // Where each file or folder goes, in the order of the inputs.
    let mut copies: Vec<(PathBuf, PathBuf)> = Vec::new();
    for input in inputs.iter().filter(|i| !i.is_empty()) {
        let found = matching(input);
        if found.is_empty() {
            log.line("warning", &format!("Nothing found at {input}."));
        }
        for from in found {
            if copies.iter().any(|(other, _)| *other == from) {
                continue;
            }
            let to = match from.file_name() {
                Some(name) if !from.is_dir() => output.join(name),
                _ => output.clone(),
            };
            if !from.is_dir()
                && let Some((other, _)) = copies.iter().find(|(_, t)| *t == to)
            {
                return Err(format!(
                    "{} and {} would both be copied to {}.",
                    other.display(),
                    from.display(),
                    to.display()
                ));
            }
            copies.push((from, to));
        }
    }
    if copies.is_empty() {
        return Err("Input files listed, but nothing to copy.".into());
    }
    std::fs::create_dir_all(&output).map_err(|e| format!("{}: {e}", output.display()))?;
    let real_output =
        std::fs::canonicalize(&output).map_err(|e| format!("{}: {e}", output.display()))?;
    for (from, to) in &copies {
        if from.is_dir() {
            // It would copy its own copies.
            if std::fs::canonicalize(from).is_ok_and(|f| real_output.starts_with(f)) {
                return Err(format!(
                    "Cannot copy the folder {} into itself ({}).",
                    from.display(),
                    to.display()
                ));
            }
            log.info(&format!(
                "Copying folder {} into {}",
                from.display(),
                to.display()
            ));
            copy_folder(from, to)?;
        } else {
            log.info(&format!(
                "Copying file {} to {}",
                from.display(),
                to.display()
            ));
            copy_file(from, to)?;
        }
    }
    Ok(())
}

fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    // Copying a file onto itself would empty it.
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(from), std::fs::canonicalize(to))
        && a == b
    {
        return Err(format!(
            "{} is already in the output folder.",
            from.display()
        ));
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("{} to {}: {e}", from.display(), to.display()))
}

/// Copies what a folder contains into another, which may have files already.
fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    std::fs::create_dir_all(to).map_err(|e| failed(to, e))?;
    for entry in std::fs::read_dir(from).map_err(|e| failed(from, e))? {
        let entry = entry.map_err(|e| failed(from, e))?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            copy_folder(&source, &target)?;
        } else {
            copy_file(&source, &target)?;
        }
    }
    Ok(())
}

/// The files and folders a path with `*`, `?` and `[...]` stands for, sorted;
/// one that exists as it is written stands for itself.
fn matching(pattern: &str) -> Vec<PathBuf> {
    let whole = Path::new(pattern);
    if whole.exists() {
        return vec![whole.into()];
    }
    let mut found = vec![PathBuf::new()];
    for part in whole.components() {
        let text = part.as_os_str().to_string_lossy();
        let name = match part {
            Component::Normal(_) if text.contains(['*', '?', '[']) => wildcard(&text),
            _ => None,
        };
        found = match name {
            None => found.iter().map(|f| f.join(part)).collect(),
            Some(name) => found
                .iter()
                .flat_map(|folder| {
                    let listed = match folder.as_os_str().is_empty() {
                        true => Path::new("."),
                        false => folder,
                    };
                    let mut names: Vec<_> = std::fs::read_dir(listed)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|entry| entry.file_name())
                        .filter(|n| {
                            let n = n.to_string_lossy();
                            // Hidden files are only meant when asked for.
                            (text.starts_with('.') || !n.starts_with('.')) && name.is_match(&n)
                        })
                        .collect();
                    names.sort();
                    names.into_iter().map(|n| folder.join(n))
                })
                .collect(),
        };
    }
    found.retain(|f| f.exists());
    found
}

/// A file name with wildcards, as Python's `fnmatch` reads it.
fn wildcard(name: &str) -> Option<Regex> {
    let mut out = String::from("(?s)^");
    let mut rest = name;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        // A `]` right after the opening is one of the characters.
        let class = (c == '[')
            .then(|| {
                let skip = rest.chars().take_while(|c| *c == '!').take(1).count();
                let skip = skip + usize::from(rest[skip..].starts_with(']'));
                rest[skip..].find(']').map(|end| skip + end)
            })
            .flatten();
        match (c, class) {
            ('*', _) => out.push_str(".*"),
            ('?', _) => out.push('.'),
            (_, Some(end)) => {
                let (not, set) = match rest[..end].strip_prefix('!') {
                    Some(set) => ("^", set),
                    None => ("", &rest[..end]),
                };
                out.push('[');
                out.push_str(not);
                for c in set.chars() {
                    if !c.is_alphanumeric() && c != '-' {
                        out.push('\\');
                    }
                    out.push(c);
                }
                out.push(']');
                rest = &rest[end + 1..];
            }
            _ => out.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
        }
    }
    out.push('$');
    Regex::new(&out).ok()
}

/// Fails when too few of the views have a pose and an intrinsic; else
/// writes the scene as it is.
fn sfm_checking(node: &Node, log: &mut Log) -> Result<(), String> {
    let data = load(&path(node, "input")?, log)?;
    let total = data.views.len();
    let valid = (data.views.values())
        .filter(|v| data.camera(v).is_some())
        .count();
    // Upstream divides by zero here.
    if total == 0 {
        return Err("The scene has no views".into());
    }
    let ratio = 100.0 * valid as f64 / total as f64;
    log.info(&format!("Total views: {total}"));
    log.info(&format!("Reconstructed views: {valid}"));
    log.info(&format!(
        "Percentage of reconstructed views: {}",
        python::float(ratio)
    ));
    let expected = find(&node.inputs, "poseCompletion")
        .and_then(|a| a.value().as_f64())
        .unwrap_or(0.0);
    if ratio < expected {
        log.line(
            "error",
            "Percentage of reconstructed views is insufficient.",
        );
        return Err(format!(
            "Expected {}, got {}.",
            python::float(expected),
            python::float(ratio)
        ));
    }
    save(&data, &path(node, "output")?)
}

/// Splits the views by an expression over each: those it selects, and the
/// others, each in a scene of its own without what they do not use.
fn sfm_filter(node: &Node, log: &mut Log) -> Result<(), String> {
    let input = path(node, "inputFile")?;
    log.info(&format!("Open input file {}", input.display()));
    let text = find(&node.inputs, "expression")
        .and_then(|a| a.value().as_str().map(str::to_owned))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "True".into());
    let data = av_sfmdata::load(&input).map_err(|e| format!("Cannot open input: {e}"))?;
    let filter = Filter::parse(&text).map_err(|e| format!("Invalid expression: {e}"))?;
    let variables = filter.variables();
    log.info("Variables used :");
    for variable in &variables {
        log.info(&format!("- {variable}"));
    }
    let mut observed: BTreeMap<IndexT, i64> = BTreeMap::new();
    if variables.contains("observedLandmarks") {
        log.info("observedLandmarks have to be precomputed.");
        for landmark in data.landmarks.values() {
            for view in landmark.observations.keys() {
                *observed.entry(*view).or_default() += 1;
            }
        }
    }
    let mut selected = BTreeSet::new();
    for (&id, view) in &data.views {
        let info = filter::View {
            id: i64::from(id),
            frame_id: i64::from(view.frame.unwrap_or(av_core::UNDEFINED_INDEX)),
            path: &view.image.path,
            observed_landmarks: observed.get(&id).copied().unwrap_or(0),
        };
        if filter
            .selects(&info)
            .map_err(|e| format!("Expression: {e}"))?
        {
            selected.insert(id);
        }
    }
    log.info(&format!(
        "{}/{} views selected.",
        selected.len(),
        data.views.len()
    ));
    for (output, chosen) in [
        ("outputSfMData_selected", true),
        ("outputSfMData_unselected", false),
    ] {
        let Ok(file) = path(node, output) else {
            continue;
        };
        let mut part = data.clone();
        part.views.retain(|id, _| selected.contains(id) == chosen);
        part.repair();
        let which = if chosen { "selected" } else { "unselected" };
        log.info(&format!("Saving {which} sfmData to {}.", file.display()));
        save(&part, &file)?;
    }
    Ok(())
}

/// Runs ExifTool on each image of a scene: its metadata in a file per view,
/// and with `insertInSfm` in the views of a copy of the scene.
fn extract_metadata(node: &Node, log: &mut Log, exiftool: &str) -> Result<(), String> {
    let text = |name: &str| {
        find(&node.inputs, name)
            .map(|a| match a.value() {
                Value::String(s) => s,
                other => other.to_string(),
            })
            .unwrap_or_default()
    };
    let input = text("input");
    if !input.to_lowercase().ends_with(".sfm") {
        return Err("This node need to have a sfmData connected as input.".into());
    }
    let output = path(node, "output")?;
    std::fs::create_dir_all(&output).map_err(|e| format!("{}: {e}", output.display()))?;
    let extension = text("extension");
    let keep_name = text("keepFilename") == "true";
    let insert = text("insertInSfm") == "true";
    // Upstream gives them to a shell; here they are split as one would.
    let arguments = crate::compute::split_command(text("arguments").trim())
        .map_err(|e| format!("arguments: {e}"))?;
    let mut data = av_sfmdata::load(Path::new(&input)).map_err(|e| format!("{input}: {e}"))?;
    let run = |args: Vec<&std::ffi::OsStr>| {
        crate::compute::program(exiftool)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("{exiftool}: {e}"))
    };
    for (&id, view) in &mut data.views {
        let image = view.image.path.clone();
        log.info(&format!("Processing {image}"));
        let stem = match keep_name {
            true => Path::new(&image)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            false => id.to_string(),
        };
        let file = output.join(format!("{stem}.{extension}"));
        let image_arg = std::ffi::OsStr::new(&image);
        let extra = arguments.iter().map(std::ffi::OsStr::new);
        let result = match extension.as_str() {
            "xmp" => {
                let mut args = vec![std::ffi::OsStr::new("-tagsfromfile"), image_arg];
                args.extend(extra);
                args.push(file.as_os_str());
                run(args)?
            }
            _ => {
                let mut args: Vec<&std::ffi::OsStr> = Vec::new();
                if extension == "xml" {
                    args.push(std::ffi::OsStr::new("-X"));
                }
                args.extend(extra);
                args.push(image_arg);
                let result = run(args)?;
                std::fs::write(&file, &result.stdout)
                    .map_err(|e| format!("{}: {e}", file.display()))?;
                result
            }
        };
        let error = String::from_utf8_lossy(&result.stderr);
        if !error.is_empty() {
            return Err(error.trim_end().to_owned());
        }
        if !file.exists() {
            log.info(&format!("No metadata extracted for file {image}"));
        } else if insert {
            let mut args: Vec<&std::ffi::OsStr> =
                arguments.iter().map(std::ffi::OsStr::new).collect();
            args.push(image_arg);
            let listed = run(args)?;
            for line in String::from_utf8_lossy(&listed.stdout).lines() {
                // ExifTool's version is not the image's: upstream skips the
                // first line for it, whichever it is.
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                let key = key.trim();
                if key == "ExifTool Version Number" {
                    continue;
                }
                view.image
                    .metadata
                    .insert(format!("ExifTool:{key}"), value.trim().to_owned());
            }
        }
    }
    if insert {
        let stem = Path::new(&input)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        save(&data, &output.join(format!("{stem}.sfm")))?;
    }
    log.info("Metadata extraction end");
    Ok(())
}

/// What `IntrinsicsEditing` takes as "keep": for values that must be
/// positive, and for offsets and coordinates, which can be negative.
const AUTO: f64 = -1.0;

/// The value of an `IntrinsicsEditing` field, or `None` when it keeps the
/// input's or is not shown for the camera type.
fn edited(node: &Node, name: &str) -> Result<Option<f64>, String> {
    let Some(attribute) = find(&node.inputs, name).filter(|a| a.enabled) else {
        return Ok(None);
    };
    let value = attribute.value().as_f64().unwrap_or(AUTO);
    let auto = attribute.desc.auto_value.as_ref().and_then(Value::as_f64);
    if Some(value) == auto {
        return Ok(None);
    }
    if auto == Some(AUTO) && value <= 0.0 {
        return Err(format!(
            "Invalid value for {name}: {} (must be positive).",
            python::float(value)
        ));
    }
    Ok(Some(value))
}

fn pair(v: Vector2<f64>) -> String {
    format!("({}, {})", python::float(v.x), python::float(v.y))
}

/// Sets by hand what the one intrinsic of a scene has: sensor, focal length,
/// pixel ratio, principal point, fisheye circle and locks.
fn intrinsics_editing(node: &Node, log: &mut Log) -> Result<(), String> {
    let text = |name: &str| {
        find(&node.inputs, name)
            .and_then(|a| a.value().as_str().map(str::to_owned))
            .unwrap_or_default()
    };
    let input = path(node, "input")?;
    let mut data = av_sfmdata::load(&input)
        .map_err(|e| format!("Can't open the SfMData file at {}: {e}", input.display()))?;
    if data.intrinsics.len() != 1 {
        return Err(format!(
            "The input SfMData must contain exactly one intrinsic, found {}.",
            data.intrinsics.len()
        ));
    }
    let (&id, intrinsic) = data.intrinsics.iter_mut().next().expect("one intrinsic");
    let camera_type = text("cameraType");
    let input_type = match intrinsic.model() {
        CameraModel::Pinhole => "pinhole",
        CameraModel::Equidistant => "equidistant",
        CameraModel::Equirectangular => "equirectangular",
    };
    if input_type != camera_type {
        return Err(format!(
            "The input intrinsic {id} is of type '{input_type}', but the selected camera type is '{camera_type}'."
        ));
    }
    let mut change =
        |label: &str, old: String, new: String| log.info(&format!("{label}: {old} -> {new}"));
    let float = python::float;

    // In millimetres, before the sensor changes: a new sensor width keeps it
    // in millimetres, not in pixels.
    let input_focal = intrinsic.focal_length();
    let input_ratio = intrinsic.pixel_aspect_ratio();
    let sensor_width = edited(node, "sensorWidth")?;
    if let Some(width) = sensor_width {
        change(
            "Sensor width (mm)",
            float(intrinsic.sensor_width),
            float(width),
        );
        intrinsic.sensor_width = width;
    }
    if let Some(height) = edited(node, "sensorHeight")? {
        change(
            "Sensor height (mm)",
            float(intrinsic.sensor_height),
            float(height),
        );
        intrinsic.sensor_height = height;
    }

    let focal = edited(node, "focalLength")?;
    let ratio = edited(node, "pixelAspectRatio")?;
    if focal.is_some() || ratio.is_some() || sensor_width.is_some() {
        let (millimetres, ratio) = (focal.unwrap_or(input_focal), ratio.unwrap_or(input_ratio));
        // A value kept from the input can be invalid, such as a ratio from a
        // null scale.
        for (label, value) in [
            ("focal length (mm)", millimetres),
            ("pixel aspect ratio", ratio),
            ("sensor width (mm)", intrinsic.sensor_width),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(format!(
                    "Invalid {label}: {}. Set it explicitly to a positive value.",
                    float(value)
                ));
            }
        }
        change("Focal length (mm)", float(input_focal), float(millimetres));
        change("Pixel aspect ratio", float(input_ratio), float(ratio));
        let old = intrinsic.scale;
        intrinsic.set_focal_length(millimetres, ratio, FocalAxis::Y);
        let scale = intrinsic.scale;
        if scale.iter().any(|s| !s.is_finite() || *s <= 0.0) {
            return Err(format!(
                "The focal length edit gives an invalid focal length in pixels: [{}, {}].",
                float(scale.x),
                float(scale.y)
            ));
        }
        change("Focal length (px)", pair(old), pair(scale));
        // The prior follows the focal length; an unused one stays unused,
        // unless the focal length itself is edited.
        let old = intrinsic.initial_scale;
        if old.x > 0.0 || focal.is_some() {
            intrinsic.initial_scale = scale;
            change("Initial focal length (px)", pair(old), pair(scale));
        }
    }

    let (x, y) = (
        edited(node, "principalPoint.x")?,
        edited(node, "principalPoint.y")?,
    );
    if x.is_some() || y.is_some() {
        let old = intrinsic.offset;
        let new = Vector2::new(x.unwrap_or(old.x), y.unwrap_or(old.y));
        change("Principal point offset (px)", pair(old), pair(new));
        intrinsic.offset = new;
    }

    if camera_type == "equidistant"
        && let Projection::Equidistant(circle) = &mut intrinsic.projection
    {
        if let Some(x) = edited(node, "circleCenter.x")? {
            change(
                "Fisheye circle center X (px)",
                float(circle.center.x),
                float(x),
            );
            circle.center.x = x;
        }
        if let Some(y) = edited(node, "circleCenter.y")? {
            change(
                "Fisheye circle center Y (px)",
                float(circle.center.y),
                float(y),
            );
            circle.center.y = y;
        }
        if let Some(radius) = edited(node, "circleRadius")? {
            change(
                "Fisheye circle radius (px)",
                float(circle.radius),
                float(radius),
            );
            circle.radius = radius;
        }
    }

    for (name, label, flag) in [
        ("intrinsicLocked", "Intrinsic", &mut intrinsic.locked),
        (
            "focalLengthLocked",
            "Focal length",
            &mut intrinsic.scale_locked,
        ),
        (
            "pixelAspectRatioLocked",
            "Pixel aspect ratio",
            &mut intrinsic.ratio_locked,
        ),
        (
            "principalPointLocked",
            "Principal point",
            &mut intrinsic.offset_locked,
        ),
    ] {
        let locked = match text(name).as_str() {
            "lock" => true,
            "unlock" => false,
            _ => continue,
        };
        let python_bool = |b: bool| if b { "True" } else { "False" }.to_owned();
        change(
            &format!("{label} locked"),
            python_bool(*flag),
            python_bool(locked),
        );
        *flag = locked;
    }

    let output = path(node, "output")?;
    save(&data, &output).map_err(|e| format!("Can't save the SfMData file: {e}"))?;
    log.info(&format!("Saved the edited SfMData to {}", output.display()));
    Ok(())
}

/// Each view's camera becomes a pose of its own; the rigs are gone.
fn sfm_pose_flattening(node: &Node, log: &mut Log) -> Result<(), String> {
    let mut data = load(&path(node, "input")?, log)?;
    flatten(&mut data);
    save(&data, &path(node, "output")?)
}

fn flatten(data: &mut SfmData) {
    let poses: BTreeMap<IndexT, CameraPose> = (data.views.iter())
        .filter_map(|(&id, view)| Some((id, data.pose_of(view)?)))
        .collect();
    for (&id, view) in &mut data.views {
        view.pose = Some(id);
        view.rig = None;
    }
    data.rigs.clear();
    data.poses = poses;
}

/// Takes a calibrated rig's intrinsics, and its sub-poses as the poses of
/// the views.
fn sfm_rig_applying(node: &Node, log: &mut Log) -> Result<(), String> {
    let mut data = load(&path(node, "input")?, log)?;
    let calibrated = load(&path(node, "rig")?, log)?;
    apply_rig(&mut data, calibrated)?;
    save(&data, &path(node, "output")?)
}

fn apply_rig(data: &mut SfmData, calibrated: SfmData) -> Result<(), String> {
    if data.intrinsics.len() != calibrated.intrinsics.len() {
        return Err("Incompatible number of intrinsics".into());
    }
    data.intrinsics = calibrated.intrinsics;
    let [rig] = Vec::from_iter(calibrated.rigs.values())
        .try_into()
        .map_err(|_| "Invalid number of rigs")?;
    if rig.sub_poses.len() != data.views.len() {
        return Err("Invalid number of views".into());
    }
    if (rig.sub_poses.iter()).any(|s| s.status == SubPoseStatus::Uninitialized) {
        return Err("Rig is not calibrated".into());
    }
    for (&id, view) in &mut data.views {
        let sub_pose = (view.rig)
            .and_then(|member| rig.sub_poses.get(member.sub_pose as usize))
            .ok_or_else(|| format!("View {id} has no place in the rig"))?;
        data.poses.insert(
            id,
            CameraPose {
                pose: sub_pose.pose.clone(),
                locked: false,
                rotation_only: false,
                removable: true,
                uncertainty: [0.0; 6],
            },
        );
        view.pose = Some(id);
        view.rig = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTRINSIC: &str = r#"{"intrinsicId": "0", "width": "100", "height": "100",
        "sensorWidth": "4.89", "sensorHeight": "3.6675", "serialNumber": "s", "type": "pinhole",
        "offsetLocked": "false", "scaleLocked": "false", "distortionLocked": "false",
        "initializationMode": "estimated", "initialFocalLength": "4", "focalLength": "4",
        "pixelRatio": "1", "pixelRatioLocked": "true", "principalPoint": ["0", "0"],
        "distortionInitializationMode": "none", "distortionParams": ["0", "0", "0"],
        "undistortionOffset": ["0", "0"], "undistortionParams": "",
        "distortionType": "radialk3", "undistortionType": "none", "locked": "false"}"#;

    fn view(id: u32, pose: Option<u32>, rig: Option<(u32, u32)>) -> String {
        let pose = pose.map_or(String::new(), |p| format!(r#""poseId": "{p}","#));
        let rig = rig.map_or(String::new(), |(r, s)| {
            format!(r#""rigId": "{r}", "subPoseId": "{s}", "isPoseIndependant": "false","#)
        });
        format!(
            r#"{{"viewId": "{id}", {pose} {rig} "intrinsicId": "0",
                "path": "/i/{id}.jpg", "width": "100", "height": "100", "metadata": {{}}}}"#
        )
    }

    fn pose(rotation: [f64; 9], center: [f64; 3]) -> String {
        format!(r#"{{"rotation": {rotation:?}, "center": {center:?}}}"#)
    }

    const TURNED: [f64; 9] = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    const SAME: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

    /// Two views on a rig turned about z, one on its own, one without pose.
    fn scene(folder: &Path, name: &str, poses: bool, status: &str) -> PathBuf {
        let views = [
            view(1, Some(10), Some((0, 0))),
            view(2, Some(10), Some((0, 1))),
            view(3, Some(20), None),
            view(4, None, None),
        ];
        let poses = if poses {
            format!(
                r#"[{{"poseId": "10", "pose": {{"transform": {}, "locked": "1"}}}},
                    {{"poseId": "20", "pose": {{"transform": {}}}}}]"#,
                pose(TURNED, [1.0, 2.0, 3.0]),
                pose(SAME, [5.0, 5.0, 5.0])
            )
        } else {
            "[]".into()
        };
        // Seen by a view with a camera and one without; by the latter alone.
        let observation = |view: u32| {
            format!(
                r#"{{"observationId": "{view}", "featureId": "0", "x": ["1", "2"], "scale": "1"}}"#
            )
        };
        let landmark = |id: u32, views: &[u32]| {
            let observations: Vec<String> = views.iter().map(|&v| observation(v)).collect();
            format!(
                r#"{{"landmarkId": "{id}", "descType": "sift", "color": ["1", "2", "3"],
                    "X": ["0", "0", "1"], "observations": [{}]}}"#,
                observations.join(",")
            )
        };
        let structure = format!("[{}, {}]", landmark(1, &[1, 4]), landmark(2, &[4]));
        let text = format!(
            r#"{{"version": ["1", "2", "14"], "views": [{}], "intrinsics": [{INTRINSIC}],
                "structure": {structure}, "poses": {poses}, "rigs": [{{"rigId": "0", "subPoses": [
                    {{"status": "{status}", "pose": {}}},
                    {{"status": "{status}", "pose": {}}}]}}]}}"#,
            views.join(","),
            pose(SAME, [0.0, 0.0, 0.0]),
            pose(SAME, [1.0, 0.0, 0.0]),
        );
        let path = folder.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn folder(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/test-process")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn poses_flattened() {
        let dir = folder("flatten");
        let mut data = av_sfmdata::load(&scene(&dir, "in.sfm", true, "estimated")).unwrap();
        flatten(&mut data);
        save(&data, &dir.join("out.sfm")).unwrap();
        let data = av_sfmdata::load(&dir.join("out.sfm")).unwrap();
        assert!(data.rigs.is_empty());
        assert!(data.views.values().all(|v| v.rig.is_none()));
        assert_eq!(Vec::from_iter(data.poses.keys().copied()), [1, 2, 3]);
        assert_eq!(data.views[&4].pose, Some(4));
        // The rig's pose and flags, and for the second view its place in the rig:
        // one unit along the rig's x, which is the world's -y.
        let rig = &data.poses[&1];
        assert!(rig.locked);
        assert_eq!(rig.pose.center, nalgebra::Vector3::new(1.0, 2.0, 3.0));
        let second = &data.poses[&2].pose;
        assert_eq!(second.rotation, rig.pose.rotation);
        assert!((second.center - nalgebra::Vector3::new(1.0, 1.0, 3.0)).norm() < 1e-12);
        assert_eq!(
            data.poses[&3].pose.center,
            nalgebra::Vector3::new(5.0, 5.0, 5.0)
        );
    }

    #[test]
    fn rig_applied() {
        let dir = folder("rig");
        let input = scene(&dir, "in.sfm", false, "uninitialized");
        let calibrated = scene(&dir, "rig.sfm", true, "estimated");
        let mut data = av_sfmdata::load(&input).unwrap();
        // As many sub-poses as views, as upstream wants.
        data.views.retain(|&id, _| id <= 2);
        let rig = av_sfmdata::load(&calibrated).unwrap();
        apply_rig(&mut data, rig.clone()).unwrap();
        assert_eq!(
            data.poses[&2].pose.center,
            nalgebra::Vector3::new(1.0, 0.0, 0.0)
        );
        assert_eq!(data.views[&2].pose, Some(2));
        assert!(data.views.values().all(|v| v.rig.is_none()));

        let mut uncalibrated = rig.clone();
        uncalibrated.rigs.get_mut(&0).unwrap().sub_poses[1].status = SubPoseStatus::Uninitialized;
        let mut data = av_sfmdata::load(&input).unwrap();
        data.views.retain(|&id, _| id <= 2);
        assert_eq!(
            apply_rig(&mut data.clone(), uncalibrated),
            Err("Rig is not calibrated".into())
        );
        let mut all = av_sfmdata::load(&input).unwrap();
        assert_eq!(
            apply_rig(&mut all, rig),
            Err("Invalid number of views".into())
        );
    }

    /// Through the node: views with a camera, against `poseCompletion`.
    #[test]
    fn sfm_checked() {
        let dir = folder("checking");
        let input = scene(&dir, "in.sfm", true, "estimated");
        let check = |completion: f64| {
            let project = crate::Project::parse(&format!(
                r#"{{"header": {{}}, "graph": {{"SfMChecking_1": {{"nodeType": "SfMChecking",
                    "inputs": {{"input": {:?}, "poseCompletion": {completion}}}}}}}}}"#,
                input.to_str().unwrap()
            ))
            .unwrap();
            let context = crate::Context {
                cache_dir: dir.join("cache").to_str().unwrap().into(),
                ..crate::Context::default()
            };
            let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
            let node = node.unwrap();
            assert!(ported(&node));
            let mut log = Vec::new();
            let result = run(&node, 0, &mut log);
            (
                result,
                String::from_utf8(log).unwrap(),
                path(&node, "output").unwrap(),
            )
        };
        // Three of the four views have a camera.
        let (result, log, output) = check(75.0);
        assert_eq!(result, Ok(()), "{log}");
        assert!(
            log.contains("[info] Percentage of reconstructed views: 75.0"),
            "{log}"
        );
        assert_eq!(av_sfmdata::load(&output).unwrap().views.len(), 4);
        std::fs::remove_file(&output).unwrap();
        let (result, log, output) = check(80.0);
        assert_eq!(result, Err("Expected 80.0, got 75.0.".into()));
        assert!(log.contains("[error] Percentage of reconstructed views is insufficient."));
        assert!(!output.exists());
    }

    /// Through the node: the views split, each part without what it does
    /// not use.
    #[test]
    fn sfm_filtered() {
        let dir = folder("filter");
        let input = scene(&dir, "in.sfm", true, "estimated");
        let project = crate::Project::parse(&format!(
            r#"{{"header": {{}}, "graph": {{"SfMFilter_1": {{"nodeType": "SfMFilter",
                "inputs": {{"inputFile": {:?}, "expression": "id <= 2 or contains(path, '/4.')"}}}}}}}}"#,
            input.to_str().unwrap()
        ))
        .unwrap();
        let context = crate::Context {
            cache_dir: dir.join("cache").to_str().unwrap().into(),
            ..crate::Context::default()
        };
        let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
        let node = node.unwrap();
        let mut log = Vec::new();
        let result = run(&node, 0, &mut log);
        let log = String::from_utf8(log).unwrap();
        assert_eq!(result, Ok(()), "{log}");
        assert!(log.contains("[info] 3/4 views selected."), "{log}");
        assert!(log.contains("[info] - contains\n"), "{log}");
        let part = |name: &str| av_sfmdata::load(&path(&node, name).unwrap()).unwrap();
        let selected = part("outputSfMData_selected");
        assert_eq!(Vec::from_iter(selected.views.keys().copied()), [1, 2, 4]);
        assert_eq!(Vec::from_iter(selected.poses.keys().copied()), [10]);
        assert_eq!(selected.rigs.len(), 1);
        // Observations by views without a camera go, and landmarks left without any.
        assert_eq!(Vec::from_iter(selected.landmarks.keys().copied()), [1]);
        assert_eq!(
            Vec::from_iter(selected.landmarks[&1].observations.keys().copied()),
            [1]
        );
        let unselected = part("outputSfMData_unselected");
        assert_eq!(Vec::from_iter(unselected.views.keys().copied()), [3]);
        assert_eq!(Vec::from_iter(unselected.poses.keys().copied()), [20]);
        assert_eq!(unselected.intrinsics.len(), 1);
        assert!(unselected.landmarks.is_empty());
    }

    /// Runs a node of a type on the test scene with these inputs.
    fn run_node(
        dir: &Path,
        node_type: &str,
        inputs: &str,
    ) -> (Result<(), String>, String, PathBuf) {
        let project = crate::Project::parse(&format!(
            r#"{{"header": {{}}, "graph": {{"{node_type}_1": {{"nodeType": "{node_type}",
                "inputs": {inputs}}}}}}}"#
        ))
        .unwrap();
        let context = crate::Context {
            cache_dir: dir.join("cache").to_str().unwrap().into(),
            ..crate::Context::default()
        };
        let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
        let node = node.unwrap();
        let mut log = Vec::new();
        let result = run(&node, 0, &mut log);
        (
            result,
            String::from_utf8(log).unwrap(),
            path(&node, "output").unwrap(),
        )
    }

    #[test]
    fn intrinsic_edited() {
        let dir = folder("intrinsics");
        let input = scene(&dir, "in.sfm", true, "estimated");
        let input = format!("{:?}", input.to_str().unwrap());
        // The sensor twice as wide, the focal length twice as long: the same
        // focal length in pixels, 4 mm over 4.89 for 100 pixels.
        let (result, log, output) = run_node(
            &dir,
            "IntrinsicsEditing",
            &format!(
                r#"{{"input": {input}, "sensorWidth": 9.78, "focalLength": 8.0,
                    "principalPoint": {{"x": 2.5}}, "focalLengthLocked": "lock",
                    "intrinsicLocked": "unlock"}}"#
            ),
        );
        assert_eq!(result, Ok(()), "{log}");
        assert!(
            log.contains("[info] Focal length (mm): 4.0 -> 8.0"),
            "{log}"
        );
        assert!(
            log.contains("[info] Focal length locked: False -> True"),
            "{log}"
        );
        let data = av_sfmdata::load(&output).unwrap();
        let intrinsic = &data.intrinsics[&0];
        let pixels = 8.0 * 100.0 / 9.78;
        assert_eq!(intrinsic.scale, Vector2::new(pixels, pixels));
        assert_eq!(intrinsic.initial_scale, intrinsic.scale);
        assert_eq!(intrinsic.offset, Vector2::new(2.5, 0.0));
        assert_eq!(intrinsic.sensor_width, 9.78);
        assert!(intrinsic.scale_locked && !intrinsic.locked);
        assert!((intrinsic.focal_length() - 8.0).abs() < 1e-12);

        let (result, ..) = run_node(
            &dir,
            "IntrinsicsEditing",
            &format!(r#"{{"input": {input}, "focalLength": -5.0}}"#),
        );
        assert_eq!(
            result,
            Err("Invalid value for focalLength: -5.0 (must be positive).".into())
        );
        let (result, ..) = run_node(
            &dir,
            "IntrinsicsEditing",
            &format!(r#"{{"input": {input}, "cameraType": "equidistant"}}"#),
        );
        assert_eq!(
            result,
            Err("The input intrinsic 0 is of type 'pinhole', but the selected camera type is 'equidistant'.".into())
        );
    }

    /// With a stand-in for ExifTool that lists what it is given.
    #[cfg(unix)]
    #[test]
    fn metadata_extracted() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder("metadata");
        let input = scene(&dir, "in.sfm", true, "estimated");
        let exiftool = dir.join("exiftool");
        std::fs::write(
            &exiftool,
            "#!/bin/sh\nprintf 'ExifTool Version Number : 13.0\\nMake : Ap:ple\\nArgs : %s\\n' \"$*\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&exiftool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let project = crate::Project::parse(&format!(
            r#"{{"header": {{}}, "graph": {{"ExtractMetadata_1": {{"nodeType": "ExtractMetadata",
                "inputs": {{"input": {:?}, "insertInSfm": true, "keepFilename": true,
                            "arguments": "-a 'two words'"}}}}}}}}"#,
            input.to_str().unwrap()
        ))
        .unwrap();
        let context = crate::Context {
            cache_dir: dir.join("cache").to_str().unwrap().into(),
            ..crate::Context::default()
        };
        let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
        let node = node.unwrap();
        let mut log = Vec::new();
        let result = extract_metadata(&node, &mut Log(&mut log), exiftool.to_str().unwrap());
        let log = String::from_utf8(log).unwrap();
        assert_eq!(result, Ok(()), "{log}");
        let output = path(&node, "output").unwrap();
        let listed = std::fs::read_to_string(output.join("3.txt")).unwrap();
        assert_eq!(
            listed,
            "ExifTool Version Number : 13.0\nMake : Ap:ple\nArgs : -a two words /i/3.jpg\n"
        );
        let data = av_sfmdata::load(&output.join("in.sfm")).unwrap();
        let metadata = &data.views[&3].image.metadata;
        assert_eq!(metadata["ExifTool:Make"], "Ap:ple");
        assert_eq!(metadata["ExifTool:Args"], "-a two words /i/3.jpg");
        assert!(!metadata.contains_key("ExifTool:ExifTool Version Number"));
        assert!(log.contains("[info] Metadata extraction end"));
    }

    /// Runs `CopyFiles` on these inputs.
    fn copy(dir: &Path, inputs: &[&str], output: &Path) -> (Result<(), String>, String) {
        let inputs: Vec<PathBuf> = inputs.iter().map(|i| dir.join(i)).collect();
        let project = crate::Project::parse(
            &json!({"header": {}, "graph": {"CopyFiles_1": {"nodeType": "CopyFiles",
                "inputs": {"inputFiles": inputs, "output": output}}}})
            .to_string(),
        )
        .unwrap();
        let context = crate::Context {
            cache_dir: dir.join("cache").to_str().unwrap().into(),
            ..crate::Context::default()
        };
        let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
        let node = node.unwrap();
        assert!(ported(&node));
        let mut log = Vec::new();
        let result = run(&node, 0, &mut log);
        (result, String::from_utf8(log).unwrap())
    }

    #[test]
    fn files_copied() {
        let dir = folder("copy");
        std::fs::create_dir_all(dir.join("in/sub")).unwrap();
        for name in [
            "in/mesh.obj",
            "in/t_1001.exr",
            "in/t_1002.exr",
            "in/t.mtl",
            "in/sub/a",
        ] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        let read = |path: &str| std::fs::read_to_string(dir.join(path)).unwrap();
        let list = |path: &str| {
            let mut names: Vec<_> = std::fs::read_dir(dir.join(path))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };

        // Files and patterns, into a folder that is made; what is missing is told.
        let out = dir.join("new/out");
        let (result, log) = copy(&dir, &["in/mesh.obj", "in/t_*.exr", "in/none"], &out);
        assert_eq!(result, Ok(()), "{log}");
        assert_eq!(list("new/out"), ["mesh.obj", "t_1001.exr", "t_1002.exr"]);
        assert_eq!(read("new/out/t_1002.exr"), "in/t_1002.exr");
        assert!(log.contains("[warning] Nothing found at"), "{log}");

        // What a folder contains, over what is there.
        std::fs::write(dir.join("in/mesh.obj"), "changed").unwrap();
        assert_eq!(copy(&dir, &["in"], &out).0, Ok(()));
        assert_eq!(
            list("new/out"),
            ["mesh.obj", "sub", "t.mtl", "t_1001.exr", "t_1002.exr"]
        );
        assert_eq!(read("new/out/mesh.obj"), "changed");
        assert_eq!(read("new/out/sub/a"), "in/sub/a");

        // Nothing is lost by copying onto itself, into itself or over another input.
        assert!(copy(&dir, &["in/mesh.obj"], &dir.join("in")).0.is_err());
        assert_eq!(read("in/mesh.obj"), "changed");
        assert!(copy(&dir, &["in"], &dir.join("in/sub/deep")).0.is_err());
        let (result, _) = copy(&dir, &["in/mesh.obj", "new/out/mesh.obj"], &dir.join("two"));
        assert!(result.unwrap_err().contains("would both be copied"));

        assert!(copy(&dir, &["in/none"], &out).0.is_err());
        assert_eq!(copy(&dir, &[], &out).0, Ok(()));
        assert_eq!(copy(&dir, &["in"], Path::new("")).0, Ok(()));
    }

    #[test]
    fn wildcards() {
        let matches = |pattern: &str, name: &str| wildcard(pattern).unwrap().is_match(name);
        assert!(matches("t_*.exr", "t_1001.exr"));
        assert!(!matches("t_*.exr", "t_1001xexr"));
        assert!(matches("a?c", "a\u{e9}c") && !matches("a?c", "ac"));
        assert!(matches("[a-c]1", "b1") && !matches("[!a-c]1", "b1"));
        assert!(matches("[]x]1", "]1") && matches("[!]]1", "x1"));
        assert!(matches("a[b", "a[b"));
    }

    /// Every node that is Python code is computed here, but for those named.
    #[test]
    fn python_nodes_ported() {
        let missing: Vec<&str> = crate::builtin()
            .iter()
            .filter(|t| t.mr_node_type == crate::desc::MrNodeType::Node)
            .filter(|t| process(&t.name).is_none())
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(missing, ["SketchfabUpload"]);
    }
}
