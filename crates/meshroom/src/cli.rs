//! The command line of upstream's `meshroom`.

use std::{
    collections::BTreeMap,
    env,
    path::{Path, PathBuf},
};

use clap::{Arg, ArgAction, ArgMatches, Command, builder::PossibleValuesParser};
use tracing::Level;

use crate::model::Document;

/// Upstream's flags that are recognised but do nothing yet.
const NOT_YET: [(&str, &str); 10] = [
    ("import", "--import"),
    ("importRecursive", "--importRecursive"),
    ("save", "--save"),
    ("new", "--new"),
    ("latest", "--latest"),
    ("latest2", "--latest2"),
    ("latest3", "--latest3"),
    ("output", "--output"),
    ("submitLabel", "--submitLabel"),
    ("env-help", "--env-help"),
];

pub fn command() -> Command {
    let flag = |name: &'static str| Arg::new(name).long(name).action(ArgAction::SetTrue);
    let value = |name: &'static str| Arg::new(name).long(name).action(ArgAction::Set);
    let values = |name: &'static str| value(name).num_args(0..);
    Command::new("meshroom")
        .about("Meshroom: AliceVision's pipelines as a graph.")
        .arg(
            Arg::new("project")
                .value_name("PROJECT")
                .help("Project file (.mg) to open"),
        )
        .arg(
            value("verbose")
                .short('v')
                .help("How much to log")
                .value_parser(PossibleValuesParser::new([
                    "fatal", "error", "warning", "info", "debug", "trace",
                ])),
        )
        .arg(
            value("pipeline")
                .short('p')
                .value_name("FILE.mg / PIPELINE")
                .help("Start a new project from a pipeline"),
        )
        .next_help_heading("Not supported yet")
        .arg(values("import").short('i').value_name("IMAGES/FOLDERS"))
        .arg(values("importRecursive").short('I').value_name("FOLDERS"))
        .arg(value("save").short('s').value_name("PROJECT.mg"))
        .arg(flag("new").short('0'))
        .arg(flag("latest").short('1'))
        .arg(flag("latest2").short('2').hide(true))
        .arg(flag("latest3").short('3').hide(true))
        .arg(values("output").short('o').value_name("OUTPUT_FOLDER"))
        .arg(value("submitLabel").value_name("SUBMITLABEL"))
        .arg(flag("env-help"))
}

/// The argument, or else what the variable upstream reads for it holds.
fn setting(arguments: &ArgMatches, name: &str, variable: &str) -> Option<String> {
    let given = arguments.get_one::<String>(name).cloned();
    given
        .or_else(|| env::var(variable).ok())
        .filter(|v| !v.is_empty())
}

pub fn level(arguments: &ArgMatches) -> Level {
    match setting(arguments, "verbose", "MESHROOM_VERBOSE").as_deref() {
        Some("fatal" | "error") => Level::ERROR,
        Some("info") => Level::INFO,
        Some("debug") => Level::DEBUG,
        Some("trace") => Level::TRACE,
        _ => Level::WARN,
    }
}

/// What to show first: the project, else a new one from the pipeline.
pub fn document(arguments: &ArgMatches) -> Result<Option<Document>, String> {
    for (name, flag) in NOT_YET {
        if arguments.value_source(name) == Some(clap::parser::ValueSource::CommandLine) {
            return Err(format!("{flag} is not supported yet"));
        }
    }
    let failed =
        |path: &Path, error: meshroom_core::project::Error| format!("{}: {error}", path.display());
    if let Some(project) = arguments.get_one::<String>("project") {
        let path = std::path::absolute(project).map_err(|e| format!("{project}: {e}"))?;
        // Upstream's help mentions folders of images, but it refuses them.
        if !path.is_file() {
            return Err(format!(
                "'PROJECT' argument should be a Meshroom project file (.mg): {project}"
            ));
        }
        return Document::open(&path)
            .map(Some)
            .map_err(|e| failed(&path, e));
    }
    let Some(name) = setting(arguments, "pipeline", "MESHROOM_DEFAULT_PIPELINE") else {
        return Ok(None);
    };
    let folders = env::var_os("MESHROOM_PIPELINE_TEMPLATES_PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = env::split_paths(&folders).collect();
    let path = pipeline(&name, &folders)?;
    Document::from_pipeline(&path)
        .map(Some)
        .map_err(|e| failed(&path, e))
}

/// The template of this name, whatever its case, or else the file it names.
fn pipeline(name: &str, folders: &[PathBuf]) -> Result<PathBuf, String> {
    let mut templates = BTreeMap::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            tracing::warn!("no pipeline templates in {}", folder.display());
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let extension = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            let template = extension.eq_ignore_ascii_case("mgt")
                || extension.eq_ignore_ascii_case("mg")
                    && meshroom_core::Project::load(&path).is_ok_and(|p| p.is_template(&path));
            if let (true, Some(stem)) = (template, path.file_stem()) {
                templates.insert(stem.to_string_lossy().to_lowercase(), path);
            }
        }
    }
    if let Some(path) = templates.get(&name.to_lowercase()) {
        return Ok(path.clone());
    }
    let file = Path::new(name);
    if file.is_file() {
        return std::path::absolute(file).map_err(|e| format!("{name}: {e}"));
    }
    let known: Vec<&str> = templates.keys().map(String::as_str).collect();
    Err(if known.is_empty() {
        format!("no pipeline {name}: MESHROOM_PIPELINE_TEMPLATES_PATH names no templates")
    } else {
        format!("no pipeline {name}; there are {}", known.join(", "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstreams_flags() {
        command().debug_assert();
        let parse = |line: &str| {
            let words = std::iter::once("meshroom").chain(line.split_whitespace());
            command().try_get_matches_from(words)
        };
        let arguments = parse("a.mg -v trace -p photogrammetry").unwrap();
        assert_eq!(arguments.get_one::<String>("project").unwrap(), "a.mg");
        assert_eq!(level(&arguments), Level::TRACE);
        for line in [
            "-0",
            "-1",
            "-i a b",
            "-I a",
            "-s a.mg",
            "-o",
            "--submitLabel x",
            "--latest3",
            "--env-help",
        ] {
            let error = document(&parse(line).unwrap()).err();
            assert!(
                error.is_some_and(|e| e.contains("not supported yet")),
                "{line}"
            );
        }
        assert!(parse("-v loud").is_err());
    }
}
