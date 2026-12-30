//! `aliceVision_cameraInit`: makes the initial scene of a reconstruction, with a view per image
//! and a camera worked out from each image's metadata.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, bail, ensure};
use av_camera::{CameraModel, DistortionKind};
use av_core::IndexT;
use av_image::SensorDatabase;
use av_ingest::intrinsics::{self, GroupFallback, Initialization, Options, SensorOrigin};
use av_ingest::views::{self, ViewIds};
use av_sfmdata::{ImageGroupKind, Parts, SfmData};
use av_system::progress::Progress;
use clap::{Arg, ArgMatches, Command, value_parser};
use nalgebra::Vector2;
use regex::Regex;

/// An option that takes text, empty by default.
fn text(name: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name("text")
        .default_value("")
        .help(help)
}

fn number(name: &'static str, default: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name("number")
        .value_parser(value_parser!(f64))
        .default_value(default)
        .help(help)
}

fn command() -> Command {
    Command::new("aliceVision_cameraInit")
        .about("AliceVision cameraInit")
        .next_help_heading("Required parameters")
        .arg(
            text(
                "input",
                "A SfMData file whose views to complete (not with --imageFolder).",
            )
            .short('i'),
        )
        .arg(text(
            "imageFolder",
            "Folder of the input images (not with --input).",
        ))
        .arg(
            text("output", "Path of the SfMData file to write.")
                .short('o')
                .default_value("cameraInit.sfm"),
        )
        .next_help_heading("Optional parameters")
        .arg(
            text(
                "sensorDatabase",
                "Camera sensor width database. By default ALICEVISION_SENSOR_DB, or the one \
                 installed in ALICEVISION_ROOT.",
            )
            .short('s'),
        )
        .arg(
            text(
                "colorProfileDatabase",
                "DNG color profiles database, for RAW images.",
            )
            .short('c'),
        )
        .arg(text(
            "lensCorrectionProfileInfo",
            "Lens correction profiles (LCP). Not supported yet.",
        ))
        .arg(av_cli::boolean(
            "lensCorrectionProfileSearchIgnoreCameraModel",
            true,
        ))
        .arg(number(
            "defaultFocalLength",
            "-1",
            "Focal length in mm, for images that state none.",
        ))
        .arg(number(
            "defaultFieldOfView",
            "-1",
            "Horizontal field of view in degrees, for images that state no focal length.",
        ))
        .arg(number(
            "defaultFocalRatio",
            "1",
            "Width of a pixel over its height, for images that do not state it.",
        ))
        .arg(number(
            "defaultOffsetX",
            "0",
            "Offset of the principal point from the image centre.",
        ))
        .arg(number(
            "defaultOffsetY",
            "0",
            "Offset of the principal point from the image centre.",
        ))
        .arg(text(
            "defaultCameraModel",
            "Camera model for all images: pinhole, equidistant or equirectangular.",
        ))
        .arg(text(
            "defaultDistortionModel",
            "Distortion model that goes with --defaultCameraModel.",
        ))
        .arg(
            text(
                "groupCameraFallback",
                "Which images without serial numbers come from one camera: all of them \
                 (global), those of a folder (folder), or each its own (image).",
            )
            .default_value("folder"),
        )
        .arg(
            text(
                "viewIdMethod",
                "View identifiers from the image's metadata (metadata) or its file name \
                 (filename).",
            )
            .default_value("metadata"),
        )
        .arg(
            text(
                "viewIdRegex",
                "With --viewIdMethod filename: finds the identifier in the file name.",
            )
            .default_value(r".*?(\d+)"),
        )
        .arg(
            text(
                "rawColorInterpretation",
                "Color interpretation of RAW images.",
            )
            .default_value("LibRawWhiteBalancing"),
        )
        .arg(av_cli::boolean("errorOnMissingColorProfile", true))
        .arg(
            av_cli::boolean("allowSingleView", false)
                .help("Accept a single image. Most other programs need two."),
        )
        .arg(
            av_cli::boolean("isSequence", false)
                .help("The images are a sequence with temporal coherence."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(initialize(&matches))
}

fn value<'a>(matches: &'a ArgMatches, name: &str) -> &'a str {
    matches.get_one::<String>(name).map_or("", String::as_str)
}

