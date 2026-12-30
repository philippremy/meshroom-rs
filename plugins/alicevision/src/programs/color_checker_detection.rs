//! `aliceVision_colorCheckerDetection`: finds color checkers in images and reads their colors.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, ensure};
use av_calibration::color_checker::{ChartKind, Checker, detect, write};
use av_image::{ColorConfig, RgbaImage, is_raw, read_rgba_in, read_spec, write_rgb8};
use av_sfmdata::ImageInfo;
use clap::{Arg, ArgMatches, Command, value_parser};

use super::image_input::{Pattern, find_images, is_scene};

fn command() -> Command {
    Command::new("aliceVision_colorCheckerDetection")
        .about("AliceVision colorCheckerDetection")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("SfMData file, image, folder of images, or a pattern for the names of images in a folder: # stands for a digit, @ for one or more, ? for any character and * for any number of them."),
        )
        .arg(
            Arg::new("outputData")
                .long("outputData")
                .required(true)
                .help("Output path for the color checker data (JSON). Not written if there is no color checker."),
        )
        .next_help_heading("Optional parameters")
        .arg(av_cli::boolean("debug", false).help("Write drawings of what was found next to the data."))
        .arg(av_cli::boolean("processAllImages", true).help("Look at all images, not only those --filter fits."))
        .arg(
            Arg::new("filter")
                .long("filter")
                .default_value("*_macbeth.*")
                .help("Pattern for the paths of the images to look at, as for --input."),
        )
        .arg(
            Arg::new("modelFolder")
                .long("modelFolder")
                .default_value("")
                .help("Folder of a neural network for the detection. Not supported yet."),
        )
        .arg(
            Arg::new("maxCount")
                .long("maxCount")
                .value_parser(value_parser!(u32))
                .default_value("1")
                .help("Maximum color charts count to detect in a single image."),
        )
        .arg(
            Arg::new("ccType")
                .long("ccType")
                .value_parser(|name: &str| name.parse::<ChartKind>())
                .default_value("mcc24")
                .help("Color chart type: mcc24 (classic, 24 patches), sg140 (Digital SG, 140 patches), vinyl18 (DKK, 12 patches and 6 rectangles)."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(process(&matches))
}

struct Job {
    image: ImageInfo,
    /// Empty if there is no scene.
    view: String,
}

struct Settings {
    kind: ChartKind,
    most: usize,
    /// Where to draw what was found.
    drawings: Option<PathBuf>,
    colors: ColorConfig,
}

/// The charts in one image.
fn look(settings: &Settings, job: &Job) -> anyhow::Result<Vec<Checker>> {
    let path = &job.image.path;
    let image = read_rgba_in(Path::new(path), "srgb", &settings.colors)?;
    let size = (image.width, image.height);
    let found = detect(&image.pixels, size, settings.kind, settings.most);
    if found.is_empty() {
        tracing::info!("No color checker in '{path}'");
    }
    let mut checkers = Vec::new();
    for (k, checker) in found.into_iter().enumerate() {
        let number = k + 1;
        tracing::info!("Color checker {number} found in '{path}'");
        let checker = Checker {
            body_serial_number: job.image.body_serial_number().to_owned(),
            lens_serial_number: job.image.lens_serial_number().to_owned(),
            image: path.clone(),
            view: job.view.clone(),
            ..checker
        };
        if let Some(folder) = &settings.drawings {
            // Images of other folders may have the same name.
            let stem = Path::new(path).file_stem().unwrap_or_default();
            let mut name = stem.to_os_string();
            if !job.view.is_empty() {
                name.push(format!("_{}", job.view));
            }
            name.push(format!("_{number}"));
            draw(&folder.join(name), &image, &checker)?;
        }
        checkers.push(checker);
    }
    Ok(checkers)
}

/// Writes the outlines as `.svg`, and the image with them as `.jpg`.
fn draw(path: &Path, image: &RgbaImage, checker: &Checker) -> anyhow::Result<()> {
    let with = |extension: &str| {
        let mut path = path.as_os_str().to_os_string();
        path.push(extension);
        PathBuf::from(path)
    };
    let (width, height) = (image.width, image.height);
    let outlines = checker.outlines();
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
         fill=\"none\" stroke=\"red\" stroke-width=\"2\">\n"
    );
    for outline in &outlines {
        let points = outline.map(|[x, y]| format!("{x:.2},{y:.2}")).join(" ");
        svg.push_str(&format!("<polygon points=\"{points}\"/>\n"));
    }
    svg.push_str("</svg>\n");
    let file = with(".svg");
    fs::write(&file, svg).with_context(|| format!("cannot write '{}'", file.display()))?;

    let mut values: Vec<f32> = (image.pixels.iter())
        .flat_map(|&[r, g, b, _]| [r, g, b])
        .collect();
    let half = (width.max(height) / 1500).max(1) as i64;
    let mut dot = |x: f64, y: f64| {
        let (x, y) = (x.round() as i64, y.round() as i64);
        for y in (y - half).max(0)..(y + half + 1).min(height as i64) {
            for x in (x - half).max(0)..(x + half + 1).min(width as i64) {
                let at = 3 * (y as usize * width + x as usize);
                values[at..at + 3].copy_from_slice(&[1.0, 0.0, 0.0]);
            }
        }
    };
    for outline in &outlines {
        for (k, &[x, y]) in outline.iter().enumerate() {
            let [to_x, to_y] = outline[(k + 1) % 4];
            let steps = (to_x - x).abs().max((to_y - y).abs()).ceil().max(1.0);
            for step in 0..=steps as usize {
                let part = step as f64 / steps;
                dot(x + (to_x - x) * part, y + (to_y - y) * part);
            }
        }
    }
    write_rgb8(&with(".jpg"), (width, height), &values)?;
    Ok(())
}

