//! `aliceVision_meshing`: a mesh and a dense point cloud from the filtered depth maps.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;
use std::time::Instant;

use super::{mesh_format, mesh_write_options};
use anyhow::{Context, bail};
use av_features::DescriberType;
use av_image::ColorConfig;
use av_mesh::space::{BoundingBox, cameras_intersecting, divide_space_from_sfm};
use av_mesh::{
    Cameras, CloudSettings, FuseParams, GraphFiller, GraphSettings, HallucinationFilter, Mesher,
    PointCloud, Tetrahedralization, post_process,
};
use av_sfmdata::{Landmark, Observation, Parts, SfmData};
use clap::{Arg, ArgMatches, Command};
use nalgebra::Vector3;

fn number<T>(name: &'static str, default: &'static str, help: &'static str) -> Arg
where
    T: FromStr + Clone + Send + Sync + 'static,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    Arg::new(name)
        .long(name)
        .value_parser(|text: &str| text.parse::<T>())
        .default_value(default)
        .help(help)
}

fn flag(name: &'static str, default: bool, help: &'static str) -> Arg {
    av_cli::boolean(name, default).help(help)
}

fn command() -> Command {
    let fuse = FuseParams::default();
    let cloud = CloudSettings::default();
    let graph = GraphSettings::default();
    let filter = HallucinationFilter::default();
    // The program's defaults, which are not always the library's.
    let leak = |value: String| -> &'static str { Box::leak(value.into_boxed_str()) };
    Command::new("aliceVision_meshing")
        .about("AliceVision meshing")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("SfMData file."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output Dense SfMData file."),
        )
        .arg(
            Arg::new("outputMesh")
                .long("outputMesh")
                .required(true)
                .help("Output mesh."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            av_cli::boolean("asciiMesh", false)
                .help("Write STL and PLY meshes as text, as upstream does (not in upstream: binary is the default here)."),
        )
        .arg(
            Arg::new("depthMapsFolder")
                .long("depthMapsFolder")
                .help("Input filtered depth maps folder."),
        )
        .arg(Arg::new("boundingBox").long("boundingBox").help(
            "Specifies a bounding box to reconstruct: position, rotation (Euler ZXY) and scale.",
        ))
        .arg(number::<i32>(
            "maxInputPoints",
            leak(fuse.max_input_points.to_string()),
            "Maximum number of input points loaded from images.",
        ))
        .arg(number::<i32>(
            "maxPoints",
            leak(fuse.max_points.to_string()),
            "Maximum number of points at the end of the depth maps fusion.",
        ))
        .arg(number::<i32>(
            "maxPointsPerVoxel",
            "6000000",
            "Maximum number of points per voxel.",
        ))
        .arg(number::<i32>(
            "minStep",
            leak(fuse.min_step.to_string()),
            "The step used to load depth values from depth maps is computed from maxInputPts. \
             Here we define the minimal value for this step, so on small datasets we will not \
             spend too much time at the beginning loading all depth values.",
        ))
        .arg(number::<f32>("simFactor", "15", "simFactor."))
        .arg(number::<f32>("angleFactor", "15", "angleFactor."))
        .arg(number::<i32>(
            "minVis",
            leak(fuse.min_vis.to_string()),
            "Filter points based on their number of observations.",
        ))
        .arg(
            Arg::new("partitioning")
                .long("partitioning")
                .default_value("singleBlock")
                .help("Partitioning: 'singleBlock' or 'auto'."),
        )
        .arg(
            Arg::new("repartition")
                .long("repartition")
                .default_value("multiResolution")
                .help("Repartition: 'multiResolution' or 'regularGrid'."),
        )
        .arg(flag(
            "estimateSpaceFromSfM",
            true,
            "Estimate the 3d space from the SfM.",
        ))
        .arg(flag(
            "addLandmarksToTheDensePointCloud",
            false,
            "Add SfM Landmarks into the dense point cloud (created from depth maps). If only the \
             SfM is provided in input, SfM landmarks will be used regardless of this option.",
        ))
        .arg(flag(
            "colorizeOutput",
            false,
            "Whether to colorize output dense point cloud and mesh.",
        ))
        .next_help_heading("Advanced parameters")
        .arg(number::<f64>(
            "universePercentile",
            "0.999",
            "Universe percentile.",
        ))
        .arg(number::<usize>(
            "estimateSpaceMinObservations",
            "3",
            "Minimum number of observations for SfM space estimation.",
        ))
        .arg(number::<f32>(
            "estimateSpaceMinObservationAngle",
            "10",
            "Minimum angle between two observations for SfM space estimation.",
        ))
        .arg(number::<f64>(
            "pixSizeMarginInitCoef",
            "2",
            "pixSizeMarginInitCoef.",
        ))
        .arg(number::<f64>(
            "pixSizeMarginFinalCoef",
            "1",
            "pixSizeMarginFinalCoef.",
        ))
        .arg(number::<f32>("voteMarginFactor", "4", "voteMarginFactor."))
        .arg(number::<f32>(
            "contributeMarginFactor",
            "2",
            "contributeMarginFactor.",
        ))
        .arg(number::<f32>(
            "simGaussianSizeInit",
            "10",
            "simGaussianSizeInit.",
        ))
        .arg(number::<f32>("simGaussianSize", "10", "simGaussianSize."))
        .arg(number::<f64>(
            "minAngleThreshold",
            "0.1",
            "minAngleThreshold.",
        ))
        .arg(flag("refineFuse", true, "refineFuse."))
        .arg(number::<i32>(
            "helperPointsGridSize",
            leak(cloud.helper_points_grid_size.to_string()),
            "Helper points grid size.",
        ))
        .arg(number::<i32>(
            "densifyNbFront",
            "0",
            "Number of points in front of the vertices to densify the scene.",
        ))
        .arg(number::<i32>(
            "densifyNbBack",
            "0",
            "Number of points behind the vertices to densify the scene.",
        ))
        .arg(number::<f64>(
            "densifyScale",
            "1",
            "Scale between points used to densify the scene.",
        ))
        .arg(number::<f32>(
            "maskHelperPointsWeight",
            "0",
            "Mask helper points weight. Set to 0 to disable it.",
        ))
        .arg(number::<i32>(
            "maskBorderSize",
            "1",
            "How many pixels on mask borders? 1 by default.",
        ))
        .arg(number::<f64>(
            "nPixelSizeBehind",
            leak(graph.n_pixel_size_behind.to_string()),
            "Number of pixel size units to vote behind the vertex with FULL status.",
        ))
        .arg(number::<f64>(
            "fullWeight",
            "1",
            "Weighting of the FULL cells.",
        ))
        .arg(flag(
            "saveRawDensePointCloud",
            false,
            "Save dense point cloud before cut and filtering.",
        ))
        .arg(flag(
            "voteFilteringForWeaklySupportedSurfaces",
            true,
            "Improve support of weakly supported surfaces with a tetrahedra fullness score \
             filtering.",
        ))
        .arg(number::<i32>(
            "invertTetrahedronBasedOnNeighborsNbIterations",
            leak(
                filter
                    .invert_tetrahedron_based_on_neighbors_nb_iterations
                    .to_string(),
            ),
            "Invert cells status around surface to improve smoothness.",
        ))
        .arg(number::<f64>(
            "minSolidAngleRatio",
            "0.2",
            "Filter cells status on surface around vertices to improve smoothness using solid \
             angle ratio between full/empty parts.",
        ))
        .arg(number::<i32>(
            "nbSolidAngleFilteringIterations",
            "2",
            "Number of iterations to filter the status cells based on solid angle ratio.",
        ))
        .arg(number::<i32>(
            "maxNbConnectedHelperPoints",
            "50",
            "Maximum number of connected helper points before we remove them.",
        ))
        .arg(flag(
            "exportDebugTetrahedralization",
            false,
            "Ignored: there is no export of the cells.",
        ))
        .arg(number::<u32>(
            "seed",
            "0",
            "Seed used in random processes. (0 to use a random seed).",
        ))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(mesh_scene(&matches))
}

fn value<T: Clone + Send + Sync + 'static>(arguments: &ArgMatches, name: &str) -> T {
    arguments
        .get_one::<T>(name)
        .unwrap_or_else(|| panic!("{name} has a default"))
        .clone()
}

