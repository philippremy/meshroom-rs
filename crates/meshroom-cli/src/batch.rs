//! Upstream's `meshroom_batch`: makes a project from a pipeline and computes it.

use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf, absolute},
};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use meshroom_core::{
    Project,
    compute::Options,
    import::{self, FilesByType},
    registry, templates,
};
use regex::Regex;
use serde_json::{Value, json};

use crate::{execute, flag};

/// The nodes that put results where the user wants them, upstream's `OutputNode`, and the input
/// that says where.
const OUTPUT_NODE: &str = "CopyFiles";
const OUTPUT: &str = "output";

pub fn command() -> Command {
    let value = |name: &'static str, shown: &'static str, help: &'static str| {
        Arg::new(name).long(name).value_name(shown).help(help)
    };
    let values = |name, shown, help| {
        value(name, shown, help)
            .num_args(0..)
            .action(ArgAction::Append)
    };
    let pipelines: Vec<String> = templates::registered(&templates::folders())
        .into_keys()
        .collect();
    let default = std::env::var("MESHROOM_DEFAULT_PIPELINE")
        .ok()
        .filter(|p| !p.is_empty())
        .unwrap_or("photogrammetry".into());
    Command::new("meshroom_batch")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Makes a Meshroom project from a pipeline, and computes it.")
        .after_help(
            "Example:\n  meshroom_batch -p photogrammetry -i photos -o results -s project.mg\n\n\
             meshroom_compute computes a project that is there already.",
        )
        .infer_long_args(true)
        .arg(
            values(
                "input",
                "[NODE=]PATH,...",
                "Images, or folders with them and the folders in those; for every CameraInit, \
                 or the one named",
            )
            .short('i'),
        )
        .arg(
            values(
                "inputRecursive",
                "[NODE=]FOLDER,...",
                "Folders with images at any depth",
            )
            .short('I'),
        )
        .arg(
            value("pipeline", "PIPELINE", "The pipeline, by name or as a file")
                .short('p')
                .default_value(default)
                .long_help(format!(
                    "The pipeline, by name or as a file (.mg, .mgt). By name there are:\n{}",
                    pipelines.join("\n")
                )),
        )
        .arg(
            values(
                "output",
                "FOLDER",
                "Where to copy the results. Also NODE=FOLDER, NODE.ATTRIBUTE=VALUE and \
                 TYPE:ATTRIBUTE=VALUE",
            )
            .short('o'),
        )
        .arg(
            value(
                "save",
                "PROJECT.mg",
                "Save the project, with its cache next to it",
            )
            .short('s')
            .value_parser(value_parser!(PathBuf)),
        )
        .arg(values(
            "graphInput",
            "NAME=VALUE",
            "Set an input of the pipeline's GraphInput node (also -gi)",
        ))
        .arg(
            value(
                "overrides",
                "FILE.json",
                "Values to set: {\"Node\": {\"attribute\": value}}",
            )
            .value_parser(value_parser!(PathBuf)),
        )
        .arg(values(
            "paramOverrides",
            "NODE.ATTRIBUTE=VALUE",
            "Values to set, of a node or as TYPE:ATTRIBUTE=VALUE of all of a type",
        ))
        .arg(
            value(
                "overrideCacheDir",
                "FOLDER",
                "With --save: the cache folder, which the project remembers",
            )
            .value_parser(value_parser!(PathBuf)),
        )
        .arg(value(
            "setInvalidationString",
            "TEXT",
            "A text that every node's cache then depends on",
        ))
        .arg(
            value("compute", "yes/no", "Whether to compute the project")
                .default_value("yes")
                .value_parser(clap::builder::BoolishValueParser::new()),
        )
        .arg(values(
            "toNode",
            "NODE",
            "Compute these nodes and what they depend on, not everything",
        ))
        .arg(flag(
            "forceStatus",
            "Compute even what is said to be submitted or running",
        ))
        .arg(flag(
            "forceCompute",
            "Compute even what is computed already",
        ))
        .args(crate::download_arguments())
        .arg(flag(
            "submit",
            "Compute on a render farm: not supported yet",
        ))
        .arg(value("submitter", "NAME", "With --submit").hide(true))
        .arg(value("submitLabel", "TEXT", "With --submit").hide(true))
        .arg(crate::verbose("warning"))
}

