//! `aliceVision_lidarMerging`: one mesh from those of the regions of laser scans.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_fusecut::scans::Merger;
use av_mesh::Mesh;
use clap::{Arg, ArgMatches, Command};

use super::{lidar, mesh_format, mesh_write_options};

fn command() -> Command {
    let required = |name: &'static str| Arg::new(name).long(name).required(true);
    Command::new("aliceVision_lidarMerging")
        .about("AliceVision lidarMerging")
        .next_help_heading("Required parameters")
        .arg(required("input").short('i').help("Input JSON file."))
        .arg(required("output").short('o').help("Output mesh file."))
        .next_help_heading("Optional parameters")
        .arg(av_cli::boolean("asciiMesh", false).help(
            "Write STL and PLY meshes as text, as upstream does (not in upstream: binary is the \
             default here).",
        ))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(merge(&matches))
}

fn merge(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    let output = Path::new(text("output"));
    let format = mesh_format(output)?;
    let parts = lidar::read(text("input"))?;
    let [reading, writing] =
        av_cli::progress().steps([("Read the meshes", 2.0), ("Write the mesh", 1.0)]);
    reading.start().set_total(parts.len() as u64);
    let mut merger = Merger::default();
    for part in &parts {
        let path = &part.sub_mesh_path;
        let mesh = Mesh::read(Path::new(path))
            .with_context(|| format!("cannot read the mesh '{path}'"))?;
        merger.add(&mesh);
        reading.add(1);
    }
    reading.then(&writing);
    let mesh = merger.into_mesh();
    ensure!(!mesh.triangles.is_empty(), "the regions have no surface");
    tracing::info!(
        "{} regions: {} points and {} triangles",
        parts.len(),
        mesh.points.len(),
        mesh.triangles.len()
    );
    lidar::create_parent(output)?;
    mesh.write(output, format, mesh_write_options(arguments))
        .with_context(|| format!("cannot write the mesh '{}'", output.display()))
}
