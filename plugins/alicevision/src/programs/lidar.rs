//! What the programs for laser scans share: the JSON file that lists the regions of the space
//! that are meshed on their own.

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use anyhow::Context;
use av_fusecut::scans::Region;
use av_system::progress::Progress;
use clap::{Arg, ArgMatches, value_parser};
use nalgebra::Vector3;
use serde::{Deserialize, Serialize};

/// A region and the files that belong to it, as upstream's `fuseCut::Input`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// The scene with the region's points.
    pub sfm_path: String,
    /// The region's mesh, once there is one.
    pub sub_mesh_path: String,
    pub bb_min: [f64; 3],
    pub bb_max: [f64; 3],
}

impl Part {
    pub fn region(&self) -> Region {
        Region {
            min: Vector3::from(self.bb_min),
            max: Vector3::from(self.bb_max),
        }
    }
}

pub fn read(path: &str) -> anyhow::Result<Vec<Part>> {
    let text = fs::read(path).with_context(|| format!("cannot read '{path}'"))?;
    serde_json::from_slice(&text).with_context(|| format!("'{path}' is not a list of regions"))
}

pub fn write(path: &str, parts: &[Part]) -> anyhow::Result<()> {
    create_parent(Path::new(path))?;
    let text = serde_json::to_vec(parts).expect("numbers and texts can be written");
    fs::write(path, text).with_context(|| format!("cannot write '{path}'"))
}

pub fn create_parent(path: &Path) -> anyhow::Result<()> {
    match path.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(folder) => fs::create_dir_all(folder)
            .with_context(|| format!("cannot create '{}'", folder.display())),
        None => Ok(()),
    }
}

/// The options of the programs that work on each region.
pub fn required_arguments() -> [Arg; 3] {
    let required = |name: &'static str| Arg::new(name).long(name).required(true);
    [
        required("input").short('i').help("Input JSON file."),
        required("output")
            .short('o')
            .help("Output directory for sub-meshes."),
        required("outputJson").help("Output scene description."),
    ]
}

pub fn range_arguments() -> [Arg; 2] {
    let number = |name: &'static str, default| {
        Arg::new(name)
            .long(name)
            .allow_negative_numbers(true)
            .value_parser(value_parser!(i64))
            .default_value(default)
    };
    [
        number("rangeStart", "-1")
            .help("Which of the parts the regions are divided into to compute, or -1 for all."),
        number("rangeSize", "1").help("How many parts the regions are divided into."),
    ]
}

/// The regions a run is to work on, as `--rangeStart` and `--rangeSize` say.
pub fn range(arguments: &ArgMatches, count: usize) -> Range<usize> {
    let number = |name| *arguments.get_one::<i64>(name).expect("has a default");
    match number("rangeStart") {
        ..0 => 0..count,
        start => super::part(count, start, number("rangeSize")),
    }
}

/// A progress for each region of a run: the run's own if there is only one.
pub fn region_steps(range: &Range<usize>, count: usize) -> Vec<Progress> {
    let progress = av_cli::progress();
    if range.len() == 1 {
        return vec![progress.clone()];
    }
    (range.clone())
        .map(|index| progress.step(&format!("Region {} of {count}", index + 1), 1.0))
        .collect()
}

/// Where the mesh of a region is written.
pub fn mesh_path(folder: &str, index: usize) -> PathBuf {
    Path::new(folder).join(format!("subobj_{index}.obj"))
}

/// Writes the list with the regions' new meshes, if this run is the one that does it.
pub fn write_meshes(
    arguments: &ArgMatches,
    range: &Range<usize>,
    mut parts: Vec<Part>,
) -> anyhow::Result<()> {
    if range.start != 0 {
        return Ok(());
    }
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    for (index, part) in parts.iter_mut().enumerate() {
        part.sub_mesh_path = mesh_path(text("output"), index).display().to_string();
    }
    write(text("outputJson"), &parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_upstream_is_read() {
        let text = r#"[{"sfmPath":"/a/sfm_0.abc","subMeshPath":"","bbMin":[-1E0,2.5E0,0E0],"bbMax":[1E0,3E0,4E0]}]"#;
        let parts: Vec<Part> = serde_json::from_str(text).unwrap();
        assert_eq!(parts[0].bb_min, [-1.0, 2.5, 0.0]);
        assert_eq!(parts[0].region().max, Vector3::new(1.0, 3.0, 4.0));
        let again: Vec<Part> =
            serde_json::from_slice(&serde_json::to_vec(&parts).unwrap()).unwrap();
        assert_eq!(parts, again);
    }
}
