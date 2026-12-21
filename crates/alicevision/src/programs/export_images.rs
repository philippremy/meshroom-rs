//! `aliceVision_exportImages`: writes a scene's images as if they were taken with other
//! cameras, for example with the distortion removed.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, bail, ensure};
use av_camera::Intrinsic;
use av_core::IndexT;
use av_image::{
    Attribute, ColorConfig, Storage, Windows, contains, exr_attributes, read_linear_rgba,
    read_mask, read_spec, remap_by, sample_linear, write_exr_rgba,
};
use av_sfmdata::{ExposureSetting, Parts};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use nalgebra::Vector2;
use rayon::prelude::*;

/// Half precision's largest value.
const HALF_MAX: f32 = 65504.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StorageType {
    Float,
    Half,
    HalfFinite,
    Auto,
}

fn storage_type(name: &str) -> Result<StorageType, String> {
    match name.to_ascii_lowercase().as_str() {
        "float" => Ok(StorageType::Float),
        "half" => Ok(StorageType::Half),
        "halffinite" => Ok(StorageType::HalfFinite),
        "auto" => Ok(StorageType::Auto),
        _ => Err("expected float, half, halfFinite or auto".to_owned()),
    }
}

const FILE_TYPES: [&str; 4] = ["exr", "jpg", "png", "tif"];

