//! `aliceVision_texturing`: gives a mesh texture coordinates and textures from the photos.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use super::mesh_write_options;
use anyhow::{Context, bail};
use av_image::ColorConfig;
use av_mesh::MeshFormat;
use av_mesh::{
    Inputs, Material, Mesh, Remapping, TextureParams, TexturedMesh, UvAtlas, Views, Visibility,
    generate_textures, pull, push, reference_points, subdivide, unwrap_basic, unwrap_charts,
};
use av_mvs::Cameras;
use clap::{Arg, ArgMatches, Command, value_parser};

const FILE_TYPES: [&str; 5] = ["none", "exr", "jpg", "png", "tif"];

fn file_type(name: &str) -> Result<String, String> {
    let name = name.to_ascii_lowercase();
    let name = match name.as_str() {
        "jpeg" => "jpg",
        "tiff" => "tif",
        other => other,
    }
    .to_owned();
    if FILE_TYPES.contains(&name.as_str()) {
        Ok(name)
    } else {
        Err(format!("expected one of {}", FILE_TYPES.join(", ")))
    }
}

fn remapping(name: &str) -> Result<Remapping, String> {
    match name {
        "Pull" => Ok(Remapping::Pull),
        "Push" => Ok(Remapping::Push),
        "PullPush" => Ok(Remapping::PullPush),
        "MeshItself" => Ok(Remapping::MeshItself),
        _ => Err("expected Pull, Push, PullPush or MeshItself".to_owned()),
    }
}

