//! `imageSegmentationSam3`: masks of what a text names, for a scene's images. The program of
//! mrSegmentation's node `ImageSegmentationSam3`.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::sam3::{MASK_SIDE, Prompt, Sam3};
use crate::{masks, picture};
use anyhow::{Context, Result, ensure};
use av_image::{Attribute, ColorConfig, Storage, write_exr_channel, write_png_gray, write_rgb8};
use av_sfmdata::View;
use clap::{Arg, ArgMatches, Command, value_parser};

/// What the masks say they were made with.
const VERSION: &str = "sam3";

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name);
    Command::new("imageSegmentationSam3")
        .about("Generates masks from a text prompt with SAM 3")
        .arg(
            text("input")
                .short('i')
                .required(true)
                .help("SfMData file."),
        )
        .arg(
            text("output")
                .short('o')
                .required(true)
                .help("Output folder for the masks."),
        )
        .arg(
            text("segmentationModelPath")
                .help("The folder of the model's files, as Meshroom downloads it."),
        )
        .arg(
            text("prompt")
                .default_value("person\nchild\npeople")
                .help("What to find, one concept per line."),
        )
        .arg(
            text("confidenceThreshold")
                .value_parser(value_parser!(f32))
                .default_value("0.5")
                .help("Minimum detection score for a mask to be kept."),
        )
        .arg(av_cli::boolean("enableBonding", true).help("Close gaps where instances touch."))
        .arg(
            text("bondingKernelSize")
                .value_parser(value_parser!(u8).range(1..))
                .default_value("11")
                .help("How large a gap that closes, in pixels."),
        )
        .arg(av_cli::boolean("maskInvert", false).help("Mask everything else instead."))
        .arg(
            av_cli::boolean("keepFilename", true)
                .help("Name the masks as the images, not by the views' identifiers."),
        )
        .arg(
            text("extensionOut")
                .value_parser(["exr", "png", "jpg"])
                .default_value("exr")
                .help("The masks' file type."),
        )
        .arg(
            text("rangeStart")
                .value_parser(value_parser!(i64))
                .default_value("-1")
                .help("The first image to segment; -1 for all."),
        )
        .arg(
            text("rangeSize")
                .value_parser(value_parser!(u32))
                .default_value("1")
                .help("How many images to segment."),
        )
}

/// Runs the program with these arguments, those after its name.
pub fn run(arguments: Vec<OsString>) -> ExitCode {
    run_with(command(), segment, arguments)
}

/// Runs a program that has this command line.
pub(crate) fn run_with(
    command: Command,
    program: fn(&ArgMatches) -> Result<()>,
    arguments: Vec<OsString>,
) -> ExitCode {
    let matches = match av_cli::parse(command, arguments) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    let result = program(&matches);
    if let Err(error) = &result {
        tracing::error!("{error:#}");
    }
    // The statistics file's last sample, and what is left to send.
    av_telemetry::finish();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// How the masks' files are called.
pub(crate) struct Names {
    folder: PathBuf,
    /// As the images, and not by the views' numbers.
    keep: bool,
    extension: String,
}

impl Names {
    pub fn new(arguments: &ArgMatches) -> Self {
        let text = |name| arguments.get_one::<String>(name).expect("has a value");
        Self {
            folder: text("output").into(),
            keep: *arguments.get_one("keepFilename").expect("has a default"),
            extension: text("extensionOut").clone(),
        }
    }

    fn name(&self, view: &View) -> String {
        if self.keep {
            let stem = Path::new(&view.image.path).file_stem().unwrap_or_default();
            stem.to_string_lossy().into_owned()
        } else {
            view.id.to_string()
        }
    }

    pub fn mask(&self, view: &View) -> PathBuf {
        let name = format!("{}.{}", self.name(view), self.extension);
        self.folder.join(name)
    }

    /// The mask with a color for each thing.
    pub fn colors(&self, view: &View) -> PathBuf {
        let name = format!("colorMask_{}.png", self.name(view));
        self.folder.join(name)
    }

    /// Fails if views would replace each other's masks.
    pub fn check<'a>(&self, views: impl Iterator<Item = &'a View>) -> Result<()> {
        let mut names = HashSet::new();
        let twice: Vec<_> = (views.map(|view| self.mask(view)))
            .filter(|path| !names.insert(path.clone()))
            .collect();
        ensure!(
            twice.is_empty(),
            "{} images have the same name as another, so their masks would replace each other, \
             such as '{}': turn off keepFilename",
            twice.len(),
            twice[0].display()
        );
        Ok(())
    }
}

struct Settings<'a> {
    prompts: Vec<(&'a str, Prompt)>,
    threshold: f32,
    /// The size of the kernel; 0 for none.
    bonding: usize,
    invert: bool,
}