fn file_type(name: &str) -> Result<String, String> {
    let name = name.to_ascii_lowercase();
    if FILE_TYPES.contains(&name.as_str()) {
        Ok(name)
    } else {
        Err(format!("expected one of {}", FILE_TYPES.join(", ")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Naming {
    FrameId,
    ViewId,
    Keep,
}

fn command() -> Command {
    Command::new("aliceVision_exportImages")
        .about("AliceVision exportImages")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("Input SfMData file."),
        )
        .arg(
            Arg::new("target")
                .long("target")
                .short('t')
                .required(true)
                .help("Target SfMData file: the cameras the images are exported for."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output folder."),
        )
        .arg(
            Arg::new("outputSfMData")
                .long("outputSfMData")
                .default_value("")
                .help("Destination SfMData, the target with the exported images."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("outputFileType")
                .long("outputFileType")
                .value_parser(file_type)
                .default_value("exr")
                .help("Output file type: exr, jpg, png, tif. Only exr is ported."),
        )
        .arg(
            Arg::new("rangeStart")
                .long("rangeStart")
                .value_parser(value_parser!(i32))
                .allow_negative_numbers(true)
                .default_value("-1")
                .help("Range image index start."),
        )
        .arg(
            Arg::new("rangeSize")
                .long("rangeSize")
                .value_parser(value_parser!(i32))
                .allow_negative_numbers(true)
                .default_value("1")
                .help("Range size."),
        )
        .arg(av_cli::boolean("evCorrection", false).help("Correct exposure value."))
        .arg(av_cli::boolean("exportFullROD", false).help(
            "Export undistorted images with the full Region of Definition (RoD). Only supported \
             by the EXR image file format.",
        ))
        .arg(
            Arg::new("namingMode")
                .long("namingMode")
                .default_value("frameid")
                .help("Naming mode: frameid, viewid, keep (any other is keep)."),
        )
        .arg(
            Arg::new("masksFolders")
                .long("masksFolders")
                .num_args(1..)
                .action(ArgAction::Append)
                .help(
                    "Use masks from these folders. Filename should be the same or the image UID.",
                ),
        )
        .arg(
            Arg::new("maskExtension")
                .long("maskExtension")
                .default_value("png")
                .help("File extension of the masks to use."),
        )
        .arg(
            Arg::new("storageDataType")
                .long("storageDataType")
                .value_parser(storage_type)
                .default_value("halfFinite")
                .help("Storage data type of EXR files: float, half, halfFinite, auto."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match export(&matches) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn get<'a>(arguments: &'a ArgMatches, name: &str) -> &'a str {
    arguments.get_one::<String>(name).expect("has a value")
}

/// The pixels a camera's image has, as the source image's coordinates, where the target camera
/// sees what the source one sees: the extent of the source image's border, as upstream finds it.
fn region_of_definition(source: &Intrinsic, target: &Intrinsic) -> (i32, i32, i32, i32) {
    let (w, h) = (f64::from(source.width), f64::from(source.height));
    let (centre_x, centre_y) = (w * 0.5, h * 0.5);
    // The corners, then the middles of the edges.
    let points = [
        (0.0, 0.0),
        (w - 1.0, 0.0),
        (0.0, h - 1.0),
        (w - 1.0, h - 1.0),
        (centre_x, 0.0),
        (centre_x, h - 1.0),
        (0.0, centre_y),
        (w - 1.0, centre_y),
    ];
    let (mut min_x, mut min_y) = (f64::MAX, f64::MAX);
    let (mut max_x, mut max_y) = (f64::MIN, f64::MIN);
    for (x, y) in points {
        let pixel = target.project(source.back_project(Vector2::new(x, y)));
        min_x = min_x.min(pixel.x);
        min_y = min_y.min(pixel.y);
        max_x = max_x.max(pixel.x);
        max_y = max_y.max(pixel.y);
    }
    // Cut to integers, as upstream's region does.
    (
        min_x as i32,
        (max_x + 1.0) as i32,
        min_y as i32,
        (max_y + 1.0) as i32,
    )
}

/// Whether two cameras are the same but for their distortion, as Eigen's `isApprox` sees
/// their numbers.
fn same_but_distortion(a: &Intrinsic, b: &Intrinsic) -> bool {
    let approx = |x: Vector2<f64>, y: Vector2<f64>| {
        (x - y).norm_squared() <= 1e-24 * x.norm_squared().min(y.norm_squared())
    };
    a.width == b.width
        && a.height == b.height
        && a.sensor_width == b.sensor_width
        && a.sensor_height == b.sensor_height
        && a.serial_number == b.serial_number
        && a.initialization_mode == b.initialization_mode
        && a.model() == b.model()
        && approx(a.scale, b.scale)
        && approx(a.offset, b.offset)
        && (approx(a.initial_scale, b.initial_scale)
            || (a.initial_scale.x < 0.0 && b.initial_scale.x < 0.0))
        && a.ratio_locked == b.ratio_locked
        && a.offset_locked == b.offset_locked
        && a.scale_locked == b.scale_locked
}

fn full_transform_needed(source: &Intrinsic, target: &Intrinsic) -> bool {
    target.has_distortion()
        || source.model() != target.model()
        || !same_but_distortion(source, target)
}

/// What a window of the target image shows, sampled from the source: every pixel is traced
/// from the target camera into the world and from there into the source camera.
fn transform_full(
    source: &[[f32; 4]],
    source_size: (usize, usize),
    from: &Intrinsic,
    to: &Intrinsic,
    origin: (i32, i32),
    size: (usize, usize),
) -> Vec<[f32; 4]> {
    remap_by(source, source_size, size, [0.0; 4], |y, x| {
        let pixel = Vector2::new(
            f64::from(x as i32 + origin.0),
            f64::from(y as i32 + origin.1),
        );
        let there = from.project(to.back_project(pixel));
        [there.x, there.y]
    })
}

/// The same for a target that differs from the source in its distortion only: the distortion
/// is added to the target's camera plane.
fn transform_distortion(
    source: &[[f32; 4]],
    (width, height): (usize, usize),
    from: &Intrinsic,
    to: &Intrinsic,
    origin: (i32, i32),
    size: (usize, usize),
) -> Vec<[f32; 4]> {
    let mut output = vec![[0.0f32; 4]; size.0 * size.1];
    output
        .par_chunks_mut(size.0.max(1))
        .enumerate()
        .for_each(|(y, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let pixel = Vector2::new(
                    f64::from(x as i32 + origin.0),
                    f64::from(y as i32 + origin.1),
                );
                let seen = from.camera_to_image(from.add_distortion(to.image_to_camera(pixel)));
                if contains(width, height, seen.y, seen.x) {
                    *out = sample_linear(source, width, height, seen.y as f32, seen.x as f32);
                }
            }
        });
    output
}

/// What is needed to export one view.
struct Job {
    view: IndexT,
    source: PathBuf,
    destination: PathBuf,
    from: Intrinsic,
    to: Intrinsic,
    exposure: f64,
}

struct Settings {
    ev_correction: bool,
    full_rod: bool,
    masks_folders: Vec<PathBuf>,
    mask_extension: String,
    storage: StorageType,
    median_exposure: f64,
    colors: ColorConfig,
}

fn find_mask(settings: &Settings, job: &Job) -> Option<PathBuf> {
    let extension = settings.mask_extension.trim_start_matches('.');
    settings.masks_folders.iter().find_map(|folder| {
        if folder.as_os_str().is_empty() || !folder.exists() {
            return None;
        }
        let by_id = folder.join(job.view.to_string()).with_extension(extension);
        let by_name = folder
            .join(job.source.file_name()?)
            .with_extension(extension);
        [by_id, by_name].into_iter().find(|path| path.exists())
    })
}

fn process_image(settings: &Settings, job: &Job) -> anyhow::Result<()> {
    let mut metadata = read_spec(&job.source)
        .with_context(|| {
            format!(
                "impossible to read the metadata of '{}'",
                job.source.display()
            )
        })?
        .metadata;
    let exposure_compensation = (settings.median_exposure / job.exposure) as f32;
    let ev = (1.0 / job.exposure).log2() as f32;
    metadata.insert("AliceVision:ColorSpace".to_owned(), "linear".to_owned());

    let started = std::time::Instant::now();
    let image = read_linear_rgba(&job.source, &settings.colors)
        .with_context(|| format!("impossible to read the image '{}'", job.source.display()))?;
    tracing::debug!("read in {:.2} s", started.elapsed().as_secs_f64());
    let size = (image.width, image.height);
    let mut pixels = image.pixels;

    // An external mask becomes the alpha channel.
    if let Some(path) = find_mask(settings, job) {
        let mask = read_mask(&path, &settings.colors)
            .with_context(|| format!("impossible to read the mask '{}'", path.display()))?;
        if mask.width * mask.height != size.0 * size.1 {
            tracing::debug!("Invalid image mask size: mask is ignored.");
        } else {
            tracing::debug!("Applying mask.");
            pixels
                .par_iter_mut()
                .zip(&mask.set)
                .for_each(|(pixel, &set)| pixel[3] = if set { 1.0 } else { 0.0 });
        }
    }

    if settings.ev_correction {
        pixels.par_iter_mut().for_each(|pixel| {
            pixel[..3]
                .iter_mut()
                .for_each(|v| *v *= exposure_compensation);
        });
    }

    // The window of the target camera's image that is exported.
    let (origin, window_size, windows) = if settings.full_rod {
        let (x_begin, x_end, y_begin, y_end) = region_of_definition(&job.from, &job.to);
        (
            (x_begin, y_begin),
            ((x_end - x_begin) as usize, (y_end - y_begin) as usize),
            Some(Windows {
                data_origin: (0, 0),
                display_origin: (-x_begin, -y_begin),
                display_size: (job.to.width as usize, job.to.height as usize),
            }),
        )
    } else {
        (
            (0, 0),
            (job.to.width as usize, job.to.height as usize),
            None,
        )
    };

    let mut output = if full_transform_needed(&job.from, &job.to) {
        tracing::info!("Using full complex transform.");
        transform_full(&pixels, size, &job.from, &job.to, origin, window_size)
    } else {
        tracing::info!("Using Simplified undistortion transform.");
        transform_distortion(&pixels, size, &job.from, &job.to, origin, window_size)
    };
    drop(pixels);
    tracing::debug!("transformed at {:.2} s", started.elapsed().as_secs_f64());

    let storage = match settings.storage {
        StorageType::Float => Storage::Float,
        StorageType::Half => Storage::Half,
        StorageType::HalfFinite => {
            output.par_iter_mut().for_each(|pixel| {
                pixel
                    .iter_mut()
                    .for_each(|v| *v = v.clamp(-HALF_MAX, HALF_MAX));
            });
            Storage::Half
        }
        StorageType::Auto => {
            let overflow = output
                .par_iter()
                .any(|pixel| pixel.iter().any(|&v| v > HALF_MAX || v < -HALF_MAX));
            if overflow {
                Storage::Float
            } else {
                Storage::Half
            }
        }
    };

    let mut attributes = exr_attributes(&metadata);
    // These came from the photo as numbers, and stay numbers; a text cannot become one.
    for name in ["ExposureTime", "FNumber", "XResolution"] {
        if let Some(value) = metadata.get(name).and_then(|v| v.parse::<f32>().ok()) {
            attributes.insert(name.to_owned(), Attribute::Float(value));
        }
    }
    attributes.insert("AliceVision:EV".to_owned(), Attribute::Float(ev));
    attributes.insert(
        "AliceVision:EVComp".to_owned(),
        Attribute::Float(exposure_compensation),
    );
    tracing::debug!("converted at {:.2} s", started.elapsed().as_secs_f64());
    let written = write_exr_rgba(
        &job.destination,
        window_size,
        &output,
        storage,
        &attributes,
        windows,
    );
    tracing::debug!("written at {:.2} s", started.elapsed().as_secs_f64());
    written.with_context(|| {
        format!(
            "impossible to write the image '{}' (view {}, {}x{})",
            job.destination.display(),
            job.view,
            window_size.0,
            window_size.1
        )
    })
}

/// The range of views to export, as upstream reads the options: `None` if there is nothing to
/// do.
fn view_range(start: i32, size: i32, count: usize) -> anyhow::Result<Option<(usize, usize)>> {
    if start == -1 {
        return Ok(Some((0, count)));
    }
    ensure!(start >= 0 && size >= 0, "Range is incorrect");
    let size = (size as usize).min(count.saturating_sub(start as usize));
    if size == 0 {
        return Ok(None);
    }
    Ok(Some((start as usize, start as usize + size)))
}

/// Upstream pads the frame number as a signed integer, so an unknown one is -1.
fn zero_padded(value: i32, length: usize) -> String {
    let text = value.to_string();
    if text.len() >= length {
        return text;
    }
    let sign = usize::from(text.starts_with('-'));
    let zeros = "0".repeat(length - text.len());
    format!("{}{zeros}{}", &text[..sign], &text[sign..])
}

fn export(arguments: &ArgMatches) -> anyhow::Result<bool> {
    let input = get(arguments, "input");
    let target = get(arguments, "target");
    let folder = PathBuf::from(get(arguments, "output"));
    let output_scene = get(arguments, "outputSfMData");
    let file_type = get(arguments, "outputFileType");
    let range_start = *arguments
        .get_one::<i32>("rangeStart")
        .expect("has a default");
    let range_size = *arguments
        .get_one::<i32>("rangeSize")
        .expect("has a default");
    let flag = |name| *arguments.get_one::<bool>(name).expect("has a default");
    let naming = match get(arguments, "namingMode") {
        "frameid" => Naming::FrameId,
        "viewid" => Naming::ViewId,
        _ => Naming::Keep,
    };

    if flag("exportFullROD") && file_type != "exr" {
        bail!(
            "Export full RoD (Region Of Definition) is only possible in EXR file format and not \
             in '{file_type}'."
        );
    }
    ensure!(
        file_type == "exr",
        "the output file type '{file_type}' is not ported yet, only exr is"
    );
    fs::create_dir_all(&folder)
        .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;

    let source = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("The input SfMData file '{input}' cannot be read."))?;
    let mut target_scene = av_sfmdata::load(Path::new(target))
        .with_context(|| format!("The target SfMData file '{target}' cannot be read."))?;

    let Some((range_start, range_end)) = view_range(range_start, range_size, source.views.len())?
    else {
        tracing::warn!("Nothing to compute.");
        return Ok(true);
    };

    let name_of = |view: &av_sfmdata::View| -> PathBuf {
        let stem = match naming {
            Naming::FrameId => zero_padded(view.frame.unwrap_or(IndexT::MAX) as i32, 10),
            Naming::ViewId => view.id.to_string(),
            Naming::Keep => Path::new(&view.image.path)
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        folder.join(format!("{stem}.{file_type}"))
    };

    let median = source.median_exposure_setting();
    let median_exposure = ExposureSetting::standard_exposure(&median);

    // Which images to export, and the paths the target scene gets for all.
    let mut jobs = Vec::new();
    for (position, (&id, view)) in source.views.iter().enumerate() {
        let intrinsic_id = view
            .intrinsic
            .with_context(|| format!("view {id} has no intrinsic"))?;
        let from = source
            .intrinsics
            .get(&intrinsic_id)
            .with_context(|| format!("intrinsic {intrinsic_id} is not in the input scene"))?;
        let output_view = target_scene
            .views
            .get_mut(&id)
            .with_context(|| format!("view {id} is not in the target scene"))?;
        // A view whose camera the target does not describe is left alone.
        let Some(to) = target_scene.intrinsics.get(&intrinsic_id) else {
            continue;
        };
        let destination = name_of(view);
        output_view.image.path = destination.to_string_lossy().into_owned();
        if position < range_start || position >= range_end {
            continue;
        }
        jobs.push(Job {
            view: id,
            source: PathBuf::from(&view.image.path),
            destination,
            from: from.clone(),
            to: to.clone(),
            exposure: view.image.exposure_setting().standard_exposure(),
        });
    }

    let settings = Settings {
        ev_correction: flag("evCorrection"),
        full_rod: flag("exportFullROD"),
        masks_folders: arguments
            .get_many::<String>("masksFolders")
            .map(|folders| folders.map(PathBuf::from).collect())
            .unwrap_or_default(),
        mask_extension: get(arguments, "maskExtension").to_owned(),
        storage: *arguments
            .get_one::<StorageType>("storageDataType")
            .expect("has a default"),
        median_exposure,
        colors: ColorConfig::from_environment()?,
    };

    // Images are exported side by side as far as memory allows, but a few are enough: the
    // rows of each are shared out among all threads, and what runs side by side is the part
    // that cannot be, like reading a file and writing one. On 6 images of 12 megapixels, 3 at
    // a time were as fast as 6 and held half the memory.
    let threads = av_cli::threads(arguments, 0);
    let per_image = jobs
        .iter()
        .map(|job| {
            let pixels = u64::from(job.from.width) * u64::from(job.from.height)
                + u64::from(job.to.width) * u64::from(job.to.height);
            pixels * 56
        })
        .max()
        .unwrap_or(1);
    let concurrent = ((av_cli::memory_budget(arguments) / per_image.max(1)) as usize)
        .clamp(1, (threads / 4).max(2));
    tracing::info!("Exporting {} images, {concurrent} at a time.", jobs.len());

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .context("cannot start the threads")?;
    let next = AtomicUsize::new(0);
    let failures = AtomicUsize::new(0);
    pool.scope(|scope| {
        for _ in 0..concurrent {
            scope.spawn(|_| {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(k) else { break };
                    tracing::info!("Process image {}", job.source.display());
                    if let Err(error) = process_image(&settings, job) {
                        tracing::error!("{error:#}");
                        failures.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });

    if range_start == 0 && !output_scene.is_empty() {
        av_sfmdata::save(&target_scene, Path::new(output_scene), Parts::ALL).with_context(
            || format!("the output SfMData file '{output_scene}' cannot be written"),
        )?;
    }
    let failed = failures.load(Ordering::Relaxed);
    if failed > 0 {
        tracing::error!("{failed} images could not be exported.");
    }
    Ok(failed == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use av_camera::{CameraModel, DistortionKind};

    #[test]
    fn numbers_are_padded_after_their_sign() {
        assert_eq!(zero_padded(17, 5), "00017");
        assert_eq!(zero_padded(17, 1), "17");
        assert_eq!(zero_padded(-1, 10), "-000000001");
    }

    #[test]
    fn the_range_is_cut_to_the_views() {
        assert_eq!(view_range(-1, 1, 41).unwrap(), Some((0, 41)));
        assert_eq!(view_range(40, 40, 41).unwrap(), Some((40, 41)));
        assert_eq!(view_range(0, 40, 41).unwrap(), Some((0, 40)));
        assert_eq!(view_range(41, 40, 41).unwrap(), None);
        assert!(view_range(-2, 1, 41).is_err());
    }

    fn camera(distortion: bool) -> Intrinsic {
        let mut camera = Intrinsic::new(
            CameraModel::Pinhole,
            distortion.then_some(DistortionKind::RadialK3),
            None,
            64,
            48,
        );
        camera.scale = av_camera_vector(60.0, 60.0);
        if let Some(d) = &mut camera.distortion {
            d.params = vec![-0.1, 0.0, 0.0];
        }
        camera
    }

    fn av_camera_vector(x: f64, y: f64) -> Vector2<f64> {
        Vector2::new(x, y)
    }

    #[test]
    fn only_a_target_without_distortion_and_otherwise_equal_takes_the_short_way() {
        let source = camera(true);
        let target = camera(false);
        assert!(!full_transform_needed(&source, &target));
        assert!(full_transform_needed(&source, &source));
        let mut other = camera(false);
        other.scale = Vector2::new(61.0, 61.0);
        assert!(full_transform_needed(&source, &other));
    }

    #[test]
    fn both_ways_agree_where_both_apply() {
        let source = camera(true);
        let target = camera(false);
        // A gradient, so that wrong positions show.
        let image: Vec<[f32; 4]> = (0..64 * 48)
            .map(|k| [(k % 64) as f32, (k / 64) as f32, 0.5, 1.0])
            .collect();
        let short = transform_distortion(&image, (64, 48), &source, &target, (0, 0), (64, 48));
        let full = transform_full(&image, (64, 48), &source, &target, (0, 0), (64, 48));
        let worst = short
            .iter()
            .zip(&full)
            .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
            .fold(0.0f32, f32::max);
        // The same positions, up to rounding, apart from where the full way averages.
        assert!(worst < 0.5, "{worst}");
    }

    #[test]
    fn the_region_of_definition_holds_the_corners() {
        let source = camera(true);
        let target = camera(false);
        let (x0, x1, y0, y1) = region_of_definition(&source, &target);
        assert!(
            x0 <= 0 && x1 >= 64 && y0 <= 0 && y1 >= 48,
            "{x0} {x1} {y0} {y1}"
        );
    }
}
