mod animation;
pub mod apply_calibration;
pub mod camera_init;
pub mod checkerboard_detection;
pub mod color_checker_correction;
pub mod color_checker_detection;
pub mod convert_distortion;
pub mod convert_sfm_format;
pub mod depth_map_estimation;
pub mod depth_map_filtering;
pub mod depthmap_tracks_injecting;
pub mod distortion_calibration;
pub mod export_alembic;
pub mod export_animated_camera;
pub mod export_distortion;
pub mod export_images;
pub mod export_meshroom_maya;
pub mod feature_extraction;
pub mod feature_matching;
mod hdr;
mod image_input;
pub mod image_matching;
pub mod image_processing;
pub mod import_alembic;
pub mod import_e57;
pub mod intrinsics_transforming;
pub mod keyframe_selection;
pub mod ldr_to_hdr_calibration;
pub mod ldr_to_hdr_merge;
pub mod ldr_to_hdr_sampling;
mod lidar;
pub mod lidar_decimating;
pub mod lidar_merging;
pub mod lidar_meshing;
pub mod mask_eroding;
pub mod mask_processing;
mod masks;
pub mod mesh_decimate;
pub mod mesh_filtering;
pub mod meshing;
pub mod nodal_sfm;
pub mod panorama_compositing;
pub mod panorama_estimation;
pub mod panorama_init;
pub mod panorama_merging;
pub mod panorama_post_processing;
pub mod panorama_prepare_images;
pub mod panorama_seams;
pub mod panorama_warping;
pub mod relative_pose_estimating;
pub mod sfm_bootstrapping;
pub mod sfm_colorizing;
pub mod sfm_expanding;
pub mod sfm_merge;
pub mod sfm_pose_injecting;
pub mod sfm_split_reconstructed;
pub mod sfm_survey_injecting;
pub mod sfm_transfer;
pub mod sfm_transform;
pub mod sfm_triangulating;
pub mod sfm_triangulation;
mod storage;
pub mod texturing;
pub mod tracks_building;
pub mod tracks_merging;
mod warped;

/// `--randomSeed`, where a negative one stands for a random one.
fn seed(arguments: &clap::ArgMatches) -> u32 {
    use std::hash::{BuildHasher, RandomState};
    let seed = arguments.get_one::<i64>("randomSeed").expect("is present");
    u32::try_from(*seed).unwrap_or_else(|_| RandomState::new().hash_one(0u8) as u32)
}

/// The mesh format a program's output path names, as upstream takes it from the extension.
fn mesh_format(path: &std::path::Path) -> anyhow::Result<av_mesh::MeshFormat> {
    av_mesh::MeshFormat::of_path(path).ok_or_else(|| {
        anyhow::anyhow!(
            "cannot write '{}': the extension is not one of obj, fbx, gltf, glb, stl and ply",
            path.display()
        )
    })
}

/// The mesh `--meshFilename` names, to send rays against.
fn ray_mesh(file: &str) -> anyhow::Result<av_mesh::RayMesh> {
    use anyhow::Context;
    let mesh = av_mesh::Mesh::read(std::path::Path::new(file))
        .with_context(|| format!("cannot read the mesh '{file}'"))?;
    anyhow::ensure!(
        !mesh.triangles.is_empty(),
        "the mesh '{file}' has no triangles"
    );
    tracing::info!("the mesh has {} triangles", mesh.triangles.len());
    Ok(av_mesh::RayMesh::new(mesh))
}

/// The options of `--asciiMesh`.
fn mesh_write_options(arguments: &clap::ArgMatches) -> av_mesh::WriteOptions {
    av_mesh::WriteOptions {
        ascii: arguments.get_one::<bool>("asciiMesh") == Some(&true),
    }
}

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

/// `--backend`: which GPU runtimes and devices to compute on. Upstream takes 0 for CUDA and 1 for
/// SYCL, one value; here there can be several, each a runtime and optionally its devices.
fn backend_argument() -> clap::Arg {
    clap::Arg::new("backend")
        .long("backend")
        .value_name("backend")
        .num_args(1..)
        .action(clap::ArgAction::Append)
        .default_value("auto")
        .value_parser(|text: &str| av_depthmap::Request::parse(text))
        .help(
            "GPUs to compute on: auto (every runtime with a device, the vendors' own first, each              card once), or runtimes (cuda, rocm, metal, vulkan), each alone for all its devices              or as runtime:device,device for some: a PCI address (0000:03:00.0), the index it is              listed at, or part of its name. Several may be given: --backend rocm vulkan:Arc.              0 is cuda, 1 is auto.",
        )
}