fn command() -> Command {
    let types = "Texture file type: exr, jpg, png, tif or none.";
    Command::new("aliceVision_texturing")
        .about("AliceVision texturing")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("Dense point cloud SfMData file."),
        )
        .arg(
            Arg::new("inputMesh")
                .long("inputMesh")
                .required(true)
                .help("Input mesh to texture."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Folder for output mesh."),
        )
        .next_help_heading("Optional parameters")
        .arg(Arg::new("inputRefMesh").long("inputRefMesh").help(
            "Optional input mesh to compute height maps and normal maps. If not provided, no \
             additional maps with geometric information will be generated.",
        ))
        .arg(Arg::new("imagesFolder").long("imagesFolder").help(
            "Use images from a specific folder instead of those specify in the SfMData file.\n\
             Filename should be the image UID.",
        ))
        .arg(Arg::new("normalsFolder").long("normalsFolder").help(
            "Use normal maps from a specific folder to texture the mesh.\nFilename should be: \
             UID_normalMap.",
        ))
        .arg(
            Arg::new("textureSide")
                .long("textureSide")
                .value_name("number")
                .value_parser(value_parser!(u32))
                .default_value("8192")
                .help("Output texture size."),
        )
        .arg(
            Arg::new("downscale")
                .long("downscale")
                .value_name("number")
                .value_parser(value_parser!(u32))
                .default_value("1")
                .help("Texture downscale factor."),
        )
        .arg(
            av_cli::boolean("asciiMesh", false)
                .help("Write STL and PLY meshes as text, as upstream does (not in upstream: binary is the default here)."),
        )
        .arg(
            Arg::new("outputMeshFileType")
                .long("outputMeshFileType")
                .default_value("obj")
                .help("Output mesh file type."),
        )
        .arg(
            Arg::new("colorMappingFileType")
                .long("colorMappingFileType")
                .value_parser(file_type)
                .default_value("none")
                .help(types),
        )
        .arg(
            Arg::new("heightFileType")
                .long("heightFileType")
                .value_parser(file_type)
                .default_value("none")
                .help(types),
        )
        .arg(
            Arg::new("normalFileType")
                .long("normalFileType")
                .value_parser(file_type)
                .default_value("none")
                .help(types),
        )
        .arg(
            Arg::new("displacementMappingFileType")
                .long("displacementMappingFileType")
                .value_parser(file_type)
                .default_value("none")
                .help(types),
        )
        .arg(
            Arg::new("bumpType")
                .long("bumpType")
                .default_value("Normal")
                .help("Use HeightMap for displacement or bump mapping."),
        )
        .arg(
            Arg::new("unwrapMethod")
                .long("unwrapMethod")
                .default_value("Basic")
                .help(
                    "Method to unwrap input mesh if it does not have UV coordinates.\n * Basic \
                     (> 600k faces) fast and simple. Can generate multiple atlases.\n * LSCM \
                     (<= 600k faces): optimize space. Generates one atlas.\n * ABF (<= 300k \
                     faces): optimize space and stretch. Generates one atlas.'",
                ),
        )
        .arg(av_cli::boolean("useUDIM", true).help("Use UDIM UV mapping."))
        .arg(av_cli::boolean("fillHoles", false).help("Fill texture holes with plausible values."))
        .arg(
            Arg::new("padding")
                .long("padding")
                .value_name("number")
                .value_parser(value_parser!(u32))
                .default_value("5")
                .help("Texture edge padding size in pixels."),
        )
        .arg(
            Arg::new("multiBandDownscale")
                .long("multiBandDownscale")
                .value_name("number")
                .value_parser(value_parser!(u32))
                .default_value("4")
                .help("Width of frequency bands."),
        )
        .arg(
            Arg::new("multiBandNbContrib")
                .long("multiBandNbContrib")
                .value_name("number")
                .num_args(1..)
                .value_parser(value_parser!(i32))
                .default_values(["1", "5", "10", "0"])
                .help("Number of contributions per frequency band."),
        )
        .arg(av_cli::boolean("useScore", true).help(
            "Use triangles scores (based on observations and re-projected areas in source \
             images) for weighting contributions.",
        ))
        .arg(
            Arg::new("bestScoreThreshold")
                .long("bestScoreThreshold")
                .value_name("number")
                .value_parser(value_parser!(f64))
                .default_value("0.1")
                .help("(0.0 to disable filtering based on threshold to relative best score)."),
        )
        .arg(
            Arg::new("angleHardThreshold")
                .long("angleHardThreshold")
                .value_name("number")
                .value_parser(value_parser!(f64))
                .default_value("90")
                .help("(0.0 to disable angle hard threshold filtering)."),
        )
        .arg(
            Arg::new("workingColorSpace")
                .long("workingColorSpace")
                .default_value("sRGB")
                .help(
                    "Color space for the texturing internal computation (does not impact the \
                     output file color space).",
                ),
        )
        .arg(
            Arg::new("outputColorSpace")
                .long("outputColorSpace")
                .default_value("AUTO")
                .help("Output file colorspace."),
        )
        .arg(av_cli::boolean("correctEV", true).help("Option to uniformize images exposure."))
        .arg(
            av_cli::boolean("forceVisibleByAllVertices", false)
                .help("Triangle visibility is based on the union of vertices visibility."),
        )
        .arg(av_cli::boolean("flipNormals", false).help(
            "Option to flip face normals. It can be needed as it depends on the vertices order \
             in triangles and the convention changes from one software to another.",
        ))
        .arg(
            Arg::new("visibilityRemappingMethod")
                .long("visibilityRemappingMethod")
                .value_parser(remapping)
                .default_value("PullPush")
                .help(
                    "Method to remap visibilities from the reconstruction to the input mesh.\n * \
                     Pull: For each vertex of the input mesh, pull the visibilities from the \
                     closest vertex in the reconstruction.\n * Push: For each vertex of the \
                     reconstruction, push the visibilities to the closest triangle in the input \
                     mesh.\n * PullPush: Combine results from Pull and Push results.'",
                ),
        )
        .arg(
            Arg::new("subdivisionTargetRatio")
                .long("subdivisionTargetRatio")
                .value_name("number")
                .value_parser(value_parser!(f32))
                .default_value("0.8")
                .help(
                    "Percentage of the density of the reconstruction as the target for the \
                     subdivision (0: disable subdivision, 0.5: half density of the \
                     reconstruction, 1: full density of the reconstruction).",
                ),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(texture(&matches))
}

fn value<T: Clone + Send + Sync + 'static>(arguments: &ArgMatches, name: &str) -> T {
    arguments
        .get_one::<T>(name)
        .unwrap_or_else(|| panic!("{name} has a default"))
        .clone()
}

fn text(arguments: &ArgMatches, name: &str) -> String {
    value::<String>(arguments, name)
}

