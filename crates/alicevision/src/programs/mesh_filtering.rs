//! `aliceVision_meshFiltering`: removes large and thin triangles, smooths the surface and can
//! keep its largest piece only.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use anyhow::{Context, bail};
use av_mesh::{Cleaner, Mesh, remove_free_points};

use super::{mesh_format, mesh_write_options};
use clap::{Arg, ArgMatches, Command, value_parser};

/// Which part of the surface an operation is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subset {
    All,
    SurfaceBoundaries,
    SurfaceInnerPart,
}

fn subset(text: &str) -> Result<Subset, String> {
    match text.to_ascii_lowercase().as_str() {
        "all" => Ok(Subset::All),
        "surface_boundaries" => Ok(Subset::SurfaceBoundaries),
        "surface_inner_part" => Ok(Subset::SurfaceInnerPart),
        _ => Err("expected all, surface_boundaries or surface_inner_part".to_owned()),
    }
}

const SUBSETS: &str = "Subset of the surface: 'all' (everything), 'surface_boundaries' (the \
                       border of the surface) or 'surface_inner_part' (the inside).";

fn command() -> Command {
    Command::new("aliceVision_meshFiltering")
        .about("AliceVision meshFiltering")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("inputMesh")
                .long("inputMesh")
                .short('i')
                .required(true)
                .help("Input mesh."),
        )
        .arg(
            Arg::new("outputMesh")
                .long("outputMesh")
                .short('o')
                .required(true)
                .help("Output mesh."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            av_cli::boolean("asciiMesh", false)
                .help("Write STL and PLY meshes as text, as upstream does (not in upstream: binary is the default here)."),
        )
        .arg(
            av_cli::boolean("keepLargestMeshOnly", false)
                .help("Keep only the largest connected triangles group."),
        )
        .arg(
            Arg::new("smoothingSubset")
                .long("smoothingSubset")
                .value_parser(subset)
                .default_value("all")
                .help(SUBSETS),
        )
        .arg(
            Arg::new("smoothingBoundariesNeighbours")
                .long("smoothingBoundariesNeighbours")
                .value_name("number")
                .value_parser(value_parser!(i32))
                .default_value("0")
                .help("Neighbours of the boundaries to consider."),
        )
        .arg(
            Arg::new("smoothingIterations")
                .long("smoothingIterations")
                .value_name("number")
                .value_parser(value_parser!(i32))
                .default_value("10")
                .help("Number of smoothing iterations."),
        )
        .arg(
            Arg::new("smoothingLambda")
                .long("smoothingLambda")
                .value_name("number")
                .value_parser(value_parser!(f32))
                .default_value("1")
                .help("Smoothing size."),
        )
        .arg(
            Arg::new("filteringSubset")
                .long("filteringSubset")
                .value_parser(subset)
                .default_value("all")
                .help(SUBSETS),
        )
        .arg(
            Arg::new("filteringIterations")
                .long("filteringIterations")
                .value_name("number")
                .value_parser(value_parser!(i32))
                .default_value("1")
                .help("Number of mesh filtering iterations."),
        )
        .arg(
            Arg::new("filterLargeTrianglesFactor")
                .long("filterLargeTrianglesFactor")
                .value_name("number")
                .value_parser(value_parser!(f64))
                .default_value("60")
                .help(
                    "Remove all large triangles. We consider a triangle as large if one edge is \
                     bigger than N times the average edge length. Set to 0 to disable it.",
                ),
        )
        .arg(
            Arg::new("filterTrianglesRatio")
                .long("filterTrianglesRatio")
                .value_name("number")
                .value_parser(value_parser!(f64))
                .default_value("0")
                .help(
                    "Remove all triangles by ratio (largest edge /smallest edge). Set to 0 to \
                     disable it.",
                ),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(filter(&matches))
}

fn value<T: Clone + Send + Sync + 'static>(arguments: &ArgMatches, name: &str) -> T {
    arguments
        .get_one::<T>(name)
        .unwrap_or_else(|| panic!("{name} has a default"))
        .clone()
}

