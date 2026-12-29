//! `aliceVision_imageProcessing`: converts the images of a scene to another format, size or
//! color space and applies filters to them.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, bail, ensure};
use av_camera::Intrinsic;
use av_core::{IdHasher, IndexT};
use av_image::filters::{Noise, NonLocalMeans};
use av_image::{
    Attribute, Channels, ColorConfig, Output, Packing, RawOptions, color_space, exr_attributes,
    is_raw, read_rgba, read_spec, write_image,
};
use av_ingest::image_processing::{Bilateral, Equalize, Resize, Sharpen, Square, Steps};
use av_sfmdata::{ImageInfo, Parts, SfmData};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use rayon::prelude::*;

use super::part;
use super::storage::{PACKINGS, StorageType, packing};

/// The formats that can be written.
const EXTENSIONS: [&str; 6] = ["exr", "jpg", "jpeg", "png", "tif", "tiff"];
/// What JPEG files get without `--jpegCompress`: what OpenImageIO does if not told a quality.
const BEST_JPEG: u8 = 98;

fn option(name: &'static str, default: &'static str) -> Arg {
    Arg::new(name).long(name).default_value(default)
}

fn real(name: &'static str, default: &'static str) -> Arg {
    option(name, default)
        .value_parser(value_parser!(f64))
        .allow_negative_numbers(true)
}

fn integer(name: &'static str, default: &'static str) -> Arg {
    option(name, default)
        .value_parser(value_parser!(i64))
        .allow_negative_numbers(true)
}

/// `None` stands for `auto`.
fn space(name: &'static str, default: &'static str) -> Arg {
    option(name, default).value_parser(|name: &str| {
        if name.eq_ignore_ascii_case("auto") {
            return Ok(None);
        }
        color_space(name)
            .map(Some)
            .ok_or_else(|| "not a color space this program knows".to_owned())
    })
}

/// The parts of a value like `True:3:1.0`, of which there have to be this many.
struct Group<'a> {
    parts: std::str::Split<'a, char>,
}

impl<'a> Group<'a> {
    fn new(text: &'a str, count: usize) -> Result<Self, String> {
        if text.split(':').count() == count {
            let parts = text.split(':');
            Ok(Self { parts })
        } else {
            Err(format!("expected {count} values with colons between them"))
        }
    }

