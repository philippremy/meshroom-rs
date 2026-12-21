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

/// `--nbGPUs`: how many of the runtime's devices to use. Upstream's `0` is all of them.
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
    let backend = *arguments
        .get_one::<av_depthmap::Backend>("backend")
        .expect("has a default");
    let wanted = arguments.get_one::<usize>("nbGPUs").copied().unwrap_or(0);
    let clients = av_depthmap::clients(backend, wanted).map_err(anyhow::Error::msg)?;
    for (index, client) in clients.iter().enumerate() {
        tracing::info!(
            "GPU {index} (of {}): {} (--backend {backend}).",
            clients.len(),
            client.name()
        );
    }
    if wanted > clients.len() {
        tracing::warn!("--nbGPUs is {wanted}, this machine has {}", clients.len());
    }
    Ok(clients)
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