fn float(matches: &ArgMatches, name: &str) -> f64 {
    matches.get_one::<f64>(name).copied().unwrap_or_default()
}

fn options(matches: &ArgMatches) -> anyhow::Result<Options> {
    let focal_length = float(matches, "defaultFocalLength");
    let field_of_view = float(matches, "defaultFieldOfView");
    let focal_ratio = float(matches, "defaultFocalRatio");
    ensure!(
        focal_length <= 0.0 || field_of_view <= 0.0,
        "--defaultFocalLength and --defaultFieldOfView cannot be combined"
    );
    ensure!(
        field_of_view < 180.0,
        "the default field of view must be below 180 degrees, not {field_of_view}"
    );
    ensure!(
        focal_ratio > 0.0,
        "the focal ratio must be positive, not {focal_ratio}"
    );

    let camera_model = match value(matches, "defaultCameraModel") {
        "" => None,
        name => Some(name.parse::<CameraModel>()?),
    };
    let distortion_model = match value(matches, "defaultDistortionModel") {
        "" => None,
        name if name.eq_ignore_ascii_case("none") => None,
        name => Some(name.parse::<DistortionKind>()?),
    };
    Ok(Options {
        focal_length: (focal_length > 0.0).then_some(focal_length),
        field_of_view: (field_of_view > 0.0).then_some(field_of_view),
        focal_ratio,
        offset: Vector2::new(
            float(matches, "defaultOffsetX"),
            float(matches, "defaultOffsetY"),
        ),
        camera_model,
        distortion_model,
        group_fallback: value(matches, "groupCameraFallback").parse::<GroupFallback>()?,
    })
}

fn view_ids(matches: &ArgMatches) -> anyhow::Result<ViewIds> {
    match value(matches, "viewIdMethod").to_ascii_lowercase().as_str() {
        "metadata" => Ok(ViewIds::Metadata),
        "filename" => {
            let pattern = value(matches, "viewIdRegex");
            let pattern = Regex::new(pattern)
                .with_context(|| format!("cannot use '{pattern}' as a pattern"))?;
            Ok(ViewIds::FileName(pattern))
        }
        other => bail!("unknown view identifier method '{other}'"),
    }
}

fn sensor_database(matches: &ArgMatches) -> anyhow::Result<SensorDatabase> {
    let given = value(matches, "sensorDatabase");
    let set = |name| env::var_os(name).filter(|v| !v.is_empty());
    let path = if !given.is_empty() {
        Some(PathBuf::from(given))
    } else if let Some(path) = set("ALICEVISION_SENSOR_DB") {
        Some(path.into())
    } else {
        set("ALICEVISION_ROOT")
            .map(|root| PathBuf::from(root).join("share/aliceVision/cameraSensors.db"))
            .filter(|path| path.is_file())
    };
    let Some(path) = path else {
        tracing::warn!(
            "no sensor database: ALICEVISION_SENSOR_DB is not defined and none is installed in \
             ALICEVISION_ROOT"
        );
        return Ok(SensorDatabase::default());
    };
    SensorDatabase::read(&path)
        .with_context(|| format!("cannot read the sensor database '{}'", path.display()))
}

/// The scene to complete, with the views of the input.
fn input(matches: &ArgMatches, ids: &ViewIds, progress: &Progress) -> anyhow::Result<SfmData> {
    let (file, folder) = (value(matches, "input"), value(matches, "imageFolder"));
    let (mut data, views) = match (file, folder) {
        ("", "") => bail!("no input images: give --input or --imageFolder"),
        ("", folder) => {
            let views = views::list_images(Path::new(folder))?
                .iter()
                .map(|path| views::new_view(path))
                .collect::<Result<Vec<_>, _>>()?;
            (SfmData::default(), views)
        }
        (file, "") => av_sfmdata::load_incomplete(Path::new(file))
            .with_context(|| format!("cannot read '{file}'"))?,
        _ => bail!("--input and --imageFolder cannot be combined"),
    };
    views::add_views(&mut data, views, ids, progress)?;
    ensure!(!data.views.is_empty(), "there are no images in the input");
    Ok(data)
}

