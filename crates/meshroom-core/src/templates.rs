//! The pipelines to start a project from: the files in the folders that
//! `MESHROOM_PIPELINE_TEMPLATES_PATH` names.

use std::{
    collections::BTreeMap,
    env,
    path::{Path, PathBuf},
};

/// The templates in the folders `MESHROOM_PIPELINE_TEMPLATES_PATH` names.
pub fn folders() -> Vec<PathBuf> {
    let folders = env::var_os("MESHROOM_PIPELINE_TEMPLATES_PATH").unwrap_or_default();
    env::split_paths(&folders)
        .filter(|f| !f.as_os_str().is_empty())
        .collect()
}

/// The templates in these folders by name, the file name without its
/// extension, as upstream's `loadPipelineTemplates` finds them: an `.mgt`
/// file, or an `.mg` one whose header says it is a template; a later folder's
/// `.mgt` replaces an earlier template of the same name.
pub fn registered(folders: &[PathBuf]) -> BTreeMap<String, PathBuf> {
    let mut templates = BTreeMap::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            tracing::error!(
                "Pipeline templates folder '{}' does not exist.",
                folder.display()
            );
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            let extension = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if extension == "mgt" {
                templates.insert(name, path);
            } else if extension == "mg"
                && crate::Project::load(&path).is_ok_and(|p| p.is_template(&path))
            {
                templates.entry(name).or_insert(path);
            }
        }
    }
    templates
}

/// The template of this name, whatever its case, or else the file it names.
pub fn find(name: &str, folders: &[PathBuf]) -> Result<PathBuf, String> {
    let templates: BTreeMap<String, PathBuf> = registered(folders)
        .into_iter()
        .map(|(name, path)| (name.to_lowercase(), path))
        .collect();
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