    fn text(&mut self) -> &'a str {
        self.parts.next().unwrap_or_default().trim()
    }

    fn flag(&mut self) -> Result<bool, String> {
        match self.text().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(true),
            "false" | "0" | "no" | "off" => Ok(false),
            other => Err(format!("'{other}' is not a boolean")),
        }
    }

    fn number<T: FromStr>(&mut self) -> Result<T, String> {
        let text = self.text();
        (text.parse()).map_err(|_| format!("'{text}' is not a number that can be used here"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Lens {
    geometry: bool,
    vignetting: bool,
    chromatic_aberration: bool,
}

// Each of these is `None` if its first value, whether it is enabled, is false.

fn lens(text: &str) -> Result<Option<Lens>, String> {
    let mut group = Group::new(text, 4)?;
    let enabled = group.flag()?;
    let lens = Lens {
        geometry: group.flag()?,
        vignetting: group.flag()?,
        chromatic_aberration: group.flag()?,
    };
    Ok(enabled.then_some(lens))
}

fn sharpen(text: &str) -> Result<Option<Sharpen>, String> {
    let mut group = Group::new(text, 4)?;
    let enabled = group.flag()?;
    let sharpen = Sharpen {
        width: f32::from(group.number::<u16>()?.max(1)),
        contrast: group.number()?,
        threshold: group.number()?,
    };
    Ok(enabled.then_some(sharpen))
}

fn bilateral(text: &str) -> Result<Option<Bilateral>, String> {
    let mut group = Group::new(text, 4)?;
    let enabled = group.flag()?;
    let bilateral = Bilateral {
        diameter: group.number::<i32>()?.max(0) as usize,
        space: group.number()?,
        color: group.number()?,
    };
    Ok(enabled.then_some(bilateral))
}

fn equalize(text: &str) -> Result<Option<Equalize>, String> {
    let mut group = Group::new(text, 3)?;
    let enabled = group.flag()?;
    let equalize = Equalize {
        limit: group.number()?,
        grid: usize::from(group.number::<u16>()?.max(1)),
    };
    Ok(enabled.then_some(equalize))
}

fn noise(text: &str) -> Result<Option<(Noise, bool)>, String> {
    let mut group = Group::new(text, 5)?;
    let enabled = group.flag()?;
    let method = group.text().to_ascii_lowercase();
    let (a, b) = (group.number()?, group.number()?);
    let noise = match method.as_str() {
        "uniform" => Noise::Uniform { low: a, high: b },
        "gaussian" => Noise::Gaussian {
            mean: a,
            deviation: b,
        },
        "salt" => Noise::Salt {
            value: a,
            portion: b,
        },
        _ => return Err("expected uniform, gaussian or salt".to_owned()),
    };
    let same_for_all = group.flag()?;
    Ok(enabled.then_some((noise, same_for_all)))
}

fn non_local_means(text: &str) -> Result<Option<NonLocalMeans>, String> {
    let mut group = Group::new(text, 5)?;
    let enabled = group.flag()?;
    let options = NonLocalMeans {
        strength: group.number()?,
        color_strength: group.number()?,
        template: usize::from(group.number::<u16>()?),
        search: usize::from(group.number::<u16>()?),
    };
    Ok(enabled.then_some(options))
}

fn square(text: &str) -> Result<Option<Square>, String> {
    let mut group = Group::new(text, 2)?;
    let enabled = group.flag()?;
    let square = if group.flag()? {
        Square::ByHeight
    } else {
        Square::ByWidth
    };
    Ok(enabled.then_some(square))
}

fn extension(text: &str) -> Result<String, String> {
    let name = text.trim_start_matches('.').to_ascii_lowercase();
    if name.is_empty() || EXTENSIONS.contains(&name.as_str()) {
        Ok(name)
    } else {
        Err(format!("expected one of {}", EXTENSIONS.join(", ")))
    }
}

fn command() -> Command {
    Command::new("aliceVision_imageProcessing")
        .about("AliceVision imageProcessing")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("SfMData file input."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output folder. The scene with the new images is written there, too, under the name of the input."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("metadataFolders")
                .long("metadataFolders")
                .num_args(1..)
                .action(ArgAction::Append)
                .help("Folders with images of the same names, to take the metadata of for images without any in the scene."),
        )
        .arg(av_cli::boolean("keepImageFilename", false).help("Use original image names instead of view names when saving."))
        .arg(av_cli::boolean("reconstructedViewsOnly", false).help("Process only reconstructed views or all views."))
        .arg(av_cli::boolean("fixNonFinite", false).help("Fill non-finite pixels."))
        .arg(real("scaleFactor", "1").help("Scale factor, up to 1 (no change)."))
        .arg(integer("maxWidth", "0").help("Max width (0: no change)."))
        .arg(integer("maxHeight", "0").help("Max height (0: no change)."))
        .arg(av_cli::boolean("exposureCompensation", false).help("Make the exposure of all images that of the median one."))
        .arg(real("rawExposureAdjust", "0").help("Exposure adjustment for RAW images in fstops, from -2 to 3."))
        .arg(av_cli::boolean("rawAutoBright", false).help("Enable automatic exposure adjustment for RAW images."))
        .arg(option("lensCorrection", "0:0:0:0").value_parser(lens).help(
            "Lens correction, as Enabled:Geometry:Vignetting:ChromaticAberration:\n \
             * Enabled: Use automatic lens correction.\n \
             * Geometry: Remove the distortion, if the scene has a model of it.\n \
             * Vignetting: If the metadata have the model parameters.\n \
             * ChromaticAberration: If the metadata have the model parameters.",
        ))
        .arg(real("contrast", "1").help("Contrast factor (1.0: no change)."))
        .arg(integer("medianFilter", "0").help("Width of the median filter, from 3 (0: no filter)."))
        .arg(option("sharpenFilter", "0:3:1:0").value_parser(sharpen).help(
            "Sharpen filter, as Enabled:Width:Contrast:Threshold:\n \
             * Enabled: Use Sharpen.\n \
             * Width: Sharpen kernel width.\n \
             * Contrast: Sharpen contrast value.\n \
             * Threshold: Smallest difference that is sharpened, to leave small noise.",
        ))
        .arg(av_cli::boolean("fillHoles", false).help("Fill holes, where alpha is 0."))
        .arg(option("bilateralFilter", "0:0:0:0").value_parser(bilateral).help(
            "Bilateral filter, as Enabled:Distance:SigmaSpace:SigmaColor:\n \
             * Enabled: Use bilateral filter.\n \
             * Distance: Diameter of the neighborhood of a pixel (if <= 0, computed from SigmaSpace).\n \
             * SigmaSpace: Filter sigma in the coordinate space.\n \
             * SigmaColor: Filter sigma in the color space.",
        ))
        .arg(option("claheFilter", "0:4:8").value_parser(equalize).help(
            "Contrast limited adaptive histogram equalization (CLAHE), as Enabled:ClipLimit:TileGridSize:\n \
             * Enabled: Use it.\n \
             * ClipLimit: Threshold for contrast limiting.\n \
             * TileGridSize: The image is divided into this many tiles in each direction.",
        ))
        .arg(option("noiseFilter", "0:uniform:0:1:1").value_parser(noise).help(
            "Noise, as Enabled:Method:A:B:Mono:\n \
             * Enabled: Add noise.\n \
             * Method: uniform adds values from A up to B; gaussian adds values with mean A and \
             standard deviation B; salt changes a portion B of the pixels to A.\n \
             * Mono: The same noise for all channels, not one for each.",
        ))
        .arg(option("nlmFilter", "0:5:10:7:21").value_parser(non_local_means).help(
            "Non-local means filter, as Enabled:H:HColor:TemplateWindowSize:SearchWindowSize:\n \
             * Enabled: Use non-local means filter.\n \
             * H: Filter strength: higher values remove more noise, and more details.\n \
             * HColor: The same for the colors.\n \
             * TemplateWindowSize: Size of the patch that is compared. Should be odd.\n \
             * SearchWindowSize: Size of the window that is searched for patches. Should be odd.",
        ))
        .arg(option("parFilter", "0:0").value_parser(square).help(
            "Pixel aspect ratio, as Enabled:RowDecimation:\n \
             * Enabled: Make pixels square that are not.\n \
             * RowDecimation: Reduce the height instead of increasing the width.",
        ))
        .arg(space("inputColorSpace", "auto").help("Color space of the images: auto (what each says), linear, srgb, aces2065-1, acescg, rec709, no_conversion, or that of a camera, such as 'ARRI LogC4'."))
        .arg(
            option("workingColorSpace", "linear")
                .value_parser(|name: &str| {
                    color_space(name).ok_or_else(|| "not a color space this program can work in".to_owned())
                })
                .help("Color space the filters work in."),
        )
        .arg(
            option("outputFormat", "rgba")
                .value_parser(["rgba", "rgb", "grayscale"])
                .ignore_case(true)
                .help("Channels of the images to write."),
        )
        .arg(space("outputColorSpace", "linear").help("Color space of the images to write. auto is srgb for JPEG and PNG files, else linear."))
        .arg(
            option("rawColorInterpretation", "LibRawWhiteBalancing")
                .value_parser([
                    "None",
                    "LibRawNoWhiteBalancing",
                    "LibRawWhiteBalancing",
                    "DcpLinearProcessing",
                    "DcpMetadata",
                    "Auto",
                ])
                .ignore_case(true)
                .help("How to read the colors of RAW images. Only LibRawWhiteBalancing, the camera's white balance, is supported so far, also if auto finds it in the scene."),
        )
        .arg(av_cli::boolean("applyDcpMetadata", false).help("Apply the color profile (DCP) in the metadata. Not supported yet."))
        .arg(option("colorProfileDatabase", "").short('c').help("Folder of color profiles (DCP). Not used yet."))
        .arg(av_cli::boolean("errorOnMissingColorProfile", true).help("Not used yet."))
        .arg(av_cli::boolean("useDCPColorMatrixOnly", true).help("Not used yet."))
        .arg(av_cli::boolean("doWBAfterDemosaicing", false).help("Not used yet."))
        .arg(option("demosaicingAlgo", "AHD").help("Not used: there is one way for each kind of sensor."))
        .arg(integer("highlightMode", "0").help("Highlights are always cut (0) so far."))
        .arg(real("correlatedColorTemperature", "-1").help("Color temperature of the scene for color profiles (DCP). Not used yet."))
        .arg(option("lensCorrectionProfileInfo", "").help("Not used, as by AliceVision: the parameters come from the metadata."))
        .arg(av_cli::boolean("lensCorrectionProfileSearchIgnoreCameraModel", true).help("Not used, as by AliceVision."))
        .arg(option("sensorDatabase", "").short('s').help("Not used, as by AliceVision."))
        .arg(
            option("channelSelection", "all")
                .value_parser(["all", "red", "green", "blue"])
                .ignore_case(true)
                .help("Copy one channel into the others before anything else."),
        )
        .arg(real("forcedPixelAspectRatio", "0").help("Set the pixel aspect ratio of the images to write, only in the metadata (0: no change)."))
        .arg(av_cli::boolean("reorient", false).help("Turn images upright, as their metadata say."))
        .arg(
            option("storageDataType", "float")
                .value_parser(StorageType::parse)
                .help("Storage data type of EXR files: float, half, halfFinite, auto."),
        )
        .arg(
            option("exrCompressionMethod", "auto")
                .value_parser(PACKINGS)
                .ignore_case(true)
                .help("How to compress EXR files. auto is zips."),
        )
        .arg(integer("exrCompressionLevel", "0").help("How much dwaa and dwab may lose, from 1; 0 is the usual level, 45. zip and zips have only one level."))
        .arg(av_cli::boolean("jpegCompress", true).help("Use --jpegQuality for JPEG files, not the best quality."))
        .arg(integer("jpegQuality", "90").help("Quality of JPEG files, from 1 to 100."))
        .arg(option("extension", "").value_parser(extension).help("Format to write: exr, jpg, png or tiff. If empty, that of each image, and exr for RAW images."))
        .arg(integer("rangeIteration", "0").help("Range current iteration id."))
        .arg(integer("rangeBlocksCount", "1").help("Range blocks count."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(process(&matches))
}

fn get<T: Clone + Send + Sync + 'static>(arguments: &ArgMatches, name: &str) -> T {
    arguments.get_one::<T>(name).expect("has a value").clone()
}

fn text<'a>(arguments: &'a ArgMatches, name: &str) -> &'a str {
    arguments.get_one::<String>(name).expect("has a value")
}

/// The steps the options ask for. The exposure to reach is the scene's.
fn steps(arguments: &ArgMatches, scene: &SfmData) -> anyhow::Result<Steps> {
    let scale: f64 = get(arguments, "scaleFactor");
    ensure!(
        (0.0001..=1.0).contains(&scale),
        "Invalid scale factor, it should be in range [0.0001, 1]."
    );
    let limit = |name| {
        let limit = get::<i64>(arguments, name);
        (limit > 0).then(|| u32::try_from(limit).unwrap_or(u32::MAX))
    };
    let resize = Resize {
        scale,
        max_width: limit("maxWidth"),
        max_height: limit("maxHeight"),
        square: get(arguments, "parFilter"),
    };
    let unchanged = Resize {
        scale: 1.0,
        max_width: None,
        max_height: None,
        square: None,
    };
    let lens: Option<Lens> = get(arguments, "lensCorrection");
    let contrast = get::<f64>(arguments, "contrast") as f32;
    let median: i64 = get(arguments, "medianFilter");
    let ratio: f64 = get(arguments, "forcedPixelAspectRatio");
    Ok(Steps {
        channel: match text(arguments, "channelSelection")
            .to_ascii_lowercase()
            .as_str()
        {
            "red" => Some(0),
            "green" => Some(1),
            "blue" => Some(2),
            _ => None,
        },
        exposure: get::<bool>(arguments, "exposureCompensation")
            .then(|| scene.median_exposure_setting().standard_exposure()),
        fix_non_finite: get(arguments, "fixNonFinite"),
        vignetting: lens.is_some_and(|l| l.vignetting),
        chromatic_aberration: lens.is_some_and(|l| l.chromatic_aberration),
        undistort: lens.is_some_and(|l| l.geometry),
        resize: (resize != unchanged).then_some(resize),
        reorient: get(arguments, "reorient"),
        contrast: (contrast != 1.0).then_some(contrast),
        median: (median >= 3).then_some(median as usize),
        sharpen: get(arguments, "sharpenFilter"),
        bilateral: get(arguments, "bilateralFilter"),
        equalize: get(arguments, "claheFilter"),
        fill_holes: get(arguments, "fillHoles"),
        noise: get(arguments, "noiseFilter"),
        non_local_means: get(arguments, "nlmFilter"),
        pixel_aspect_ratio: (ratio > 0.0).then_some(ratio),
    })
}

/// What is needed to process one view.
struct Job {
    view: IndexT,
    image: ImageInfo,
    camera: Option<Intrinsic>,
    destination: PathBuf,
}

impl Job {
    fn source(&self) -> &Path {
        Path::new(&self.image.path)
    }
}

struct Settings {
    steps: Steps,
    metadata_folders: Vec<PathBuf>,
    raw: RawOptions,
    input_space: Option<&'static str>,
    working_space: &'static str,
    output_space: Option<&'static str>,
    channels: Channels,
    storage: StorageType,
    packing: Packing,
    jpeg_quality: u8,
    colors: ColorConfig,
}

/// The views to process, in order, with the files to write.
fn jobs(arguments: &ArgMatches, scene: &SfmData, folder: &Path) -> anyhow::Result<Vec<Job>> {
    let extension = text(arguments, "extension");
    let keep_name: bool = get(arguments, "keepImageFilename");
    let reconstructed_only: bool = get(arguments, "reconstructedViewsOnly");
    let mut jobs = Vec::new();
    let mut taken: HashMap<PathBuf, IndexT> = HashMap::new();
    for (&view_id, view) in &scene.views {
        if reconstructed_only && !scene.is_pose_and_intrinsic_defined(view) {
            continue;
        }
        let source = Path::new(&view.image.path);
        let extension = if !extension.is_empty() {
            extension.to_owned()
        } else if is_raw(source) {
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
        let stem = if keep_name {
            source.file_stem().unwrap_or_default().to_os_string()
        } else {
            view_id.to_string().into()
        };
        let mut name = stem;
        name.push(".");
        name.push(extension);
        let destination = folder.join(name);
        ensure!(
            destination != source,
            "'{}' would be overwritten: choose another output folder",
            source.display()
        );
        if let Some(other) = taken.insert(destination.clone(), view_id) {
            bail!(
                "views {other} and {view_id} would both be written to '{}': their images have \
                 the same name, so --keepImageFilename cannot be used",
                destination.display()
            );
        }
        jobs.push(Job {
            view: view_id,
            image: view.image.clone(),
            camera: view
                .intrinsic
                .and_then(|id| scene.intrinsics.get(&id))
                .cloned(),
            destination,
        });
    }
    Ok(jobs)
}

/// Refuses RAW images whose colors are to be read in a way that is not supported.
fn check_raw(arguments: &ArgMatches, jobs: &[Job]) -> anyhow::Result<()> {
    let asked = text(arguments, "rawColorInterpretation");
    let mut unknown = 0;
    let mut raw = jobs.iter().filter(|j| is_raw(j.source())).peekable();
    if raw.peek().is_none() {
        return Ok(());
    }
    for job in raw {
        let auto = asked.eq_ignore_ascii_case("auto");
        let noted = (job.image.metadata).get("AliceVision:rawColorInterpretation");
        let wanted = match noted {
            Some(noted) if auto => noted.as_str(),
            None if auto => {
                unknown += 1;
                continue;
            }
            _ => asked,
        };
        ensure!(
            wanted.eq_ignore_ascii_case("LibRawWhiteBalancing"),
            "'{}': RAW images can only be read with the camera's white balance \
             (--rawColorInterpretation LibRawWhiteBalancing), {wanted} is not supported yet",
            job.source().display()
        );
    }
    if unknown > 0 {
        tracing::warn!(
            "The scene does not say how to read the colors of {unknown} RAW images: the camera's \
             white balance is used."
        );
    }
    if get::<i64>(arguments, "highlightMode") != 0 {
        tracing::warn!("--highlightMode is not supported: highlights are cut.");
    }
    Ok(())
}

/// The metadata a file gets: those in the scene, else those of the image of the same name in
/// one of the folders, else its own.
fn metadata(settings: &Settings, job: &Job) -> anyhow::Result<BTreeMap<String, String>> {
    if !job.image.metadata.is_empty() {
        return Ok(BTreeMap::new());
    }
    let source = job.source();
    let mut found = Vec::new();
    for folder in &settings.metadata_folders {
        let path = folder.join(source.file_name().unwrap_or_default());
        if path.is_file() && !found.contains(&path) {
            found.push(path);
        }
    }
    let path = match found.as_slice() {
        [] => {
            if !settings.metadata_folders.is_empty() {
                tracing::warn!(
                    "No image in the metadata folders has the name of '{}': its own metadata are \
                     used.",
                    source.display()
                );
            }
            source
        }
        [path] => path,
        _ => bail!(
            "several metadata folders have an image with the name of '{}'",
            source.display()
        ),
    };
    let spec = read_spec(path)
        .with_context(|| format!("cannot read the metadata of '{}'", path.display()))?;
    Ok(spec.metadata)
}

/// The attributes of an EXR file for these metadata, and the pixel aspect ratio.
fn header(metadata: BTreeMap<String, String>) -> (BTreeMap<String, Attribute>, f32) {
    let ratio = match metadata.get("PixelAspectRatio") {
        None => 1.0,
        Some(text) => match text.trim().parse::<f32>() {
            Ok(ratio) if ratio.is_finite() && ratio > 0.0 => ratio,
            _ => {
                tracing::warn!("The pixel aspect ratio '{text}' is not valid and not written.");
                1.0
            }
        },
    };
    let metadata: BTreeMap<String, String> = metadata
        .into_iter()
        .map(|(name, value)| {
            // Other names like this would be taken for a part of a RAW file and dropped.
            if name.starts_with("raw") {
                (format!("AliceVision:{name}"), value)
            } else {
                (name, value)
            }
        })
        .collect();
    let mut attributes = exr_attributes(&metadata);
    // These are numbers in EXR files.
    for name in ["ExposureTime", "FNumber", "XResolution"] {
        if let Some(value) = metadata.get(name).and_then(|v| v.parse::<f32>().ok()) {
            attributes.insert(name.to_owned(), Attribute::Float(value));
        }
    }
    (attributes, ratio)
}

fn process_image(settings: &Settings, job: &Job) -> anyhow::Result<()> {
    let source = job.source();
    let mut info = job.image.clone();
    info.metadata.extend(metadata(settings, job)?);

    let image = read_rgba(
        source,
        settings.input_space,
        settings.working_space,
        settings.raw,
        &settings.colors,
    )?;
    let size = (image.width, image.height);
    if let Some(camera) = &job.camera
        && (camera.width as usize, camera.height as usize) != size
        && settings.steps.undistort
    {
        bail!(
            "the image '{}' has {}x{} pixels, but its camera {}x{}",
            source.display(),
            size.0,
            size.1,
            camera.width,
            camera.height
        );
    }
    // The metadata of the scene may lack the size.
    (info.width, info.height) = (size.0 as u64, size.1 as u64);
    let camera = job.camera.as_ref();
    let outcome = settings.steps.outcome(&info, camera, size);
    let (pixels, (width, height)) = settings.steps.process(image.pixels, size, &info, camera);
    let (attributes, pixel_aspect_ratio) = header(outcome.image.metadata);
    let output = Output {
        channels: settings.channels,
        from: settings.working_space,
        to: settings.output_space,
        packing: settings.packing,
        attributes,
        pixel_aspect_ratio,
        jpeg_quality: settings.jpeg_quality,
    };
    let image = av_image::RgbaImage {
        width,
        height,
        pixels,
    };
    let storage = |values: &mut [f32]| settings.storage.prepare(values);
    write_image(&job.destination, image, output, storage, &settings.colors)?;
    Ok(())
}

/// Gives the scene the images to be written and the cameras for them.
fn update(scene: &mut SfmData, jobs: &[Job], steps: &Steps) -> anyhow::Result<()> {
    let sizes: Vec<(usize, usize)> = (jobs.par_iter())
        .map(|job| {
            let spec = read_spec(job.source())
                .with_context(|| format!("cannot read '{}'", job.source().display()))?;
            Ok((spec.width as usize, spec.height as usize))
        })
        .collect::<anyhow::Result<_>>()?;
    // The cameras made of each.
    let mut made: BTreeMap<IndexT, Vec<(Intrinsic, IndexT)>> = BTreeMap::new();
    let (mut left_behind, mut turned) = (0, false);
    for (job, size) in jobs.iter().zip(sizes) {
        let outcome = steps.outcome(&job.image, job.camera.as_ref(), size);
        left_behind += usize::from(outcome.lens_left_behind);
        turned |=
            outcome.image.metadata.get("Orientation") != job.image.metadata.get("Orientation");
        let view = scene.views.get_mut(&job.view).expect("is one of its views");
        view.image = outcome.image;
        view.image.path = job.destination.to_string_lossy().into_owned();
        let (Some(id), Some(camera)) = (view.intrinsic, outcome.camera) else {
            continue;
        };
        if Some(&camera) == job.camera.as_ref() {
            continue;
        }
        let made = made.entry(id).or_default();
        let known = made.iter().find(|(known, _)| *known == camera);
        view.intrinsic = Some(match known {
            Some(&(_, id)) => id,
            None => {
                let mut hasher = IdHasher::new();
                hasher.integer(u64::from(id));
                hasher.integer(u64::from(camera.width));
                hasher.integer(u64::from(camera.height));
                hasher.integer(u64::from(camera.has_distortion()));
                for v in camera.scale.iter().chain(camera.offset.iter()) {
                    hasher.number(*v);
                }
                let new = hasher.finish_unused(|id| scene.intrinsics.contains_key(&id));
                scene.intrinsics.insert(new, camera.clone());
                made.push((camera, new));
                new
            }
        });
    }
    if left_behind > 0 {
        tracing::warn!(
            "{left_behind} images are turned, but the distortion of their cameras cannot be: it \
             fits them no more."
        );
    }
    if turned && !scene.poses.is_empty() {
        tracing::warn!("Images are turned, but the poses in the scene are not.");
    }
    let sized = steps.resize.is_some() || steps.undistort || turned;
    if sized && !scene.landmarks.is_empty() {
        tracing::warn!(
            "The images change their shape, but the observations in the scene stay as they are."
        );
    }
    scene.repair();
    Ok(())
}

fn process(arguments: &ArgMatches) -> anyhow::Result<()> {
    let input = Path::new(text(arguments, "input"));
    let folder = Path::new(text(arguments, "output"));
    ensure!(
        !get::<bool>(arguments, "applyDcpMetadata"),
        "color profiles (DCP) are not supported yet, so --applyDcpMetadata cannot be used"
    );
    let quality = if get(arguments, "jpegCompress") {
        get::<i64>(arguments, "jpegQuality").clamp(1, 100) as u8
    } else {
        BEST_JPEG
    };
    let level = u32::try_from(get::<i64>(arguments, "exrCompressionLevel")).unwrap_or(0);

    let [reading, processing, writing] = av_cli::progress().steps([
        ("Read the scene", 1.0),
        ("Process the images", 30.0),
        ("Write the scene", 1.0),
    ]);
    reading.start();
    let mut scene = av_sfmdata::load(input).with_context(|| {
        format!(
            "The input SfMData file '{}' cannot be read.",
            input.display()
        )
    })?;
    let settings = Settings {
        steps: steps(arguments, &scene)?,
        metadata_folders: arguments
            .get_many::<String>("metadataFolders")
            .map(|folders| {
                folders
                    .filter(|f| !f.is_empty())
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default(),
        raw: RawOptions {
            exposure: get::<f64>(arguments, "rawExposureAdjust").exp2() as f32,
            auto_bright: get(arguments, "rawAutoBright"),
        },
        input_space: get(arguments, "inputColorSpace"),
        working_space: get(arguments, "workingColorSpace"),
        output_space: get(arguments, "outputColorSpace"),
        channels: match text(arguments, "outputFormat")
            .to_ascii_lowercase()
            .as_str()
        {
            "rgb" => Channels::Rgb,
            "grayscale" => Channels::Gray,
            _ => Channels::Rgba,
        },
        storage: get(arguments, "storageDataType"),
        packing: packing(text(arguments, "exrCompressionMethod"), level).unwrap_or(Packing::Zips),
        jpeg_quality: quality,
        colors: ColorConfig::from_environment()?,
    };
    fs::create_dir_all(folder)
        .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;
    let mut all = jobs(arguments, &scene, folder)?;
    check_raw(arguments, &all)?;

    let iteration: i64 = get(arguments, "rangeIteration");
    let range = part(all.len(), iteration, get(arguments, "rangeBlocksCount"));
    let threads = av_cli::threads(arguments, 0);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .context("cannot start the threads")?;
    // The first part writes the scene, with the images of all.
    if iteration <= 0 {
        pool.install(|| update(&mut scene, &all, &settings.steps))?;
    }
    all.truncate(range.end);
    let jobs = all.split_off(range.start.min(all.len()));
    if jobs.is_empty() {
        tracing::info!("Nothing to compute in this chunk");
    }

    // As many images side by side as memory allows, but few: what is done with one is shared
    // out among the threads already.
    let pixels = |job: &Job| match &job.camera {
        Some(camera) => u64::from(camera.width) * u64::from(camera.height),
        None => job.image.width * job.image.height,
    };
    let per_image = jobs.iter().map(pixels).max().unwrap_or(1).max(1) * 100;
    let concurrent =
        ((av_cli::memory_budget(arguments) / per_image) as usize).clamp(1, (threads / 4).max(2));
    reading.then(&processing);
    processing.set_total(jobs.len() as u64);
    let next = AtomicUsize::new(0);
    let failures = AtomicUsize::new(0);
    pool.scope(|scope| {
        for _ in 0..concurrent {
            scope.spawn(|_| {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(k) else { break };
                    tracing::info!("{}/{}: view {}", k + 1, jobs.len(), job.view);
                    if let Err(error) = process_image(&settings, job) {
                        let source = job.source().display();
                        tracing::error!("cannot process '{source}': {error:#}");
                        failures.fetch_add(1, Ordering::Relaxed);
                    }
                    processing.add(1);
                }
            });
        }
    });

    processing.then(&writing);
    if iteration <= 0 {
        let output = folder.join(input.file_name().context("the input has no file name")?);
        av_sfmdata::save(&scene, &output, Parts::ALL).with_context(|| {
            format!(
                "the output SfMData file '{}' cannot be written",
                output.display()
            )
        })?;
    }
    let failed = failures.load(Ordering::Relaxed);
    ensure!(failed == 0, "{failed} images could not be processed.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_options_are_read_as_meshroom_writes_them() {
        assert_eq!(sharpen("False:3:1.0:0.0"), Ok(None));
        let expected = Sharpen {
            width: 5.0,
            contrast: 2.0,
            threshold: 0.1,
        };
        assert_eq!(sharpen("True:5:2.0:0.1"), Ok(Some(expected)));
        assert!(sharpen("True:5:2.0").is_err());
        assert!(sharpen("True:five:2.0:0").is_err());
        let found = bilateral("True:0:1.5:0.2").unwrap().unwrap();
        assert_eq!((found.diameter, found.space, found.color), (0, 1.5, 0.2));
        let salt = Noise::Salt {
            value: 1.0,
            portion: 0.1,
        };
        assert_eq!(noise("True:salt:1.0:0.1:False"), Ok(Some((salt, false))));
        assert_eq!(square("True:True"), Ok(Some(Square::ByHeight)));
        assert_eq!(square("False:True"), Ok(None));
    }

    #[test]
    fn the_defaults_do_nothing() {
        command().debug_assert();
        let arguments = command().get_matches_from(["x", "-i", "a.sfm", "-o", "b"]);
        let steps = steps(&arguments, &SfmData::default()).unwrap();
        assert_eq!(format!("{steps:?}"), format!("{:?}", Steps::default()));
    }

    #[test]
    fn metadata_become_attributes() {
        let of = |pairs: &[(&str, &str)]| {
            header(
                pairs
                    .iter()
                    .map(|(a, b)| ((*a).into(), (*b).into()))
                    .collect(),
            )
        };
        let (attributes, ratio) = of(&[
            ("PixelAspectRatio", "1.5"),
            ("raw:flip", "3"),
            ("ExposureTime", "0.01"),
        ]);
        assert_eq!(ratio, 1.5);
        assert!(attributes.contains_key("AliceVision:raw:flip"));
        assert!(matches!(attributes["ExposureTime"], Attribute::Float(v) if v == 0.01));
        assert_eq!(of(&[("PixelAspectRatio", "wide")]).1, 1.0);
    }
}