/// The cameras that see each point of the mesh, from those of the reference points.
fn remap(
    method: Remapping,
    reference: &[nalgebra::Vector3<f64>],
    reference_visibility: &Visibility,
    mesh: &Mesh,
) -> anyhow::Result<Visibility> {
    let mut visibility = Vec::new();
    if method.pulls() {
        pull(reference, reference_visibility, mesh, &mut visibility)?;
    }
    if method.pushes() {
        tracing::info!("remapMeshVisibility based on triangles start.");
        push(reference, reference_visibility, mesh, &mut visibility);
        tracing::info!("remapMeshVisibility done.");
    }
    if visibility.iter().all(Vec::is_empty) {
        bail!("No visibility after visibility remapping.");
    }
    Ok(visibility)
}

fn texture(arguments: &ArgMatches) -> anyhow::Result<()> {
    let timer = Instant::now();
    let input = Path::new(arguments.get_one::<String>("input").expect("required"));
    let input_mesh = Path::new(arguments.get_one::<String>("inputMesh").expect("required"));
    let output = Path::new(arguments.get_one::<String>("output").expect("required"));
    let images = arguments.get_one::<String>("imagesFolder").map(Path::new);
    let colour_type = text(arguments, "colorMappingFileType");
    let ratio: f32 = value(arguments, "subdivisionTargetRatio");
    let method: Remapping = value(arguments, "visibilityRemappingMethod");

    let mesh_type: MeshFormat = text(arguments, "outputMeshFileType")
        .parse()
        .map_err(|e| anyhow::anyhow!("--outputMeshFileType: {e}"))?;
    // What upstream does that is not ported.
    let unwrap_method = text(arguments, "unwrapMethod");
    let basic_unwrap = unwrap_method.eq_ignore_ascii_case("basic");
    if !basic_unwrap
        && !unwrap_method.eq_ignore_ascii_case("lscm")
        && !unwrap_method.eq_ignore_ascii_case("abf")
    {
        bail!("Invalid unwrap method: {unwrap_method}");
    }
    if method == Remapping::MeshItself {
        bail!("--visibilityRemappingMethod MeshItself is not ported yet");
    }
    if colour_type == "tif" {
        bail!("tif texture files are not ported yet");
    }
    let maps = [
        "heightFileType",
        "normalFileType",
        "displacementMappingFileType",
    ]
    .into_iter()
    .any(|name| text(arguments, name) != "none");
    // `--normalsFolder` is used only for those maps, as upstream: Meshroom
    // passes it empty by default.
    if maps {
        bail!("height, normal and displacement maps are not ported yet");
    }

    let params = TextureParams {
        texture_side: value(arguments, "textureSide"),
        downscale: value::<u32>(arguments, "downscale").max(1),
        padding: value(arguments, "padding"),
        fill_holes: value(arguments, "fillHoles"),
        multi_band_downscale: value(arguments, "multiBandDownscale"),
        multi_band_contributions: arguments
            .get_many::<i32>("multiBandNbContrib")
            .expect("has a default")
            .copied()
            .collect(),
        use_score: value(arguments, "useScore"),
        best_score_threshold: value(arguments, "bestScoreThreshold"),
        angle_hard_threshold: value(arguments, "angleHardThreshold"),
        force_visible_by_all_vertices: value(arguments, "forceVisibleByAllVertices"),
        correct_ev: value(arguments, "correctEV"),
        working_color_space: text(arguments, "workingColorSpace"),
        output_color_space: text(arguments, "outputColorSpace"),
        extension: colour_type.clone(),
        use_udim: value(arguments, "useUDIM"),
    };

    let share = |asked: bool, weight: f64| if asked { weight } else { 0.0 };
    let [reading, unwrapping, dividing, texturing, writing] = av_cli::progress().steps([
        ("Read the mesh", 1.5),
        ("Unwrap the mesh", if basic_unwrap { 1.0 } else { 10.0 }),
        ("Subdivide the mesh", share(ratio > 0.0, 1.0)),
        ("Make the textures", share(colour_type != "none", 30.0)),
        ("Write the mesh", 1.0),
    ]);
    reading.start();
    tracing::info!("Load dense point cloud.");
    let sfm = av_sfmdata::load(input).with_context(|| {
        format!(
            "The input SfMData file '{}' cannot be read.",
            input.display()
        )
    })?;
    let cameras = Cameras::load(&sfm, images, 1)?;
    let views = Views::new(&sfm, &cameras).context("a view has no intrinsic")?;
    let colors = ColorConfig::from_environment()?;
    std::fs::create_dir_all(output)
        .with_context(|| format!("cannot create '{}'", output.display()))?;

    tracing::info!("Load input mesh.");
    let mut mesh = Mesh::read(input_mesh).with_context(|| {
        format!(
            "Unable to read input mesh from the file: {}",
            input_mesh.display()
        )
    })?;
    if std::fs::read_to_string(input_mesh)
        .is_ok_and(|text| text.lines().any(|line| line.starts_with("vt ")))
    {
        bail!("input meshes that have texture coordinates are not ported yet");
    }
    if value::<bool>(arguments, "flipNormals") {
        tracing::info!("Invert triangle orientations.");
        mesh.triangles.iter_mut().for_each(|t| t.swap(1, 2));
    }

    tracing::info!("Convert dense point cloud into ref mesh");
    let (reference, reference_visibility) = reference_points(&sfm, &cameras);

    let triangle_count = mesh.triangles.len();
    let mut textured = TexturedMesh {
        mesh,
        uvs: Vec::new(),
        triangle_uvs: vec![[0; 3]; triangle_count],
        triangle_atlas: vec![0; triangle_count],
        atlas_count: 0,
    };

    reading.then(&unwrapping);
    // The mesh has no texture coordinates: they need to know which cameras see what.
    let mut visibility = remap(method, &reference, &reference_visibility, &textured.mesh)?;
    tracing::info!(
        "Input mesh has no UV coordinates, start unwrapping ({})",
        if basic_unwrap {
            "Basic"
        } else {
            unwrap_method.as_str()
        }
    );
    if basic_unwrap {
        tracing::info!(
            "Generating UVs (textureSide: {}; padding: {}).",
            params.texture_side,
            params.padding
        );
        let atlas = UvAtlas::new(
            &textured,
            &views,
            &visibility,
            params.texture_side,
            params.padding,
        )?;
        unwrap_basic(&mut textured, &atlas, &views, params.use_udim);
    } else {
        // Upstream hands the mesh to Geograms ABF or spectral LSCM; both are done by one
        // least-squares conformal flattening here.
        tracing::info!("Start mesh atlasing.");
        let charts = unwrap_charts(&mut textured, params.texture_side, params.padding)?;
        tracing::info!("Mesh atlasing done ({charts} charts).");
        if textured.atlas_count > 1 && !params.use_udim {
            tracing::warn!(
                "The charts need {} atlases: use --useUDIM to have them all.",
                textured.atlas_count
            );
        }
    }
    tracing::info!("Unwrapping done.");
    unwrapping.then(&dividing);

    if ratio > 0.0 {
        tracing::info!("Subdivide mesh.");
        let cut = subdivide(&mut textured, &reference, ratio)?;
        tracing::info!("Number of triangle subdivisions: {cut}");
        if cut > 0 {
            tracing::info!("updateAtlases");
            // Every point is new to the cameras: the new ones have none yet.
            visibility = remap(method, &reference, &reference_visibility, &textured.mesh)?;
        }
    }

    dividing.then(&texturing);
    let mut names = Vec::new();
    if colour_type != "none" {
        tracing::info!("Generate textures.");
        let inputs = Inputs {
            mesh: &textured,
            visibility: &visibility,
            views: &views,
            colors: &colors,
        };
        let memory = av_cli::memory_budget(arguments);
        names = generate_textures(&inputs, &params, output, memory, &texturing)?;
    }
    texturing.then(&writing);

    tracing::info!("Saving {mesh_type} mesh file.");
    textured
        .write(
            output,
            "texturedMesh",
            mesh_type,
            &Material::default(),
            &names,
            mesh_write_options(arguments),
        )
        .with_context(|| format!("cannot write the mesh in '{}'", output.display()))?;
    tracing::info!("Task done in (s): {:.2}", timer.elapsed().as_secs_f64());
    Ok(())
}