/// A number as C++ writes it to a stream by default: six significant digits.
fn six_digits(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("{v}");
    }
    let scientific = format!("{:.5e}", v);
    let (mantissa, exponent) = scientific.split_once('e').expect("has an exponent");
    let exponent: i32 = exponent.parse().expect("is a number");
    let trim = |s: &str| {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            s.to_owned()
        }
    };
    if !(-5..6).contains(&exponent) {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(mantissa), exponent.abs())
    } else {
        trim(&format!("{:.*}", (5 - exponent).max(0) as usize, v))
    }
}

/// The scene with the points of the mesh as landmarks, each seen by the views that saw it.
fn create_dense_sfm_data(
    sfm: &SfmData,
    cameras: &Cameras,
    points: &[Vector3<f64>],
    points_cams: &[Vec<u32>],
) -> SfmData {
    let mut dense = sfm.clone();
    dense.landmarks.clear();
    for (i, &point) in points.iter().enumerate() {
        let mut landmark = Landmark {
            describer: DescriberType::Unknown,
            parallax_robust: false,
            locked: false,
            reference_view: None,
            color: [255; 3],
            position: point,
            observations: Default::default(),
        };
        for &camera in &points_cams[i] {
            let view = cameras.cameras[camera as usize].view;
            if let Some((intrinsic, pose)) = sfm.views.get(&view).and_then(|v| sfm.camera(v)) {
                let position = intrinsic.project(pose.to_camera(point));
                landmark.observations.insert(
                    view,
                    Observation {
                        position,
                        ..Observation::default()
                    },
                );
            }
        }
        dense.landmarks.insert(i as u32, landmark);
    }
    dense
}

