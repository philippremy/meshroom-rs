//! `aliceVision_checkerboardDetection`: finds the checkerboards in images, to calibrate a lens.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, bail, ensure};
use av_calibration::checkerboard::{Checkerboards, Settings};
use av_image::{ColorConfig, RgbImage, read_rgb, write_rgb8};
use av_sfmdata::View;
use clap::{Arg, ArgMatches, Command, value_parser};
use rayon::prelude::*;

fn command() -> Command {
    let text = |name: &'static str, short: char| {
        Arg::new(name)
            .long(name)
            .short(short)
            .required(true)
            .value_parser(value_parser!(String))
    };
    let integer = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_parser(value_parser!(i64))
            .allow_negative_numbers(true)
            .default_value(default)
    };
    Command::new("aliceVision_checkerboardDetection")
        .about("AliceVision checkerboardDetection")
        .next_help_heading("Required parameters")
        .arg(text("input", 'i').help("SfMData file."))
        .arg(text("output", 'o').help("Folder for a file of checkerboards per image."))
        .next_help_heading("Optional parameters")
        .arg(integer("rangeStart", "-1").help("First image to look in. -1: all."))
        .arg(integer("rangeSize", "1").help("How many images to look in."))
        .arg(
            av_cli::boolean("exportDebugImages", false)
                .help("Write the images with what was found drawn on them."),
        )
        .arg(av_cli::boolean("doubleSize", false).help("Look in images of twice the size."))
        .arg(
            av_cli::boolean("ignorePixelAspectRatio", false)
                .help("Take the pixels for square, whatever the metadata says."),
        )
        .arg(
            av_cli::boolean("useAllSeeds", true)
                .help("Grow a board from every corner, not only from those in no board yet."),
        )
        .arg(integer("minConsensus", "5").help("Corners nested boards must share to be joined."))
        .arg(integer("maxLevels", "2").help("Sizes of the image to look for corners in."))
        .arg(
            integer("cornerPeakRadius", "7")
                .help("In pixels, how far around it a corner must be the clearest one."),
        )
        .arg(
            av_cli::boolean("useNestedGrids", false)
                .help("The images show nested calibration grids, around their middle."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(detect(&matches))
}

struct Job<'a> {
    folder: &'a Path,
    colors: ColorConfig,
    settings: Settings,
    ignore_aspect: bool,
    draw: bool,
}

impl Job<'_> {
    fn process(&self, view: &View) -> anyhow::Result<()> {
        let mut image = read_rgb(Path::new(&view.image.path), &self.colors)?;
        let aspect = (view.image.pixel_aspect_ratio())
            .filter(|_| !self.ignore_aspect)
            .unwrap_or(1.0);
        let found = Checkerboards::detect(&image, aspect, &self.settings);
        let corners: usize = found.boards.iter().map(|b| b.corners().count()).sum();
        tracing::info!(
            "'{}': {} checkerboards with {corners} corners",
            view.image.path,
            found.boards.len()
        );
        found.write(&(self.folder).join(format!("checkers_{}.json", view.id)))?;
        if self.draw {
            found.draw(&mut image, self.settings.nested);
            let RgbImage {
                width,
                height,
                pixels,
            } = image;
            let values: Vec<f32> = (pixels.as_flattened().iter())
                .map(|&v| f32::from(v) / 255.0)
                .collect();
            let path = self.folder.join(format!("{}.png", view.id));
            write_rgb8(&path, (width, height), &values)?;
        }
        Ok(())
    }
}

fn detect(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    let integer = |name| *arguments.get_one::<i64>(name).expect("has a default");
    let flag = |name| *arguments.get_one::<bool>(name).expect("has a default");
    let size = |name| usize::try_from(integer(name)).with_context(|| format!("--{name}"));
    let settings = Settings {
        levels: size("maxLevels")?,
        consensus: size("minConsensus")?,
        peak_radius: size("cornerPeakRadius")?,
        nested: flag("useNestedGrids"),
        all_seeds: flag("useAllSeeds"),
        double_size: flag("doubleSize"),
    };
    ensure!(
        settings.peak_radius > 0,
        "--cornerPeakRadius must be at least 1"
    );
    let folder = Path::new(text("output"));

    let [reading, searching] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Find the checkerboards", 30.0)]);
    reading.start();
    let input = text("input");
    let sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    let mut views: Vec<&View> = sfm.views.values().collect();
    views.sort_by(|a, b| a.image.path.cmp(&b.image.path));
    let count = views.len();
    let start = integer("rangeStart");
    let range = if start == -1 {
        0..count
    } else {
        let size = integer("rangeSize");
        ensure!(
            start >= 0 && size >= 0 && start as usize <= count,
            "the range is not one of the {count} images"
        );
        start as usize..(start as usize + size as usize).min(count)
    };
    let views = &views[range];
    std::fs::create_dir_all(folder)
        .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;
    let threads = av_cli::threads(arguments, 0);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()
        .context("cannot start the threads")?;
    let job = Job {
        folder,
        colors: ColorConfig::from_environment()?,
        settings,
        ignore_aspect: flag("ignorePixelAspectRatio"),
        draw: flag("exportDebugImages"),
    };

    reading.then(&searching);
    searching.set_total(views.len() as u64);
    // The image as values, its derivatives and the smaller copies.
    let per_image = (views.iter())
        .map(|view| view.image.width * view.image.height * 60)
        .max()
        .unwrap_or(1);
    let at_once = ((av_cli::memory_budget(arguments) / per_image.max(1)) as usize)
        .clamp(1, (threads / 4).max(2));
    let failures = AtomicUsize::new(0);
    for views in views.chunks(at_once) {
        views.par_iter().for_each(|view| {
            if let Err(error) = job.process(view) {
                tracing::error!("{error:#}");
                failures.fetch_add(1, Ordering::Relaxed);
            }
            searching.add(1);
        });
    }
    let failed = failures.load(Ordering::Relaxed);
    if failed > 0 {
        bail!("{failed} images could not be looked at");
    }
    Ok(())
}
