//! `aliceVision_featureExtraction`: finds the features of every view and describes them.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, bail, ensure};
use av_features::DescriberType;
use av_features::sift::{ContrastFiltering, Describer, Level, Options};
use av_image::ColorConfig;
use av_ingest::features::{Masks, Settings, plan, run as extract};
use av_sfmdata::View;
use clap::{Arg, ArgMatches, Command, value_parser};

fn command() -> Command {
    let text = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name(name)
            .default_value(default)
    };
    let path = |name: &'static str| {
        Arg::new(name)
            .long(name)
            .value_parser(value_parser!(PathBuf))
    };
    let number = |name: &'static str, default: &'static str| {
        text(name, default).value_parser(value_parser!(i64))
    };
    let count = |name: &'static str| text(name, "0").value_parser(value_parser!(usize));
    Command::new("aliceVision_featureExtraction")
        .about("AliceVision featureExtraction")
        .next_help_heading("Required parameters")
        .arg(
            path("input")
                .short('i')
                .required(true)
                .help("SfMData file."),
        )
        .arg(
            path("output")
                .short('o')
                .required(true)
                .help("Output folder for the features and descriptors."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            text("describerTypes", "sift")
                .short('d')
                .help("Comma separated describer types: sift, sift_float, sift_upright, dspsift."),
        )
        .arg(
            text("describerPreset", "normal")
                .short('p')
                .value_parser(value_parser!(Level))
                .help("Number of features: low, medium, normal, high or ultra."),
        )
        .arg(
            text("describerQuality", "normal")
                .value_parser(value_parser!(Level))
                .help("Care taken: low, medium, normal, high or ultra."),
        )
        .arg(av_cli::boolean("gridFiltering", true).help("Spread the features over the image."))
        .arg(count("maxNbFeatures").help("Number of features to keep. 0 uses the preset's."))
        .arg(
            text("contrastFiltering", "Static")
                .value_parser(value_parser!(ContrastFiltering))
                .help(
                    "How features are chosen: Static, AdaptiveToMedianVariance, NoFiltering, \
                     GridSortOctaves, GridSort, GridSortScaleSteps, GridSortOctaveSteps or \
                     NonExtremaFiltering.",
                ),
        )
        .arg(
            text("relativePeakThreshold", "0.02")
                .value_parser(value_parser!(f32))
                .help("Threshold relative to the contrast, for AdaptiveToMedianVariance."),
        )
        .arg(text("workingColorSpace", "sRGB").help("Color space to work in. Only sRGB so far."))
        .arg(
            av_cli::boolean("forceCpuExtraction", true)
                .help("Accepted for compatibility: extraction is always on the CPU."),
        )
        // Meshroom passes an empty value for no folder, which clap's path parser refuses.
        .arg(text("masksFolder", "").help("Folder with a mask per image."))
        .arg(text("maskExtension", "png").help("File extension of the masks."))
        .arg(av_cli::boolean("maskInvert", false).help("Invert the masks."))
        .arg(number("rangeStart", "-1").help("Index of the first view to process, or -1 for all."))
        .arg(number("rangeSize", "1").help("Number of views to process from rangeStart."))
        .arg(count("maxThreads").help("Number of threads to use. 0 uses all cores."))
        .arg(count("parallelImages").help(
            "Number of images to process at once, whatever memory they need. 0 chooses as \
             many as fit in the memory budget.",
        ))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match extraction(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> anyhow::Result<T> {
    matches
        .get_one::<T>(name)
        .cloned()
        .with_context(|| format!("missing {name}"))
}

fn describers(matches: &ArgMatches) -> anyhow::Result<Vec<Describer>> {
    let options = Options {
        preset: get(matches, "describerPreset")?,
        quality: get(matches, "describerQuality")?,
        contrast: get(matches, "contrastFiltering")?,
        grid_filtering: get(matches, "gridFiltering")?,
        max_features: get(matches, "maxNbFeatures")?,
        relative_peak_threshold: get(matches, "relativePeakThreshold")?,
    };
    let names: String = get(matches, "describerTypes")?;
    ensure!(!names.is_empty(), "--describerTypes is empty");
    let mut kinds = Vec::new();
    for name in names.split(',') {
        let kind: DescriberType = name.parse()?;
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
        .into_iter()
        .map(|kind| {
            Describer::new(kind, &options)
                .with_context(|| format!("the describer type '{kind}' is not ported yet"))
        })
        .collect()
}

fn extraction(matches: &ArgMatches) -> anyhow::Result<()> {
    let input: PathBuf = get(matches, "input")?;
    let output: PathBuf = get(matches, "output")?;
    ensure!(!output.as_os_str().is_empty(), "invalid output folder");
    let space: String = get(matches, "workingColorSpace")?;
    if !space.eq_ignore_ascii_case("srgb") {
        bail!("the working color space '{space}' is not supported yet, only sRGB");
    }
    let describers = describers(matches)?;
    let folder = PathBuf::from(get::<String>(matches, "masksFolder")?);
    let masks = if folder.as_os_str().is_empty() || !folder.exists() {
        None
    } else {
        Some(Masks {
            folder,
            extension: get(matches, "maskExtension")?,
            invert: get(matches, "maskInvert")?,
        })
    };

    // Reading the scene is quick; each view is read, described and written.
    let [reading, extracting] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Extract features", 20.0)]);
    reading.start();
    fs::create_dir_all(&output).with_context(|| format!("cannot create '{}'", output.display()))?;
    let data =
        av_sfmdata::load(&input).with_context(|| format!("cannot read '{}'", input.display()))?;
    let mut views: Vec<&View> = data.views.values().collect();
    let start: i64 = get(matches, "rangeStart")?;
    if start != -1 {
        let size: i64 = get(matches, "rangeSize")?;
        ensure!(start >= 0 && size >= 0, "invalid range");
        let size = size.min(views.len() as i64 - start);
        if size <= 0 {
            tracing::warn!("Nothing to compute.");
            return Ok(());
        }
        views = views[start as usize..][..size as usize].to_vec();
    }

    let settings = Settings {
        describers,
        output,
        masks,
    };
    let jobs = plan(&views, &settings);
    if jobs.is_empty() {
        return Ok(());
    }
    let threads = av_cli::threads(matches, get(matches, "maxThreads")?);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()
        .context("cannot start the threads")?;

    let largest = jobs
        .iter()
        .map(|job| job.memory_needed())
        .max()
        .unwrap_or(0);
    let images = match get::<usize>(matches, "parallelImages")? {
        0 => {
            let budget = av_cli::memory_budget(matches);
            let fitting = budget.checked_div(largest).unwrap_or(u64::MAX);
            if fitting == 0 {
                tracing::warn!(
                    "An image needs about {} MB, more than the {} MB to plan with",
                    largest >> 20,
                    budget >> 20
                );
            }
            usize::try_from(fitting.max(1))
                .unwrap_or(usize::MAX)
                .min(threads)
        }
        chosen => chosen,
    }
    .min(jobs.len());
    tracing::info!(
        "Extracting from {} views, {images} at a time with {threads} threads; an image needs \
         up to about {} MB",
        jobs.len(),
        largest >> 20
    );
    let colors = ColorConfig::from_environment()?;
    reading.finish();
    extracting.start();
    extract(&data, &jobs, &settings, &colors, images, &extracting)?;
    extracting.finish();
    Ok(())
}
