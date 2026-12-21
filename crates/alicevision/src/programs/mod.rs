pub mod camera_init;
pub mod convert_sfm_format;
pub mod depth_map_estimation;
pub mod depth_map_filtering;
pub mod export_images;
pub mod feature_extraction;
pub mod feature_matching;
pub mod image_matching;
pub mod intrinsics_transforming;
pub mod mesh_filtering;
pub mod meshing;
pub mod relative_pose_estimating;
pub mod sfm_bootstrapping;
pub mod sfm_colorizing;
pub mod sfm_expanding;
pub mod sfm_transform;
pub mod texturing;
pub mod tracks_building;

/// Which of `count` items the part `iteration` of `blocks` works on, as upstream splits them.
fn part(count: usize, iteration: i64, blocks: i64) -> std::ops::Range<usize> {
    let iteration = iteration.max(0) as usize;
    let blocks = blocks.max(1) as usize;
    let (start, length) = if count <= blocks {
        (iteration, 1)
    } else {
        let (size, rest) = (count / blocks, count % blocks);
        (
            iteration.saturating_mul(size) + iteration.min(rest),
            size + usize::from(iteration < rest),
        )
    };
    start.min(count)..start.saturating_add(length).min(count)
}

/// `--backend`: which GPU runtime to compute on. Upstream takes 0 for CUDA and 1 for SYCL.
fn backend_argument() -> clap::Arg {
    clap::Arg::new("backend")
        .long("backend")
        .value_name("backend")
        .default_value("auto")
        .value_parser(|text: &str| av_depthmap::Backend::parse(text))
        .help(
            "GPU runtime to compute on: auto (the first of cuda, rocm, metal and vulkan that \
             has a device), cuda, rocm, vulkan or metal. 0 is cuda, 1 is auto.",
        )
}

/// The GPU to compute on, as `--backend` asks, and which one it is.
fn gpu(arguments: &clap::ArgMatches) -> anyhow::Result<av_depthmap::Client> {
    let backend = *arguments
        .get_one::<av_depthmap::Backend>("backend")
        .expect("has a default");
    let client = av_depthmap::client(backend).map_err(anyhow::Error::msg)?;
    tracing::info!("Computing on {} (--backend {backend}).", client.name());
    Ok(client)
}