fn initialize(matches: &ArgMatches) -> anyhow::Result<()> {
    let output = value(matches, "output");
    ensure!(!output.is_empty(), "invalid output filename");
    let output = Path::new(output);
    let options = options(matches)?;
    let ids = view_ids(matches)?;
    // Upstream loads the `.lcp` files of the path, a file or a folder, and
    // finds none in a path that is neither, such as Meshroom's
    // `${ALICEVISION_LENS_PROFILE_INFO}` left as it is when unset.
    let profiles = value(matches, "lensCorrectionProfileInfo");
    ensure!(
        !has_profiles(Path::new(profiles)),
        "lens correction profiles are not supported yet, so --lensCorrectionProfileInfo \
         '{profiles}' cannot be used"
    );
    let database = sensor_database(matches)?;

    let [reading, setting, writing] = av_cli::progress().steps([
        ("Read the images' metadata", 10.0),
        ("Set up the cameras", 1.0),
        ("Write the scene", 1.0),
    ]);
    reading.start();
    let mut data = input(matches, &ids, &reading)?;
    reading.then(&setting);
    views::detect_rigs_and_frames(&mut data)?;
    views::group_poses(&mut data);
    interpret_raw(matches, &mut data)?;
    let results = intrinsics::assign(&mut data, &options, &database);

    let kept = data.views.len() - results.len();
    let initialized = kept
        + results
            .values()
            .filter(|r| r.focal_origin.is_some() && r.intrinsic.focal_length() > 0.0)
            .count();
    report(&data, &results);

    let single = matches.get_one::<bool>("allowSingleView") == Some(&true);
    ensure!(
        initialized >= if single { 1 } else { 2 },
        "at least {} must have an initialized intrinsic. Check the images' metadata (make, \
         model, focal length), or give a default field of view or focal length.",
        if single { "one image" } else { "two images" }
    );
    views::check_rig_frames(&data)?;
    let sequence = matches.get_one::<bool>("isSequence") == Some(&true);
    views::group_images(
        &mut data,
        if sequence {
            ImageGroupKind::Sequence
        } else {
            ImageGroupKind::Set
        },
    );

    setting.then(&writing);
    if let Some(folder) = output.parent()
        && !folder.as_os_str().is_empty()
        && !folder.exists()
    {
        fs::create_dir(folder)
            .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;
    }
    let parts = Parts {
        views: true,
        ancestors: false,
        intrinsics: true,
        extrinsics: true,
        structure: false,
        observations: false,
        surveys: false,
        constraints: false,
    };
    av_sfmdata::save(&data, output, parts)
        .with_context(|| format!("cannot save '{}'", output.display()))?;

    tracing::info!(
        "CameraInit report:\n\t- # Views: {}\n\t   - # with an initial focal length: \
         {initialized}\n\t- # Cameras Intrinsics: {}",
        data.views.len(),
        data.intrinsics.len()
    );
    Ok(())
}

