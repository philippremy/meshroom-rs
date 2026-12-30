//! `aliceVision_colorCheckerCorrection`: corrects the colors of images by the color checkers
//! that were found in some of them.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, anyhow, bail, ensure};
use av_calibration::color_checker::{Checker, Correction, Method, correction, read};
use av_core::IndexT;
use av_image::{
    Channels, ColorConfig, Output, Packing, is_heif, is_raw, read_rgba_in, read_spec, write_image,
};
use av_sfmdata::{Parts, SfmData};
use clap::{Arg, ArgMatches, Command};
use rayon::prelude::*;

use super::image_input::{find_images, is_scene};
use super::storage::{BEST_JPEG, EXTENSIONS, StorageType, header};

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name).default_value("");
    Command::new("aliceVision_colorCheckerCorrection")
        .about("AliceVision colorCheckerCorrection")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("SfMData file, image, folder of images, or a pattern for the names of images in a folder: # stands for a digit, @ for one or more, ? for any character and * for any number of them."),
        )
        .arg(text("inputData").help("Position and colorimetric data extracted from detected color checkers in the images. Without, the images stay as they are."))
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output folder. The scene with the new images is written there, too, under the name of the input."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("storageDataType")
                .long("storageDataType")
                .value_parser(StorageType::parse)
                .default_value("float")
                .help("Storage data type of EXR files: float, half, halfFinite, auto."),
        )
        .arg(
            text("extension")
                .value_parser(|text: &str| {
                    let name = text.trim_start_matches('.').to_ascii_lowercase();
                    if name.is_empty() || EXTENSIONS.contains(&name.as_str()) {
                        Ok(name)
                    } else {
                        Err(format!("expected one of {}", EXTENSIONS.join(", ")))
                    }
                })
                .help("Output image extension (like exr, or empty to keep the original source file format; RAW images become exr then)."),
        )
        .arg(
            Arg::new("correctionMethod")
                .long("correctionMethod")
                .value_parser(["luminance", "whiteBalance", "full", "bypass"])
                .ignore_case(true)
                .default_value("luminance")
                .help("Correction method: luminance (one gain, by the patch of middle gray), whiteBalance (one for each channel), full (a matrix, by all patches), bypass (none)."),
        )
        .arg(av_cli::boolean("useBestColorCheckerOnly", true).help("Use only the color chart with the best orientation and size to compute the color correction model, not all, weighted by these."))
        .arg(av_cli::boolean("keepImageName", true).help("Keep the image names, instead of naming images by their view."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(process(&matches))
}

/// What the charts in the file say. `None` if there are none.
fn find_correction(
    path: &Path,
    method: Method,
    best_only: bool,
) -> anyhow::Result<Option<Correction>> {
    let checkers = read(path)?;
    let mut weighted: Vec<(&Checker, f64)> = Vec::new();
    for checker in &checkers {
        let spec = read_spec(Path::new(&checker.image)).with_context(|| {
            format!("cannot read '{}', which has a color checker", checker.image)
        })?;
        weighted.push((checker, checker.weight((spec.width, spec.height))));
    }
    if best_only {
        let best = weighted.into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
        weighted = best.into_iter().collect();
    }
    if weighted.is_empty() {
        return Ok(None);
    }
    for (checker, _) in &weighted {
        tracing::info!("Use the color checker found in '{}'", checker.image);
    }
    let correction = correction(&weighted, method).map_err(|reason| {
        anyhow!(
            "cannot use the color checkers in '{}': {reason}",
            path.display()
        )
    })?;
    let rows = [0, 1, 2].map(|c| {
        let row = correction.matrix.column(c);
        format!("{:.4} {:.4} {:.4}", row[0], row[1], row[2])
    });
    tracing::info!("Correction of linear colors: {}", rows.join(" | "));
    Ok(Some(correction))
}

struct Job {
    /// `None` if there is no scene.
    view: Option<IndexT>,
    source: PathBuf,
    destination: PathBuf,
}

/// Where each image is to be written. None may be lost.
fn jobs(
    sources: Vec<(Option<IndexT>, PathBuf)>,
    folder: &Path,
    extension: &str,
    keep_name: bool,
) -> anyhow::Result<Vec<Job>> {
    let mut taken: HashMap<PathBuf, PathBuf> = HashMap::new();
    let mut jobs = Vec::new();
    for (view, source) in sources {
        let extension = if !extension.is_empty() {
            extension.to_owned()
        } else if is_raw(&source) || is_heif(&source) {
            "exr".to_owned()
        } else {
            let own = source.extension().unwrap_or_default().to_string_lossy();
            ensure!(
                EXTENSIONS.contains(&own.to_ascii_lowercase().as_str()),
                "'{}' cannot be written in its own format: choose one with --extension ({})",
                source.display(),
                EXTENSIONS.join(", ")
            );
            own.into_owned()
        };
        let mut name = match view {
            Some(view) if !keep_name => view.to_string().into(),
            _ => source.file_stem().unwrap_or_default().to_os_string(),
        };
        name.push(".");
        name.push(extension);
        let destination = folder.join(name);
        ensure!(
            !same_file(&source, &destination),
            "'{}' would be overwritten: choose another output folder",
            source.display()
        );
        if let Some(other) = taken.insert(destination.clone(), source.clone()) {
            bail!(
                "'{}' and '{}' would both be written to '{}'{}",
                other.display(),
                source.display(),
                destination.display(),
                if view.is_some() {
                    ": use --keepImageName 0"
                } else {
                    ""
                }
            );
        }
        jobs.push(Job {
            view,
            source,
            destination,
        });
    }
    Ok(jobs)
}

fn same_file(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| fs::canonicalize(path).ok();
    a == b || real(a).is_some_and(|a| Some(a) == real(b))
}

fn correct(
    job: &Job,
    correction: &Correction,
    storage: StorageType,
    colors: &ColorConfig,
) -> anyhow::Result<()> {
    let mut image = read_rgba_in(&job.source, "linear", colors)?;
    (image.pixels.par_iter_mut()).for_each(|p| *p = correction.apply(*p));
    let metadata: BTreeMap<String, String> = read_spec(&job.source)?.metadata;
    let (attributes, pixel_aspect_ratio) = header(metadata);
    let output = Output {
        channels: Channels::Rgba,
        from: "linear",
        to: None,
        packing: Packing::Zips,
        attributes,
        pixel_aspect_ratio,
        jpeg_quality: BEST_JPEG,
    };
    let storage = |values: &mut [f32]| storage.prepare(values);
    write_image(&job.destination, image, output, storage, colors)?;
    Ok(())
}

fn process(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name: &str| {
        arguments
            .get_one::<String>(name)
            .expect("has a value")
            .as_str()
    };
    let flag = |name: &str| *arguments.get_one::<bool>(name).expect("has a value");
    let input = Path::new(text("input"));
    let folder = Path::new(text("output"));
    let data = Path::new(text("inputData"));

    let [reading, correcting, writing] = av_cli::progress().steps([
        ("Read the color checkers", 1.0),
        ("Correct the images", 30.0),
        ("Write the scene", 1.0),
    ]);
    reading.start();
    let mut scene: Option<SfmData> = if is_scene(input) {
        let scene = av_sfmdata::load(input);
        Some(scene.with_context(|| {
            format!(
                "The input SfMData file '{}' cannot be read.",
                input.display()
            )
        })?)
    } else {
        None
    };
    let scene_output = folder.join(input.file_name().unwrap_or_default());
    ensure!(
        scene.is_none() || !same_file(input, &scene_output),
        "'{}' would be overwritten: choose another output folder",
        input.display()
    );
    let correction = match text("correctionMethod").parse::<Method>() {
        Err(()) => None,
        Ok(method) => {
            let found = if data.is_file() {
                find_correction(data, method, flag("useBestColorCheckerOnly"))?
            } else {
                None
            };
            if found.is_none() {
                tracing::warn!(
                    "There is no color checker to correct the images by, so they stay as they are."
                );
            }
            found
        }
    };
    let jobs = match (&correction, &scene) {
        (None, _) => Vec::new(),
        (Some(_), scene) => {
            let sources = match scene {
                Some(scene) => (scene.views.iter())
                    .map(|(&id, view)| (Some(id), PathBuf::from(&view.image.path)))
                    .collect(),
                None => (find_images(text("input"))?.into_iter())
                    .map(|path| (None, path))
                    .collect(),
            };
            jobs(sources, folder, text("extension"), flag("keepImageName"))?
        }
    };
    if jobs.iter().any(|j| is_raw(&j.source)) {
        tracing::info!("RAW images are read with the camera's white balance.");
    }
    fs::create_dir_all(folder)
        .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;
    let storage: StorageType = *arguments.get_one("storageDataType").expect("has a value");
    let colors = ColorConfig::from_environment()?;
    let threads = av_cli::threads(arguments, 0);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .context("cannot start the threads")?;

    // The size of each, too, for the scene.
    let sizes: Vec<(u64, u64)> = pool.install(|| {
        (jobs.par_iter())
            .map(|job| {
                let spec = read_spec(&job.source)
                    .with_context(|| format!("cannot read '{}'", job.source.display()))?;
                Ok((spec.width, spec.height))
            })
            .collect::<anyhow::Result<_>>()
    })?;
    let per_image = sizes.iter().map(|(w, h)| w * h).max().unwrap_or(1).max(1) * 50;
    let concurrent =
        ((av_cli::memory_budget(arguments) / per_image) as usize).clamp(1, (threads / 4).max(2));
    reading.then(&correcting);
    correcting.set_total(jobs.len() as u64);
    let next = AtomicUsize::new(0);
    let failures = AtomicUsize::new(0);
    if let Some(correction) = &correction {
        pool.scope(|scope| {
            for _ in 0..concurrent {
                scope.spawn(|_| {
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs.get(k) else { break };
                        let source = job.source.display();
                        tracing::info!("{}/{}: '{source}'", k + 1, jobs.len());
                        if let Err(error) = correct(job, correction, storage, &colors) {
                            tracing::error!("cannot correct '{source}': {error:#}");
                            failures.fetch_add(1, Ordering::Relaxed);
                        }
                        correcting.add(1);
                    }
                });
            }
        });
    }
    let failed = failures.load(Ordering::Relaxed);
    ensure!(failed == 0, "{failed} images could not be corrected.");

    correcting.then(&writing);
    if let Some(scene) = &mut scene {
        for (job, (width, height)) in jobs.iter().zip(sizes) {
            let view = job.view.and_then(|id| scene.views.get_mut(&id));
            let image = &mut view.expect("is one of its views").image;
            image.path = job.destination.to_string_lossy().into_owned();
            (image.width, image.height) = (width, height);
        }
        av_sfmdata::save(scene, &scene_output, Parts::ALL).with_context(|| {
            let output = scene_output.display();
            format!("The output SfMData file '{output}' cannot be written.")
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_image_is_lost() {
        command().debug_assert();
        let two = |a: &str, b: &str| vec![(Some(1), a.into()), (Some(2), b.into())];
        let folder = Path::new("/out");
        let of = |sources, extension, keep| jobs(sources, folder, extension, keep);
        assert!(of(two("/a/x.jpg", "/b/x.jpg"), "exr", true).is_err());
        let found = of(two("/a/x.jpg", "/b/x.JPG"), "", false).unwrap();
        assert_eq!(found[1].destination, folder.join("2.JPG"));
        assert!(of(two("/out/x.exr", "/b/y.exr"), "exr", true).is_err());
        assert!(of(two("/a/x.webp", "/b/y.exr"), "", true).is_err());
    }
}
