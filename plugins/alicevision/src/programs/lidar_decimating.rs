//! `aliceVision_lidarDecimating`: makes the meshes of the regions of laser scans from fewer points.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_mesh::{Mesh, MeshFormat, decimate_within};
use clap::{Arg, ArgMatches, Command, value_parser};

use super::lidar;

fn command() -> Command {
    Command::new("aliceVision_lidarDecimating")
        .about("AliceVision lidarDecimating")
        .next_help_heading("Required parameters")
        .args(lidar::required_arguments())
        .next_help_heading("Optional parameters")
        .args(lidar::range_arguments())
        .arg(
            Arg::new("errorLimit")
                .long("errorLimit")
                .value_parser(value_parser!(f64))
                .default_value("0.001")
                .help("Limit on error allowed for collapsing in meters."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(decimate(&matches))
}

fn decimate(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    let output = text("output");
    let parts = lidar::read(text("input"))?;
    let error = *arguments
        .get_one::<f64>("errorLimit")
        .expect("has a default");
    ensure!(error >= 0.0, "--errorLimit is negative");
    std::fs::create_dir_all(output).with_context(|| format!("cannot create '{output}'"))?;

    let range = lidar::range(arguments, parts.len());
    let steps = lidar::region_steps(&range, parts.len());
    for (index, step) in range.clone().zip(steps) {
        step.start();
        let [reading, decimating, writing] = step.steps([
            ("Read the mesh", 2.0),
            ("Decimate the mesh", 3.0),
            ("Write the mesh", 1.0),
        ]);
        reading.start();
        let input = &parts[index].sub_mesh_path;
        let mesh = Mesh::read(Path::new(input))
            .with_context(|| format!("cannot read the mesh '{input}'"))?;
        reading.then(&decimating);
        let small = decimate_within(&mesh, error);
        tracing::info!(
            "region {index}: {} of {} points left",
            small.points.len(),
            mesh.points.len()
        );
        let path = lidar::mesh_path(output, index);
        ensure!(
            path != Path::new(input),
            "--output is the folder of the input meshes"
        );
        decimating.then(&writing);
        small
            .write(&path, MeshFormat::Obj, Default::default())
            .with_context(|| format!("cannot write '{}'", path.display()))?;
        writing.finish();
        step.finish();
    }
    lidar::write_meshes(arguments, &range, parts)
}
