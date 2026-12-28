//! `aliceVision_meshDecimate`: makes a mesh from fewer points.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_mesh::{Mesh, decimate};
use clap::{Arg, ArgMatches, Command, value_parser};

use super::{mesh_format, mesh_write_options};

fn command() -> Command {
    let count = |name: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("integer")
            .value_parser(value_parser!(u32))
            .default_value("0")
    };
    Command::new("aliceVision_meshDecimate")
        .about("AliceVision meshDecimate")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("Input mesh."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output mesh."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("simplificationFactor")
                .long("simplificationFactor")
                .value_name("number")
                .value_parser(value_parser!(f64))
                .default_value("0")
                .help("The share of the vertices to keep, between 0 and 1."),
        )
        .arg(
            count("nbVertices")
                .help("Number of output vertices, whatever the other options say. 0: they decide."),
        )
        .arg(count("minVertices").help("Fewest output vertices. 0: no limit."))
        .arg(count("maxVertices").help("Most output vertices. 0: no limit."))
        .arg(
            av_cli::boolean("flipNormals", false)
                .help("Turn the faces over: which side is the outside differs between programs."),
        )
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
    av_cli::finish(simplify(&matches))
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("is present").clone()
}

/// How many points to keep of `points`. A count of 0 sets nothing.
fn target(points: usize, factor: f64, fixed: usize, fewest: usize, most: usize) -> usize {
    if fixed != 0 {
        return fixed;
    }
    let mut target = (factor * points as f64) as usize;
    if fewest != 0 {
        target = target.max(fewest);
    }
    if most != 0 {
        target = target.min(most);
    }
    target
}

fn simplify(arguments: &ArgMatches) -> anyhow::Result<()> {
    let input: String = get(arguments, "input");
    let output: String = get(arguments, "output");
    let output = Path::new(&output);
    let format = mesh_format(output)?;
    let count = |name| get::<u32>(arguments, name) as usize;
    let factor: f64 = get(arguments, "simplificationFactor");
    ensure!(factor >= 0.0, "--simplificationFactor is negative");

    let [reading, decimating, writing] = av_cli::progress().steps([
        ("Read the mesh", 2.0),
        ("Decimate the mesh", 3.0),
        ("Write the mesh", 1.0),
    ]);
    reading.start();
    let mesh =
        Mesh::read(Path::new(&input)).with_context(|| format!("cannot read the mesh '{input}'"))?;
    let points = mesh.points.len();
    ensure!(
        points > 0 && !mesh.triangles.is_empty(),
        "the mesh '{input}' is empty"
    );
    let target = target(
        points,
        factor,
        count("nbVertices"),
        count("minVertices"),
        count("maxVertices"),
    );
    tracing::info!(
        "input mesh: {points} vertices and {} faces, {target} vertices wanted",
        mesh.triangles.len()
    );
    ensure!(
        target > 0,
        "the options leave no vertices: give --simplificationFactor, --nbVertices or --minVertices"
    );

    reading.then(&decimating);
    let mut mesh = decimate(&mesh, target);
    ensure!(!mesh.triangles.is_empty(), "no faces are left of the mesh");
    if get(arguments, "flipNormals") {
        mesh.triangles.iter_mut().for_each(|t| t.swap(1, 2));
    }
    tracing::info!(
        "output mesh: {} vertices and {} faces",
        mesh.points.len(),
        mesh.triangles.len()
    );

    decimating.then(&writing);
    if let Some(folder) = output.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("cannot create '{}'", folder.display()))?;
    }
    mesh.write(output, format, mesh_write_options(arguments))
        .with_context(|| format!("cannot write the mesh '{}'", output.display()))
}

#[cfg(test)]
mod tests {
    use super::target;

    #[test]
    fn the_limits_hold_for_the_factor_only() {
        assert_eq!(target(1000, 0.5, 0, 0, 0), 500);
        assert_eq!(target(1000, 0.5, 0, 700, 0), 700);
        assert_eq!(target(1000, 0.5, 0, 0, 300), 300);
        assert_eq!(target(1000, 0.0, 0, 0, 300), 0);
        assert_eq!(target(1000, 0.5, 90, 700, 800), 90);
    }
}
