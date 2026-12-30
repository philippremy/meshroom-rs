//! `aliceVision_lidarMeshing`: a mesh of each region of laser scans.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use anyhow::Context;
use av_fusecut::space::BoundingBox;
use av_fusecut::{
    CloudSettings, GraphFiller, GraphSettings, HallucinationFilter, Mesher, PointCloud,
    Tetrahedralization, hexahedron,
};
use av_mesh::{Mesh, MeshFormat, post_process};
use av_mvs::Cameras;
use av_system::progress::Progress;
use clap::{Arg, ArgMatches, Command, value_parser};

use super::lidar::{self, Part};

/// The size of a point, in metres.
const PIXEL_SIZE: f32 = 0.01;
/// How much a point counts, as if that many views had seen it.
const WEIGHT: f32 = 32.0;

fn command() -> Command {
    Command::new("aliceVision_lidarMeshing")
        .about("AliceVision lidarMeshing")
        .next_help_heading("Required parameters")
        .args(lidar::required_arguments())
        .next_help_heading("Optional parameters")
        .arg(Arg::new("boundingBox").long("boundingBox").help(
            "Specifies a bounding box to reconstruct: position, rotation (Euler ZXY) and scale.",
        ))
        .args(lidar::range_arguments())
        .arg(
            Arg::new("randomSeed")
                .long("randomSeed")
                .allow_negative_numbers(true)
                .value_parser(value_parser!(i64))
                .default_value("-1")
                .help(
                    "This seed value will generate a sequence using a linear random generator. \
                     Set -1 to use a random seed.",
                ),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(mesh_regions(&matches))
}

fn mesh_regions(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name);
    let output = text("output").expect("is required");
    let parts = lidar::read(text("input").expect("is required"))?;
    let bounds = match text("boundingBox") {
        Some(text) => Some(BoundingBox::parse(text)?).filter(BoundingBox::is_initialized),
        None => None,
    };
    let seed = super::seed(arguments);
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;
    std::fs::create_dir_all(output).with_context(|| format!("cannot create '{output}'"))?;

    let range = lidar::range(arguments, parts.len());
    let steps = lidar::region_steps(&range, parts.len());
    for (index, step) in range.clone().zip(steps) {
        step.start();
        let timer = Instant::now();
        let mesh = mesh_region(&parts[index], bounds.as_ref(), seed, &step)
            .with_context(|| format!("region {index}"))?;
        tracing::info!(
            "region {index}: {} points, {} triangles in {:.1} s",
            mesh.points.len(),
            mesh.triangles.len(),
            timer.elapsed().as_secs_f64()
        );
        let path = lidar::mesh_path(output, index);
        mesh.write(&path, MeshFormat::Obj, Default::default())
            .with_context(|| format!("cannot write '{}'", path.display()))?;
        step.finish();
    }
    lidar::write_meshes(arguments, &range, parts)
}

/// The mesh of a region; an empty one if nothing in it makes a surface.
fn mesh_region(
    part: &Part,
    bounds: Option<&BoundingBox>,
    seed: u32,
    progress: &Progress,
) -> anyhow::Result<Mesh> {
    let [reading, gathering, dividing, weighing, cutting, building] = progress.steps([
        ("Read the points", 2.0),
        ("Make the point cloud", 1.0),
        ("Divide the space", 4.0),
        ("Weigh the space", 6.0),
        ("Cut the surface out", 12.0),
        ("Build and write the mesh", 6.0),
    ]);
    reading.start();
    let mut scene = av_sfmdata::load(Path::new(&part.sfm_path))
        .with_context(|| format!("cannot read '{}'", part.sfm_path))?;
    if let Some(bounds) = bounds {
        let bounds = bounds.to_hexahedron();
        (scene.landmarks).retain(|_, l| hexahedron::contains(&bounds, &l.position));
    }
    let region = part.region();
    // Fewer than four points have no surface.
    if scene.landmarks.len() < 4 || (region.max - region.min).min() < 1e-6 {
        return Ok(Mesh::default());
    }
    let cameras = Cameras::without_images(&scene)?;
    let every_camera: Vec<usize> = (0..cameras.cameras.len()).collect();

    reading.then(&gathering);
    let settings = CloudSettings {
        helper_points_grid_size: 10,
        densify_front: 0,
        densify_back: 0,
        densify_scale: 1.0,
        force_pixel_size: Some(PIXEL_SIZE),
        seed: Some(seed),
    };
    let space = hexahedron::from_limits(region.min, region.max);
    let mut cloud = PointCloud::new(cameras.cameras.len());
    cloud.create_dense(
        &cameras,
        &scene,
        None,
        &space,
        &every_camera,
        true,
        None,
        &settings,
        &gathering,
    )?;
    drop(scene);

    gathering.then(&dividing);
    let tetrahedra = Tetrahedralization::new(&cloud.coords)?;
    dividing.then(&weighing);
    let settings = GraphSettings {
        n_pixel_size_behind: 4.0,
        full_weight: 1.0,
        vote_filtering_for_weakly_supported_surfaces: true,
        force_weight: Some(WEIGHT),
    };
    let mut filler = GraphFiller::new(&cameras, &cloud, &tetrahedra, settings);
    filler.build(&weighing);
    weighing.then(&cutting);
    let full = filler.binarize();
    cutting.then(&building);
    let mut mesher = Mesher::new(&cloud, &tetrahedra, full);
    mesher.graph_cut_post_processing(&HallucinationFilter {
        min_segment_size: 10,
        invert_tetrahedron_based_on_neighbors_nb_iterations: 10,
        min_solid_angle_ratio: 0.2,
        nb_solid_angle_filtering_iterations: 2,
    });
    let mesh = mesher.create_mesh(0);
    let (mesh, _) = post_process(&mesh, &cloud.points_cams())?;
    Ok(mesh)
}