fn remove_landmarks_without_observations(sfm: &mut SfmData) {
    sfm.landmarks.retain(|_, l| !l.observations.is_empty());
}

fn mesh_scene(arguments: &ArgMatches) -> anyhow::Result<()> {
    let timer = Instant::now();
    let text = |name: &str| arguments.get_one::<String>(name);
    let input = Path::new(text("input").expect("is required"));
    let output = Path::new(text("output").expect("is required"));
    let output_mesh = Path::new(text("outputMesh").expect("is required"));
    let depth_folder = text("depthMapsFolder").filter(|s| !s.is_empty());

    let partitioning = text("partitioning").expect("has a default");
    let repartition = text("repartition").expect("has a default");
    let mut from_depth_maps = true;
    let mut add_landmarks: bool = value(arguments, "addLandmarksToTheDensePointCloud");
    if depth_folder.is_none() {
        if repartition == "multiResolution" && partitioning == "singleBlock" {
            from_depth_maps = false;
            add_landmarks = true;
        } else {
            bail!(
                "Invalid input options:\n\
                 - Meshing from depth maps require --depthMapsFolder option.\n\
                 - Meshing from SfM require option --partitioning set to 'singleBlock' and \
                 option --repartition set to 'multiResolution'."
            );
        }
    }
    match (repartition.as_str(), partitioning.as_str()) {
        ("multiResolution", "singleBlock") => {}
        ("multiResolution", "auto") => {
            bail!("Meshing mode: 'multiResolution', partitioning: 'auto' is not yet implemented.")
        }
        ("multiResolution", _) => bail!("Partitioning mode is not defined"),
        _ => bail!("Repartition mode is not defined"),
    }

    let colorize: bool = value(arguments, "colorizeOutput");
    let save_raw: bool = value(arguments, "saveRawDensePointCloud");
    let share = |asked: bool, weight: f64| if asked { weight } else { 0.0 };
    let [
        reading,
        gathering,
        dividing,
        saving_raw,
        weighing,
        cutting,
        building,
        coloring,
        saving,
        writing,
    ] = av_cli::progress().steps([
        ("Read the scene", 1.0),
        ("Make the point cloud", 20.0),
        ("Divide the space", 4.0),
        ("Write the raw point cloud", share(save_raw, 5.0)),
        ("Weigh the space", 6.0),
        ("Cut the surface out", 12.0),
        ("Build the mesh", 6.0),
        ("Color the points", share(colorize, 5.0)),
        ("Write the point cloud", 20.0),
        ("Write the mesh", 4.0),
    ]);
    reading.start();
    let sfm = av_sfmdata::load(input).with_context(|| {
        format!(
            "The input SfMData file '{}' cannot be read.",
            input.display()
        )
    })?;
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;
    let cameras = match depth_folder {
        Some(folder) => Cameras::load_depth_maps(&sfm, Path::new(folder), 1)?,
        None => Cameras::load(&sfm, None, 1)?,
    };

    let seed: u32 = value(arguments, "seed");
    let fuse = FuseParams {
        max_input_points: value(arguments, "maxInputPoints"),
        max_points: value(arguments, "maxPoints"),
        min_step: value(arguments, "minStep"),
        min_vis: value(arguments, "minVis"),
        sim_factor: value(arguments, "simFactor"),
        angle_factor: value(arguments, "angleFactor"),
        pix_size_margin_init_coef: value(arguments, "pixSizeMarginInitCoef"),
        pix_size_margin_final_coef: value(arguments, "pixSizeMarginFinalCoef"),
        vote_margin_factor: value(arguments, "voteMarginFactor"),
        contribute_margin_factor: value(arguments, "contributeMarginFactor"),
        sim_gaussian_size_init: value(arguments, "simGaussianSizeInit"),
        sim_gaussian_size: value(arguments, "simGaussianSize"),
        min_angle_threshold: value(arguments, "minAngleThreshold"),
        refine_fuse: value(arguments, "refineFuse"),
        mask_helper_points_weight: value(arguments, "maskHelperPointsWeight"),
        mask_border_size: value(arguments, "maskBorderSize"),
    };
    let cloud_settings = CloudSettings {
        helper_points_grid_size: value(arguments, "helperPointsGridSize"),
        densify_front: value(arguments, "densifyNbFront"),
        densify_back: value(arguments, "densifyNbBack"),
        densify_scale: value(arguments, "densifyScale"),
        seed: (seed != 0).then_some(seed),
    };
    let graph_settings = GraphSettings {
        n_pixel_size_behind: value(arguments, "nPixelSizeBehind"),
        full_weight: value::<f64>(arguments, "fullWeight") as f32,
        vote_filtering_for_weakly_supported_surfaces: value(
            arguments,
            "voteFilteringForWeaklySupportedSurfaces",
        ),
        force_weight: None,
    };
    let filter = HallucinationFilter {
        min_segment_size: 10,
        invert_tetrahedron_based_on_neighbors_nb_iterations: value(
            arguments,
            "invertTetrahedronBasedOnNeighborsNbIterations",
        ),
        min_solid_angle_ratio: value(arguments, "minSolidAngleRatio"),
        nb_solid_angle_filtering_iterations: value(arguments, "nbSolidAngleFilteringIterations"),
    };

    let out_directory = output_mesh.parent().unwrap_or(Path::new(""));
    if !out_directory.as_os_str().is_empty() {
        fs::create_dir_all(out_directory)
            .with_context(|| format!("cannot create '{}'", out_directory.display()))?;
    }

    tracing::info!("Meshing mode: multi-resolution, partitioning: single block.");
    let bounding_box = match arguments.get_one::<String>("boundingBox") {
        Some(text) => BoundingBox::parse(text)?,
        None => BoundingBox::default(),
    };
    let estimate_space_from_sfm: bool = value(arguments, "estimateSpaceFromSfM");
    let hexahedron = if bounding_box.is_initialized() {
        bounding_box.to_hexahedron()
    } else if from_depth_maps && (!estimate_space_from_sfm || sfm.landmarks.is_empty()) {
        bail!(
            "Estimating the space from the depth maps is not ported yet: use a scene with \
             landmarks and --estimateSpaceFromSfM true, or give a --boundingBox."
        );
    } else {
        divide_space_from_sfm(
            &sfm,
            value(arguments, "estimateSpaceMinObservations"),
            value(arguments, "estimateSpaceMinObservationAngle"),
            value(arguments, "universePercentile"),
        )?
    };
    {
        let (length, width, height) = (
            hexahedron[0].x - hexahedron[1].x,
            hexahedron[0].y - hexahedron[3].y,
            hexahedron[0].z - hexahedron[4].z,
        );
        tracing::info!("bounding Box : length: {length}, width: {width}, height: {height}");
        let bbox = BoundingBox::from_hexahedron(&hexahedron);
        let path = out_directory.join("boundingBox.txt");
        // As Eigen prints three vectors: one number a line, right-aligned within each vector.
        let mut text = String::new();
        for vector in [&bbox.translation, &bbox.rotation, &bbox.scale] {
            let numbers: Vec<String> = vector.iter().map(|v| six_digits(*v)).collect();
            let width = numbers.iter().map(String::len).max().unwrap_or(0);
            for number in numbers {
                text.push_str(&format!("{number:>width$}\n"));
            }
        }
        if let Err(error) = fs::write(&path, text) {
            tracing::warn!(
                "Unable to create the bounding box file {}: {error}",
                path.display()
            );
        }
    }

    let cams: Vec<usize> = if from_depth_maps {
        cameras_intersecting(&cameras, &hexahedron)?
    } else {
        (0..cameras.cameras.len()).collect()
    };
    if cams.is_empty() {
        bail!("No camera to make the reconstruction");
    }

    let stage = Instant::now();
    reading.then(&gathering);
    let mut cloud = PointCloud::new(cameras.cameras.len());
    cloud.create_dense(
        &cameras,
        &sfm,
        depth_folder.map(Path::new),
        &hexahedron,
        &cams,
        add_landmarks,
        from_depth_maps.then_some(&fuse),
        &cloud_settings,
        &gathering,
    )?;
    gathering.then(&dividing);
    tracing::info!(
        "Dense point cloud in {:.2} s",
        stage.elapsed().as_secs_f64()
    );

    let stage = Instant::now();
    let tetrahedra = Tetrahedralization::new(&cloud.coords)?;
    tracing::info!(
        "Tetrahedralization: {} cells in {:.2} s",
        tetrahedra.cell_count(),
        stage.elapsed().as_secs_f64()
    );

    let colors = ColorConfig::from_environment()?;
    let extension = output
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    dividing.then(&saving_raw);
    if save_raw {
        tracing::info!("Save dense point cloud before cut and filtering.");
        let mut raw = create_dense_sfm_data(&sfm, &cameras, &cloud.coords, &cloud.points_cams());
        remove_landmarks_without_observations(&mut raw);
        if colorize {
            av_sfm::colorize::colorize(&mut raw, &colors, &saving_raw)?;
        }
        let path = out_directory.join(format!("densePointCloud_raw.{extension}"));
        av_sfmdata::save(&raw, &path, Parts::ALL_DENSE)
            .with_context(|| format!("cannot write '{}'", path.display()))?;
    }

    let stage = Instant::now();
    saving_raw.then(&weighing);
    let mut filler = GraphFiller::new(&cameras, &cloud, &tetrahedra, graph_settings);
    filler.build(&weighing);
    weighing.then(&cutting);
    tracing::info!("Graph weights in {:.2} s", stage.elapsed().as_secs_f64());
    let stage = Instant::now();
    let full = filler.binarize();
    tracing::info!("Graph cut in {:.2} s", stage.elapsed().as_secs_f64());

    cutting.then(&building);
    let mut mesher = Mesher::new(&cloud, &tetrahedra, full);
    mesher.graph_cut_post_processing(&filter);
    let mesh = mesher.create_mesh(value(arguments, "maxNbConnectedHelperPoints"));
    let (mesh, points_cams) = post_process(&mesh, &cloud.points_cams())?;

    if mesh.points.is_empty() || mesh.triangles.is_empty() {
        bail!("No valid mesh was generated.");
    }

    let mut dense = create_dense_sfm_data(&sfm, &cameras, &mesh.points, &points_cams);
    building.then(&coloring);
    if colorize {
        av_sfm::colorize::colorize(&mut dense, &colors, &coloring)?;
    }
    coloring.then(&saving);
    remove_landmarks_without_observations(&mut dense);
    tracing::info!("Save dense point cloud.");
    av_sfmdata::save(&dense, output, Parts::ALL_DENSE)
        .with_context(|| format!("cannot write '{}'", output.display()))?;

    saving.then(&writing);
    let format = mesh_format(output_mesh)?;
    tracing::info!("Save {format} mesh file.");
    mesh.write(output_mesh, format, mesh_write_options(arguments))
        .with_context(|| format!("cannot write '{}'", output_mesh.display()))?;
    tracing::info!("Task done in (s): {:.2}", timer.elapsed().as_secs_f64());
    Ok(())
}