fn filter(arguments: &ArgMatches) -> anyhow::Result<()> {
    let timer = Instant::now();
    let input = Path::new(arguments.get_one::<String>("inputMesh").expect("required"));
    let output = Path::new(arguments.get_one::<String>("outputMesh").expect("required"));
    let keep_largest: bool = value(arguments, "keepLargestMeshOnly");
    let smoothing_subset: Subset = value(arguments, "smoothingSubset");
    let neighbours = value::<i32>(arguments, "smoothingBoundariesNeighbours").max(0) as usize;
    let smoothing_iterations = value::<i32>(arguments, "smoothingIterations").max(0) as usize;
    let lambda: f32 = value(arguments, "smoothingLambda");
    let filtering_subset: Subset = value(arguments, "filteringSubset");
    let filtering_iterations = value::<i32>(arguments, "filteringIterations").max(0);
    let large_factor: f64 = value(arguments, "filterLargeTrianglesFactor");
    let ratio: f64 = value(arguments, "filterTrianglesRatio");

    if let Some(directory) = output.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(directory)
            .with_context(|| format!("cannot create '{}'", directory.display()))?;
    }

    let [reading, filtering, cleaning, smoothing, writing] = av_cli::progress().steps([
        ("Read the mesh", 2.0),
        ("Filter the triangles", 1.0),
        ("Clean the mesh", 3.0),
        ("Smooth the mesh", 2.0),
        ("Write the mesh", 3.0),
    ]);
    reading.start();
    let mut mesh = Mesh::read(input).with_context(|| {
        format!(
            "Unable to read input mesh from the file: {}",
            input.display()
        )
    })?;
    if mesh.points.is_empty() || mesh.triangles.is_empty() {
        bail!(
            "empty mesh from the file {}: {} vertices and {} facets",
            input.display(),
            mesh.points.len(),
            mesh.triangles.len()
        );
    }
    tracing::info!("Mesh file: \"{}\" loaded.", input.display());
    tracing::info!(
        "Input mesh: {} vertices and {} facets.",
        mesh.points.len(),
        mesh.triangles.len()
    );

    reading.then(&filtering);
    // The points that may move, if not all.
    let mut can_move: Option<Vec<bool>> = match smoothing_subset {
        Subset::All => None,
        Subset::SurfaceBoundaries => mesh.lock_surface_boundaries(neighbours, true),
        Subset::SurfaceInnerPart => mesh.lock_surface_boundaries(neighbours, false),
    };

    if large_factor != 0.0 || ratio != 0.0 {
        tracing::info!("Start mesh filtering.");
        filtering.set_total(filtering_iterations as u64);
        for i in 0..filtering_iterations {
            tracing::info!("Mesh filtering: iteration {i}");
            let mut stay = vec![true; mesh.triangles.len()];
            let consider = match filtering_subset {
                Subset::All => None,
                Subset::SurfaceBoundaries => mesh.surface_boundaries(false),
                Subset::SurfaceInnerPart => mesh.surface_boundaries(true),
            };
            if large_factor != 0.0 {
                mesh.filter_large_edge_triangles(large_factor, consider.as_deref(), &mut stay);
            }
            if ratio != 0.0 {
                mesh.filter_triangles_by_ratio(ratio, consider.as_deref(), &mut stay);
            }
            mesh.keep_triangles(&stay);
            filtering.add(1);
        }
        tracing::info!(
            "Mesh filtering done: {} vertices and {} facets.",
            mesh.points.len(),
            mesh.triangles.len()
        );
    }

    tracing::info!("Start mesh smoothing.");
    filtering.then(&cleaning);
    let mut cleaner = Cleaner::new(mesh);
    cleaner.clean(10)?;
    // A point that cleaning split off moves as the one it is a copy of.
    if let Some(can_move) = &mut can_move {
        for &old in &cleaner.new_points_old_point {
            can_move.push(can_move[old as usize]);
        }
    }
    let mut mesh = cleaner.mesh;
    cleaning.then(&smoothing);
    mesh.smooth(
        lambda,
        smoothing_iterations,
        can_move.as_deref(),
        &smoothing,
    );
    smoothing.then(&writing);
    tracing::info!(
        "Mesh smoothing done: {} vertices and {} facets.",
        mesh.points.len(),
        mesh.triangles.len()
    );

    if keep_largest {
        let keep = mesh.largest_component_triangles();
        mesh.triangles = keep.iter().map(|&i| mesh.triangles[i as usize]).collect();
        tracing::info!(
            "Mesh after keepLargestMeshOnly: {} vertices and {} facets.",
            mesh.points.len(),
            mesh.triangles.len()
        );
    }

    let (mesh, _) = remove_free_points(&mesh);
    tracing::info!(
        "Output mesh: {} vertices and {} facets.",
        mesh.points.len(),
        mesh.triangles.len()
    );
    if mesh.points.is_empty() || mesh.triangles.is_empty() {
        bail!("Failed: the output mesh is empty.");
    }
    tracing::info!("Save mesh.");
    let format = mesh_format(output)?;
    mesh.write(output, format, mesh_write_options(arguments))
        .with_context(|| format!("cannot write '{}'", output.display()))?;
    tracing::info!("Mesh file: \"{}\" saved.", output.display());
    tracing::info!("Task done in (s): {:.2}", timer.elapsed().as_secs_f64());
    Ok(())
}