/// `--nbGPUs`: how many of the devices to use. Upstream's `0` is all of them.
fn gpu_count_argument() -> clap::Arg {
    clap::Arg::new("nbGPUs")
        .long("nbGPUs")
        .value_name("count")
        .default_value("0")
        .value_parser(clap::value_parser!(usize))
        .help("Number of GPUs/devices to use (0 means use all available).")
}

/// The GPUs to compute on, as `--backend` and `--nbGPUs` ask: one client for each.
fn gpus(arguments: &clap::ArgMatches) -> anyhow::Result<Vec<av_depthmap::Client>> {
    let requests: Vec<av_depthmap::Request> = arguments
        .get_many::<av_depthmap::Request>("backend")
        .expect("has a default")
        .cloned()
        .collect();
    let wanted = arguments.get_one::<usize>("nbGPUs").copied().unwrap_or(0);
    let selection = av_depthmap::gpus(&requests, wanted).map_err(anyhow::Error::msg)?;
    let count = selection.gpus.len();
    for (index, gpu) in selection.gpus.iter().enumerate() {
        tracing::info!("GPU {index} (of {count}): {}.", gpu.describe());
    }
    for skipped in &selection.skipped {
        tracing::info!("Used once: {skipped}.");
    }
    if wanted > count {
        tracing::warn!("--nbGPUs is {wanted}, this machine has {count}");
    }
    Ok(selection.gpus.into_iter().map(|gpu| gpu.client).collect())
}

/// Runs `work` for each of `items` on the GPUs, one thread for each, as upstream does with its
/// CUDA devices. A thread takes a run of neighbouring items at a time, so that the views it
/// takes share the images it has already uploaded, and the next run when it is done, so that a
/// slow GPU is not waited for. `state` makes what a thread keeps from one item to the next.
/// The first error stops the others after their current item.
fn on_gpus<S>(
    clients: &[av_depthmap::Client],
    items: std::ops::Range<usize>,
    state: impl Fn() -> S + Sync,
    work: impl Fn(&av_depthmap::Client, &mut S, usize) -> anyhow::Result<()> + Sync,
) -> anyhow::Result<()> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let workers = clients.len().min(items.len());
    if workers == 0 {
        return Ok(());
    }
    let run = items.len().div_ceil(4 * workers).max(1);
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let failure: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for client in &clients[..workers] {
            scope.spawn(|| {
                let mut kept = state();
                loop {
                    let start = next.fetch_add(run, Ordering::Relaxed);
                    if start >= items.len() {
                        return;
                    }
                    for item in start..(start + run).min(items.len()) {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        if let Err(error) = work(client, &mut kept, items.start + item) {
                            stop.store(true, Ordering::Relaxed);
                            failure
                                .lock()
                                .expect("no panic holds it")
                                .get_or_insert(error);
                            return;
                        }
                    }
                }
            });
        }
    });
    match failure.into_inner().expect("no panic holds it") {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn every_item_is_worked_on_once_by_some_gpu() {
        let client = av_depthmap::client(av_depthmap::Backend::Auto).expect("needs a GPU");
        let clients = vec![client.clone(), client.clone(), client];
        let done = Mutex::new(Vec::new());
        on_gpus(
            &clients,
            5..30,
            || 0usize,
            |_, kept, item| {
                *kept += 1;
                done.lock().unwrap().push(item);
                Ok(())
            },
        )
        .unwrap();
        let mut done = done.into_inner().unwrap();
        done.sort_unstable();
        assert_eq!(done, (5..30).collect::<Vec<_>>());
    }

    #[test]
    fn the_first_error_is_returned_and_stops_the_rest() {
        let client = av_depthmap::client(av_depthmap::Backend::Auto).expect("needs a GPU");
        let clients = vec![client.clone(), client];
        let count = Mutex::new(0);
        let result = on_gpus(
            &clients,
            0..1000,
            || (),
            |_, _, item| {
                *count.lock().unwrap() += 1;
                anyhow::ensure!(item != 3, "item 3 failed");
                Ok(())
            },
        );
        assert_eq!(result.unwrap_err().to_string(), "item 3 failed");
        assert!(*count.lock().unwrap() < 1000);
    }

    #[test]
    fn no_gpu_or_no_item_is_nothing_to_do() {
        on_gpus(&[], 0..5, || (), |_, _, _| unreachable!()).unwrap();
        let client = av_depthmap::client(av_depthmap::Backend::Auto).expect("needs a GPU");
        on_gpus(&[client], 2..2, || (), |_, _, _| unreachable!()).unwrap();
    }
}