fn segment(arguments: &ArgMatches) -> Result<()> {
    let text = |name| {
        arguments
            .get_one::<String>(name)
            .expect("has a value")
            .as_str()
    };
    let flag = |name| *arguments.get_one::<bool>(name).expect("has a default");
    let folder = Path::new(text("output"));
    let input = text("input");
    let scene = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;
    let start = *arguments
        .get_one::<i64>("rangeStart")
        .expect("has a default");
    let size = *arguments
        .get_one::<u32>("rangeSize")
        .expect("has a default") as usize;
    let (skip, take) = match usize::try_from(start) {
        Ok(start) => (start, size),
        Err(_) => (0, usize::MAX),
    };
    fs::create_dir_all(folder)
        .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;

    let names = Names::new(arguments);
    names.check(scene.views.values())?;
    let file = |view: &View| names.mask(view);
    let views: Vec<_> = scene.views.values().skip(skip).take(take).collect();
    if views.is_empty() {
        tracing::warn!("Nothing to segment.");
        return Ok(());
    }

    let lines = text("prompt").lines().map(str::trim);
    let lines: Vec<&str> = lines.filter(|l| !l.is_empty()).collect();
    if lines.is_empty() {
        tracing::warn!("There is no prompt: nothing is masked.");
        for view in views {
            let path = Path::new(&view.image.path);
            let spec = av_image::read_spec(path)?;
            let size = (spec.width as usize, spec.height as usize);
            write(
                &file(view),
                size,
                &vec![true; size.0 * size.1],
                VERSION,
                &lines,
            )?;
        }
        return Ok(());
    }

    let [load, look] = av_cli::progress().steps([("Load the model", 1.0), ("Segment", 10.0)]);
    load.start();
    let colors = ColorConfig::from_environment()?;
    let model = arguments.get_one::<String>("segmentationModelPath");
    let model = Sam3::load(Path::new(
        model.context("segmentationModelPath is not set")?,
    ))?;
    let settings = Settings {
        prompts: (lines.into_iter())
            .map(|line| Ok((line, model.prompt(line)?)))
            .collect::<Result<_>>()?,
        threshold: *arguments
            .get_one("confidenceThreshold")
            .expect("has a default"),
        bonding: if flag("enableBonding") {
            usize::from(
                *arguments
                    .get_one::<u8>("bondingKernelSize")
                    .expect("has a default"),
            )
        } else {
            0
        },
        invert: flag("maskInvert"),
    };
    load.finish();

    look.set_total(views.len() as u64);
    look.start();
    for view in views {
        let path = Path::new(&view.image.path);
        one(&model, path, &file(view), &settings, &colors)
            .with_context(|| format!("cannot segment '{}'", path.display()))?;
        look.add(1);
    }
    look.finish();
    Ok(())
}

/// Segments one image.
fn one(
    model: &Sam3,
    path: &Path,
    output: &Path,
    settings: &Settings,
    colors: &ColorConfig,
) -> Result<()> {
    let started = std::time::Instant::now();
    let picture = picture::read(path, colors)?;
    let size = picture.size;
    let features = model.image(picture.values);
    let mut mask = vec![false; size.0 * size.1];
    let mut found = Vec::new();
    for (name, prompt) in &settings.prompts {
        let instances = model.find(&features, prompt, settings.threshold)?;
        let scores: Vec<String> = (instances.iter())
            .map(|i| format!("{:.2}", i.score))
            .collect();
        found.push(format!(
            "{name}: {} [{}]",
            instances.len(),
            scores.join(", ")
        ));
        let logits: Vec<Vec<f32>> = (instances.iter())
            .map(|i| {
                picture
                    .orientation
                    .as_stored(&i.logits, (MASK_SIDE, MASK_SIDE))
            })
            .collect();
        masks::add(&mut mask, size, &logits, MASK_SIDE, settings.bonding);
    }
    let share = mask.iter().filter(|&&on| on).count() as f64 / mask.len().max(1) as f64;
    tracing::info!(
        "{}: {}; {:.1} % of the image, {:.1} s",
        path.display(),
        found.join("; "),
        100.0 * share,
        started.elapsed().as_secs_f64()
    );
    if settings.invert {
        mask.iter_mut().for_each(|on| *on = !*on);
    }
    let prompts: Vec<&str> = settings.prompts.iter().map(|p| p.0).collect();
    write(output, size, &mask, VERSION, &prompts)
}

/// Writes a mask, with the prompts it was made from and the version of the model.
pub(crate) fn write(
    path: &Path,
    size: (usize, usize),
    mask: &[bool],
    version: &str,
    prompts: &[&str],
) -> Result<()> {
    let value = |&on: &bool| if on { 1.0 } else { 0.0 };
    match path.extension().and_then(|e| e.to_str()) {
        Some("png") => {
            let bytes: Vec<u8> = mask.iter().map(|&on| if on { 255 } else { 0 }).collect();
            write_png_gray(path, size, &bytes)?;
        }
        Some("jpg") => {
            let values: Vec<f32> = mask.iter().flat_map(|on| [value(on); 3]).collect();
            write_rgb8(path, size, &values)?;
        }
        _ => {
            let text = |v: &str| Attribute::Text(v.to_owned());
            // As upstream's node names them.
            let attributes = BTreeMap::from(
                [
                    ("DeepModelName", text("SegmentAnything")),
                    ("DeepModelVersion", text(version)),
                    ("Prompt", text(&prompts.join(";"))),
                ]
                .map(|(name, v)| (format!("Meshroom:mrSegmentation:{name}"), v)),
            );
            let values: Vec<f32> = mask.iter().map(value).collect();
            write_exr_channel(path, size, &values, Storage::Half, &attributes)?;
        }
    }
    Ok(())
}