/// Notes in the metadata of camera RAW images how their colors are read, as upstream does for
/// the programs that ask. That is always `LibRawWhiteBalancing`: upstream too notes another
/// only for images that a color profile (DCP) was found for, and those are not supported yet.
fn interpret_raw(matches: &ArgMatches, data: &mut SfmData) -> anyhow::Result<()> {
    let asked = value(matches, "rawColorInterpretation");
    let profile = match asked.to_ascii_lowercase().as_str() {
        "" | "none" | "librawnowhitebalancing" | "librawwhitebalancing" | "auto" => false,
        "dcplinearprocessing" | "dcpmetadata" => true,
        _ => bail!("unknown RAW color interpretation '{asked}'"),
    };
    let mut found = false;
    for view in data.views.values_mut() {
        if av_image::is_raw(Path::new(&view.image.path)) {
            found = true;
            view.image.metadata.insert(
                "AliceVision:rawColorInterpretation".to_owned(),
                "librawwhitebalancing".to_owned(),
            );
        }
    }
    if found && !asked.eq_ignore_ascii_case("LibRawWhiteBalancing") {
        ensure!(
            !profile || matches.get_one::<bool>("errorOnMissingColorProfile") != Some(&true),
            "color profiles (DCP) are not supported yet, so --rawColorInterpretation {asked} \
             cannot be used; --errorOnMissingColorProfile 0 reads the images with the camera's \
             white balance instead"
        );
        tracing::warn!(
            "--rawColorInterpretation {asked} is not supported: RAW images are read with the \
             camera's white balance (LibRawWhiteBalancing)"
        );
    }
    Ok(())
}

/// Tells what about the cameras is guesswork.
fn report(data: &SfmData, results: &BTreeMap<IndexT, Initialization>) {
    let mut without_metadata = Vec::new();
    let mut resized = Vec::new();
    let mut without_serial = 0;
    let mut unsure = BTreeSet::new();
    let mut unknown = BTreeSet::new();

    for (id, result) in results {
        let Some(view) = data.views.get(id) else {
            continue;
        };
        let image = &view.image;
        let (make, model) = (image.make(), image.model());
        let width = result.intrinsic.sensor_width;
        match result.sensor_origin {
            SensorOrigin::Default if make.is_empty() && model.is_empty() => {
                without_metadata.push(image.path.as_str());
            }
            SensorOrigin::Default => {
                unknown.insert(format!("'{make}' '{model}'"));
            }
            SensorOrigin::DatabaseApprox => {
                unsure.insert(format!("'{make}' '{model}', taken to be {width} mm wide"));
            }
            _ => {}
        }
        if result.serial_is_fallback {
            without_serial += 1;
        }
        if let Some((w, h)) = image.exif_dimensions() {
            let size = (image.width, image.height);
            if size != (w as u64, h as u64) && size != (h as u64, w as u64) {
                resized.push(format!(
                    "{}: {}x{} now, {w}x{h} when taken",
                    image.path, image.width, image.height
                ));
            }
        }
        tracing::debug!(
            "{}: sensor {width} mm from {:?}, focal length from {:?}",
            image.path,
            result.sensor_origin,
            result.focal_origin
        );
    }

    let lines = |items: &mut dyn Iterator<Item = &str>| {
        items
            .map(|item| format!("\n\t- {item}"))
            .collect::<String>()
    };
    if !without_metadata.is_empty() {
        tracing::debug!(
            "no metadata in:{}",
            lines(&mut without_metadata.iter().copied())
        );
    }
    if without_serial > 0 {
        tracing::warn!(
            "{without_serial} image(s) have no serial number to identify the camera or lens. \
             Images of the same model and focal length are taken to come from one device."
        );
    }
    if !unsure.is_empty() {
        tracing::warn!(
            "the sensor database has only similar models; check these:{}",
            lines(&mut unsure.iter().map(String::as_str))
        );
    }
    if !unknown.is_empty() {
        tracing::warn!(
            "these cameras are not in the sensor database, please add them:{}",
            lines(&mut unknown.iter().map(String::as_str))
        );
    }
    if !resized.is_empty() {
        tracing::warn!(
            "resized images:{}",
            lines(&mut resized.iter().map(String::as_str))
        );
    }
}

/// Whether upstream's `LCPdatabase` would find a profile at `path`: a `.lcp`
/// file, or one in the folders below it.
fn has_profiles(path: &Path) -> bool {
    if path.is_file() {
        return path.extension().is_some_and(|e| e == "lcp");
    }
    std::fs::read_dir(path)
        .map(|entries| entries.flatten().any(|e| has_profiles(&e.path())))
        .unwrap_or(false)
}