/// The images to look at, in order.
fn jobs(arguments: &ArgMatches) -> anyhow::Result<Vec<Job>> {
    let text = |name| arguments.get_one::<String>(name).expect("has a value");
    let input = text("input");
    let mut jobs: Vec<Job> = if is_scene(Path::new(input)) {
        let scene = av_sfmdata::load(Path::new(input))
            .with_context(|| format!("The input SfMData file '{input}' cannot be read."))?;
        (scene.views.into_iter())
            .map(|(id, view)| Job {
                image: view.image,
                view: id.to_string(),
            })
            .collect()
    } else {
        let read = |path: PathBuf| -> anyhow::Result<Job> {
            let spec = read_spec(&path)?;
            let image = ImageInfo {
                path: path.to_string_lossy().into_owned(),
                width: spec.width,
                height: spec.height,
                metadata: spec.metadata,
            };
            let view = String::new();
            Ok(Job { image, view })
        };
        (find_images(input)?.into_iter())
            .map(read)
            .collect::<anyhow::Result<_>>()?
    };
    let all: bool = *arguments.get_one("processAllImages").expect("has a value");
    if !all {
        let filter = Pattern::new(text("filter"))?;
        jobs.retain(|job| filter.fits(Path::new(&job.image.path)));
        if jobs.is_empty() {
            tracing::warn!("No image fits the filter '{}'", text("filter"));
        }
    }
    Ok(jobs)
}

fn process(arguments: &ArgMatches) -> anyhow::Result<()> {
    let output = Path::new(arguments.get_one::<String>("outputData").expect("required"));
    let folder = match output.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    let model = arguments.get_one::<String>("modelFolder").expect("has one");
    if !model.is_empty() && Path::new(model).join("frozen_inference_graph.pb").is_file() {
        tracing::warn!(
            "The neural network in '{model}' is not used, that is not supported yet: the color \
             checkers are looked for without."
        );
    }

    let [reading, searching] =
        av_cli::progress().steps([("List the images", 1.0), ("Find the color checkers", 30.0)]);
    reading.start();
    let jobs = jobs(arguments)?;
    if jobs.iter().any(|j| is_raw(Path::new(&j.image.path))) {
        tracing::info!("RAW images are read with the camera's white balance.");
    }
    let debug: bool = *arguments.get_one("debug").expect("has a value");
    let settings = Settings {
        kind: *arguments.get_one("ccType").expect("has a value"),
        most: *arguments.get_one::<u32>("maxCount").expect("has a value") as usize,
        drawings: debug.then(|| folder.to_owned()),
        colors: ColorConfig::from_environment()?,
    };
    fs::create_dir_all(folder)
        .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;

    let threads = av_cli::threads(arguments, 0);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .context("cannot start the threads")?;
    let pixels = |job: &Job| job.image.width * job.image.height;
    // The image, the smaller copies of it and one mask for each thread.
    let per_image = jobs.iter().map(pixels).max().unwrap_or(1).max(1) * 60;
    let concurrent =
        ((av_cli::memory_budget(arguments) / per_image) as usize).clamp(1, (threads / 4).max(2));
    reading.then(&searching);
    searching.set_total(jobs.len() as u64);
    let next = AtomicUsize::new(0);
    let failures = AtomicUsize::new(0);
    let found = Mutex::new(vec![Vec::new(); jobs.len()]);
    pool.scope(|scope| {
        for _ in 0..concurrent {
            scope.spawn(|_| {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(k) else { break };
                    tracing::info!("{}/{}: '{}'", k + 1, jobs.len(), job.image.path);
                    match look(&settings, job) {
                        Ok(checkers) => {
                            found.lock().unwrap_or_else(|e| e.into_inner())[k] = checkers;
                        }
                        Err(error) => {
                            tracing::error!("{error:#}");
                            failures.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    searching.add(1);
                }
            });
        }
    });
    let failed = failures.load(Ordering::Relaxed);
    ensure!(failed == 0, "{failed} images could not be looked at.");

    let found = found
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .concat();
    if found.is_empty() {
        tracing::warn!("Could not find any color checker in the images.");
        // The data of an earlier run would be taken for that of this one.
        if output.is_file() {
            fs::remove_file(output)
                .with_context(|| format!("cannot remove the old '{}'", output.display()))?;
        }
        return Ok(());
    }
    tracing::info!("Found {} color checkers", found.len());
    write(output, &found)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_read_as_meshroom_writes_them() {
        command().debug_assert();
        let base = ["x", "--input", "a.sfm", "--outputData", "b/c.json"];
        let more = ["--ccType", "Vinyl18", "--processAllImages", "False"];
        let arguments = command().get_matches_from(base.iter().chain(&more));
        assert_eq!(arguments.get_one("ccType"), Some(&ChartKind::Vinyl));
        assert_eq!(arguments.get_one("processAllImages"), Some(&false));
        let wrong = base.iter().chain(&["--ccType", "mcc25"]);
        assert!(command().try_get_matches_from(wrong).is_err());
    }
}