pub fn run(arguments: &ArgMatches) -> Result<(), String> {
    if arguments.get_flag("submit") {
        return Err("--submit is not supported yet: there are no render farm submitters".into());
    }
    let list =
        |name: &str| -> Vec<&String> { arguments.get_many(name).into_iter().flatten().collect() };
    let compute = *arguments.get_one::<bool>("compute").expect("has a default");
    let save = arguments
        .get_one::<PathBuf>("save")
        .map(|path| absolute(path).map_err(|e| format!("{}: {e}", path.display())))
        .transpose()?;

    let name = arguments
        .get_one::<String>("pipeline")
        .expect("has a default");
    let folders = templates::folders();
    let file = templates::find(name, &folders)?;
    let mut project = Project::load(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let outputs = list("output");
    if outputs.is_empty() {
        project.remove_type(OUTPUT_NODE);
    }
    // Only a pipeline that Meshroom knows is remembered.
    let source = templates::registered(&folders)
        .into_iter()
        .find(|(_, path)| *path == file)
        .map_or(
            Value::Null,
            |(name, _)| json!({ "name": name, "plugin": null }),
        );
    project.set_header("sourceTemplate", source);

    let cache = match &save {
        Some(path) => {
            if let Some(cache) = arguments.get_one::<PathBuf>("overrideCacheDir") {
                explicit_cache(&mut project, path, cache)?;
            }
            project.cache_dir(path)
        }
        None => absolute("MeshroomCache").map_err(|e| e.to_string())?,
    };

    if let Some(text) = arguments.get_one::<String>("setInvalidationString") {
        for name in names(&project, |t| t.mr_node_type.is_computed()) {
            set(&mut project, &name, "invalidation", text)?;
        }
    }
    inputs(
        &mut project,
        &cache,
        &by_node(&list("input")),
        &by_node(&list("inputRecursive")),
    )?;
    if let Some(input) = list("graphInput").first() {
        return Err(format!(
            "cannot set the graph input '{input}': GraphInput nodes are not supported yet"
        ));
    }
    if !outputs.is_empty() {
        set_outputs(&mut project, &outputs)?;
    } else if compute {
        println!(
            "No output set, results will be available in the cache folder: \"{}\"",
            cache.display()
        );
    }
    if let Some(path) = arguments.get_one::<PathBuf>("overrides") {
        set_from_file(&mut project, path)?;
    }
    for text in list("paramOverrides") {
        set_parameter(&mut project, text)?;
    }
    let targets = list("toNode")
        .into_iter()
        .map(|n| project.find_node(n).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;

    if let Some(path) = &save {
        let text = project.saved_text(registry(), &crate::context(&cache));
        let folder = path.parent().expect("an absolute path of a file");
        std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(path, text))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        println!("File successfully saved: \"{}\"", path.display());
    }
    if !compute {
        return Ok(());
    }
    let options = Options {
        force: arguments.get_flag("forceCompute"),
        force_status: arguments.get_flag("forceStatus"),
        ..Options::default()
    };
    execute::graph(arguments, &project, &cache, &targets, options)
}

/// The nodes of types that are so, in the order of their names.
fn names(project: &Project, is: impl Fn(&meshroom_core::desc::NodeType) -> bool) -> Vec<String> {
    let nodes = project.nodes().iter();
    nodes
        .filter(|(_, node)| {
            let node_type = node["nodeType"].as_str().unwrap_or_default();
            registry().get(node_type).is_some_and(&is)
        })
        .map(|(name, _)| name.clone())
        .collect()
}

fn set(project: &mut Project, node: &str, path: &str, text: &str) -> Result<(), String> {
    project
        .set_text(registry(), node, path, text)
        .map_err(|e| format!("{node}.{path}: {e}"))
}

/// Has the project name its cache folder, absolute and from its own.
fn explicit_cache(project: &mut Project, file: &Path, cache: &Path) -> Result<(), String> {
    let folder = file.parent().expect("an absolute path of a file");
    let cache = plain(&folder.join(cache));
    std::fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    project.set_header(
        "cacheDir",
        json!({
            "absoluteCacheDir": cache.display().to_string(),
            "relativeCacheDir": relative(&cache, folder),
        }),
    );
    Ok(())
}

/// The path without `.` and `..`.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// Python's `os.path.relpath`; the path itself if it is on another drive.
fn relative(path: &Path, from: &Path) -> String {
    let (to, from): (Vec<_>, Vec<_>) = (path.components().collect(), from.components().collect());
    if to.first() != from.first() {
        return path.display().to_string();
    }
    let common = to.iter().zip(&from).take_while(|(a, b)| a == b).count();
    let mut out: PathBuf = from[common..].iter().map(|_| "..").collect();
    out.extend(&to[common..]);
    if out.as_os_str().is_empty() {
        ".".into()
    } else {
        out.display().to_string()
    }
}

/// `node=a,b` and `c` by node; without one, those are for all of them.
fn by_node(inputs: &[&String]) -> BTreeMap<String, Vec<PathBuf>> {
    let mut found: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for input in inputs {
        // A file may have these characters in its name.
        let (node, paths) = match input.split_once('=') {
            Some((node, paths)) if !Path::new(input).exists() => (node, paths),
            _ => ("", input.as_str()),
        };
        let paths: Vec<PathBuf> = if Path::new(paths).exists() {
            vec![paths.into()]
        } else {
            paths.split(',').map(PathBuf::from).collect()
        };
        found.entry(node.into()).or_default().extend(paths);
    }
    found
}

/// Gives the nodes that take images theirs, as upstream's `CameraInit.initialize`.
fn inputs(
    project: &mut Project,
    cache: &Path,
    direct: &BTreeMap<String, Vec<PathBuf>>,
    recursive: &BTreeMap<String, Vec<PathBuf>>,
) -> Result<(), String> {
    if direct.is_empty() && recursive.is_empty() {
        return Ok(());
    }
    let nodes = names(project, |t| t.name == "CameraInit");
    for name in direct.keys().chain(recursive.keys()) {
        if !name.is_empty() && !nodes.contains(name) {
            return Err(format!(
                "no input node {name} in this pipeline; there are {}",
                nodes.join(", ")
            ));
        }
    }
    for (index, node) in nodes.iter().enumerate() {
        let of = |inputs: &BTreeMap<String, Vec<PathBuf>>| -> Vec<PathBuf> {
            let lists = [inputs.get(node), inputs.get("")];
            lists.into_iter().flatten().flatten().cloned().collect()
        };
        let (direct, recursive) = (of(direct), of(recursive));
        if direct.is_empty() && recursive.is_empty() {
            continue;
        }
        if let Some(path) = direct.iter().chain(&recursive).find(|p| !p.exists()) {
            return Err(format!("{} does not exist", path.display()));
        }
        let failed = |error: &dyn std::fmt::Display| format!("{node}: {error}");
        for list in ["viewpoints", "intrinsics"] {
            project
                .reset(registry(), node, list)
                .map_err(|e| failed(&e))?;
        }
        let mut images = FilesByType::of(&recursive, true).images;
        let scene = match &direct[..] {
            [file] if file.is_file() => {
                let extension = file.extension().and_then(|e| e.to_str());
                extension.is_some_and(|e| matches!(e, "sfm" | "json"))
            }
            _ => false,
        };
        if scene {
            let text = std::fs::read_to_string(&direct[0]).map_err(|e| failed(&e))?;
            let read = import::read_sfm(&text, registry())
                .map_err(|e| failed(&format!("{}: {e}", direct[0].display())))?;
            store(project, node, read)?;
        } else {
            let found = FilesByType::of(&direct, false);
            images.extend(found.images);
            if images.is_empty() {
                let videos = if found.videos.is_empty() {
                    ""
                } else {
                    " (the images of videos are taken by a KeyframeSelection node)"
                };
                return Err(failed(&format!("no images in what was given{videos}")));
            }
        }
        // One given twice, by its own path and in its folder, is one image.
        let mut seen = std::collections::HashSet::new();
        images.retain(|image| seen.insert(image.clone()));
        let scratch =
            std::env::temp_dir().join(format!("meshroom-import-{}-{index}", std::process::id()));
        let built = import::build_intrinsics(
            project,
            registry(),
            &crate::context(cache),
            Some(node),
            &images,
            false,
            &scratch,
        )
        .map_err(|e| failed(&e))?;
        let count = built.views.as_array().map_or(0, Vec::len);
        println!("{node}: {count} images");
        store(project, node, built)?;
    }
    Ok(())
}

fn store(project: &mut Project, node: &str, built: import::Intrinsics) -> Result<(), String> {
    for (list, value) in [
        ("viewpoints", built.views),
        ("intrinsics", built.intrinsics),
    ] {
        project
            .set(registry(), node, list, value)
            .map_err(|e| format!("{node}: {e}"))?;
    }
    Ok(())
}

/// Sets where the output nodes put the results, as upstream's `configureOutputNodes`.
fn set_outputs(project: &mut Project, values: &[&String]) -> Result<(), String> {
    let nodes = names(project, |t| t.name == OUTPUT_NODE);
    if nodes.is_empty() {
        return Err("this pipeline has no output node to give the results to".into());
    }
    let form = Regex::new(r"^(\w+)(?:([:.])(\w[\w.]*))?=(.*)$").expect("a pattern");
    let mut others = None;
    let mut left = nodes.clone();
    for value in values {
        let Some(parts) = form.captures(value) else {
            others = Some(value.to_string());
            continue;
        };
        let (name, text) = (&parts[1], &parts[4]);
        let of_type = parts.get(2).is_some_and(|s| s.as_str() == ":");
        let targets = if nodes.iter().any(|n| n == name) {
            vec![name.to_owned()]
        } else if of_type && name == OUTPUT_NODE {
            nodes.clone()
        } else {
            return Err(format!(
                "no output node {name} in this pipeline; there are {}",
                nodes.join(", ")
            ));
        };
        let attribute = parts.get(3).map_or(OUTPUT, |a| a.as_str());
        if attribute != OUTPUT {
            return Err(format!("{name}.{attribute} is not an output"));
        }
        for node in &targets {
            set(project, node, OUTPUT, &folder(text)?)?;
        }
        left.retain(|n| !targets.contains(n));
        others.get_or_insert(text.to_owned());
    }
    if let Some(others) = others {
        for node in &left {
            set(project, node, OUTPUT, &folder(&others)?)?;
        }
    }
    Ok(())
}

/// A folder as the project keeps it: absolute, as it is computed elsewhere, unless it has
/// variables.
fn folder(text: &str) -> Result<String, String> {
    if text.is_empty() || text.contains(['$', '{']) {
        return Ok(text.into());
    }
    let path = absolute(text).map_err(|e| format!("{text}: {e}"))?;
    Ok(path.display().to_string())
}

/// `{"Node": {"attribute": value}}`
fn set_from_file(project: &mut Project, path: &Path) -> Result<(), String> {
    let failed = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let text = std::fs::read_to_string(path).map_err(|e| failed(&e))?;
    let values: BTreeMap<String, serde_json::Map<String, Value>> =
        serde_json::from_str(&text).map_err(|e| failed(&e))?;
    for (node, values) in values {
        let node = project.find_node(&node).map_err(|e| failed(&e))?;
        for (attribute, value) in values {
            match value {
                Value::String(text) => set(project, &node, &attribute, &text),
                value => project
                    .set(registry(), &node, &attribute, value)
                    .map_err(|e| format!("{node}.{attribute}: {e}")),
            }
            .map_err(|e| failed(&e))?;
        }
    }
    Ok(())
}

/// `Node.attribute=value`, or `Type:attribute=value` for all nodes of a type.
fn set_parameter(project: &mut Project, text: &str) -> Result<(), String> {
    let form = Regex::new(r"(?s)^(\w+)([:.])(\w[\w.\[\]]*)=(.*)$").expect("a pattern");
    let parts = form
        .captures(text)
        .ok_or_else(|| format!("not NODE.ATTRIBUTE=VALUE or TYPE:ATTRIBUTE=VALUE: {text}"))?;
    let (name, attribute, value) = (&parts[1], &parts[3], &parts[4]);
    let nodes = if &parts[2] == ":" {
        names(project, |t| t.name == name)
    } else {
        vec![project.find_node(name).map_err(|e| e.to_string())?]
    };
    if nodes.is_empty() {
        return Err(format!("no node of the type {name} in this pipeline"));
    }
    for node in nodes {
        println!("Overrides {node}.{attribute}={value}");
        set(project, &node, attribute, value)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_as_upstream() {
        command().debug_assert();
        crate::compute::command().debug_assert();
        let line = "meshroom_batch -i a b=c,d -I e -o x N=y -s p.mg --compute no --toNode M \
                    --paramOverrides A.b=1 C:d=2 --forceCompute";
        let arguments = command()
            .try_get_matches_from(line.split_whitespace())
            .unwrap();
        let inputs: Vec<&String> = arguments.get_many("input").unwrap().collect();
        assert_eq!(
            by_node(&inputs),
            BTreeMap::from([
                (String::new(), vec!["a".into()]),
                ("b".into(), vec!["c".into(), "d".into()])
            ])
        );
        assert!(!arguments.get_one::<bool>("compute").unwrap());
        let compute = |line: &str| {
            let words = std::iter::once("meshroom_compute").chain(line.split_whitespace());
            crate::compute::command().try_get_matches_from(words)
        };
        assert!(compute("p.mg --node A --iteration 2 --extern --inCurrentEnv").is_ok());
        assert!(compute("p.mg --node A -i -1").is_ok());
        assert!(compute("p.mg --iteration 2").is_err());
        assert!(compute("").is_err());
    }

    #[test]
    fn paths_from_a_folder() {
        let relative = |a: &str, b: &str| relative(Path::new(a), Path::new(b)).replace('\\', "/");
        assert_eq!(relative("/a/b/cache", "/a/b"), "cache");
        assert_eq!(relative("/a/cache", "/a/b/c"), "../../cache");
        assert_eq!(relative("/a", "/a"), ".");
        assert_eq!(plain(Path::new("/a/b/../c/./d")), Path::new("/a/c/d"));
    }

    #[test]
    fn output_nodes_as_upstream() {
        let project = || {
            let node = |i: usize| (format!("CopyFiles_{i}"), json!({"nodeType": "CopyFiles"}));
            let graph: serde_json::Map<String, Value> = (1..=3).map(node).collect();
            Project::from_value(json!({ "graph": graph })).unwrap()
        };
        let outputs = |values: &[&str]| -> Result<Vec<String>, String> {
            let mut project = project();
            let values: Vec<String> = values.iter().map(|v| v.to_string()).collect();
            set_outputs(&mut project, &values.iter().collect::<Vec<_>>())?;
            Ok((1..=3)
                .map(|i| {
                    let value = project.stored(&format!("CopyFiles_{i}"), OUTPUT).unwrap();
                    value.as_str().unwrap().to_owned()
                })
                .collect())
        };
        // The last of those for all; without one, the first given to a node.
        assert_eq!(outputs(&["$A", "$B"]).unwrap(), ["$B", "$B", "$B"]);
        assert_eq!(
            outputs(&["CopyFiles_2=$A", "CopyFiles_3=$B"]).unwrap(),
            ["$A", "$A", "$B"]
        );
        assert_eq!(
            outputs(&["CopyFiles_1.output=$A", "$B"]).unwrap(),
            ["$A", "$B", "$B"]
        );
        assert_eq!(
            outputs(&["CopyFiles:output=$A"]).unwrap(),
            ["$A", "$A", "$A"]
        );
        for wrong in ["Other=$A", "Other:output=$A", "CopyFiles_1.input=$A"] {
            assert!(outputs(&[wrong]).is_err(), "{wrong}");
        }
    }

    #[test]
    fn values_as_text() {
        let mut project = Project::from_value(json!({"graph": {
            "FeatureExtraction_1": {"nodeType": "FeatureExtraction"},
            "CopyFiles_1": {"nodeType": "CopyFiles"},
        }}))
        .unwrap();
        for text in [
            "FeatureExtraction:describerTypes=sift,akaze",
            "FeatureExtraction_1.maxThreads=4",
            "Feature.forceCpuExtraction=False",
            "CopyFiles_1.inputFiles=['/a b', '/c']",
        ] {
            set_parameter(&mut project, text).unwrap();
        }
        let stored = |node: &str, path: &str| project.stored(node, path).unwrap().clone();
        assert_eq!(
            stored("FeatureExtraction_1", "describerTypes"),
            json!(["sift", "akaze"])
        );
        assert_eq!(stored("FeatureExtraction_1", "maxThreads"), 4);
        assert_eq!(stored("FeatureExtraction_1", "forceCpuExtraction"), false);
        assert_eq!(stored("CopyFiles_1", "inputFiles"), json!(["/a b", "/c"]));
        for wrong in [
            "FeatureExtraction_1.maxThreads=many",
            "FeatureExtraction_1.none=1",
            "Meshing:x=1",
            "x",
        ] {
            assert!(set_parameter(&mut project, wrong).is_err(), "{wrong}");
        }
    }
}
