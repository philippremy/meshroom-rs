//! `aliceVision_distortionCalibration`: finds the distortion of lenses from the checkerboards in
//! their images.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail, ensure};
use av_calibration::checkerboard::Checkerboards;
use av_calibration::lens::{Settings, calibrate, equivalent_focal, squeeze};
use av_camera::UndistortionKind;
use av_core::IndexT;
use av_sfmdata::{Parts, SfmData, View};
use clap::{Arg, ArgMatches, Command, value_parser};

fn command() -> Command {
    let required = |name: &'static str| Arg::new(name).long(name).required(true);
    Command::new("aliceVision_distortionCalibration")
        .about("AliceVision distortionCalibration")
        .next_help_heading("Required parameters")
        .arg(required("input").short('i').help("SfMData file."))
        .arg(required("checkerboards").help("Folder of the files of checkerboards."))
        .arg(
            required("output")
                .short('o')
                .help("SfMData file to write, with the lenses' distortion."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("undistortionModelName")
                .long("undistortionModelName")
                .value_parser(value_parser!(UndistortionKind))
                .default_value("3deanamorphic4")
                .help("The model to describe the distortion with."),
        )
        .arg(
            av_cli::boolean("handleSqueeze", true)
                .help("Find the squeeze of an anamorphic lens after its distortion."),
        )
        .arg(
            av_cli::boolean("isDesqueezed", false)
                .help("The images already have square pixels again."),
        )
        .arg(
            av_cli::boolean("bestOnly", false)
                .help("Use only the image of each camera with the most corners, not all of them."),
        )
        .arg(
            Arg::new("forcedPixelAspectRatio")
                .long("forcedPixelAspectRatio")
                .value_parser(value_parser!(f64))
                .allow_negative_numbers(true)
                .default_value("0")
                .help("Pixel aspect ratio to use instead of the metadata's, if above 0."),
        )
        .arg(
            av_cli::boolean("lockOpticalCenter", true)
                .help("Keep the centre of the distortion in the middle of the image."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(calibrate_all(&matches))
}

/// The checkerboards of the images that have a file of them, by view.
fn load(sfm: &SfmData, folder: &Path) -> anyhow::Result<BTreeMap<IndexT, Checkerboards>> {
    let mut found = BTreeMap::new();
    for &view in sfm.views.keys() {
        let path = folder.join(format!("checkers_{view}.json"));
        if path.exists() {
            found.insert(view, Checkerboards::read(&path)?);
        }
    }
    Ok(found)
}

/// The pixel aspect ratio that all views have, 1 if their metadata has none.
fn aspect_ratio(views: &[&View]) -> anyhow::Result<f64> {
    let mut ratios = (views.iter()).map(|view| view.image.pixel_aspect_ratio().unwrap_or(1.0));
    let ratio = ratios.next().unwrap_or(1.0);
    ensure!(
        ratios.all(|other| other == ratio),
        "its images have different pixel aspect ratios"
    );
    Ok(ratio)
}

fn calibrate_all(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    let flag = |name| *arguments.get_one::<bool>(name).expect("has a default");
    let forced = *(arguments.get_one::<f64>("forcedPixelAspectRatio")).expect("has a default");
    let kind =
        *(arguments.get_one::<UndistortionKind>("undistortionModelName")).expect("has a default");

    let [reading, calibrating, writing] = av_cli::progress().steps([
        ("Read the scene and the checkerboards", 1.0),
        ("Calibrate the lenses", 10.0),
        ("Write the scene", 1.0),
    ]);
    reading.start();
    let input = text("input");
    let mut sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    let found = load(&sfm, Path::new(text("checkerboards")))?;
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    reading.then(&calibrating);
    calibrating.set_total(sfm.intrinsics.len() as u64);
    let mut calibrated = 0;
    for (&id, camera) in &mut sfm.intrinsics {
        let views: Vec<&View> = (sfm.views.values())
            .filter(|view| view.intrinsic == Some(id))
            .collect();
        let mut boards: Vec<(&View, &Checkerboards)> = (views.iter())
            .filter_map(|&view| Some((view, found.get(&view.id)?)))
            .filter(|(_, found)| !found.boards.is_empty())
            .collect();
        if boards.is_empty() {
            tracing::warn!("Intrinsic {id} has no image with a checkerboard, and stays as it is.");
            calibrating.add(1);
            continue;
        }
        if flag("bestOnly") {
            boards.sort_by(|a, b| b.1.score().total_cmp(&a.1.score()));
            boards.truncate(1);
            tracing::info!("Using '{}' for intrinsic {id}.", boards[0].0.image.path);
        }
        tracing::info!(
            "Calibrating intrinsic {id} from {} images of {}.",
            boards.len(),
            views.len()
        );
        let pixel_aspect = if forced > 0.0 {
            forced
        } else {
            aspect_ratio(&views).with_context(|| format!("intrinsic {id}"))?
        };
        let settings = Settings {
            kind,
            pixel_aspect,
            desqueezed: flag("isDesqueezed"),
            squeeze: flag("handleSqueeze"),
            lock_center: flag("lockOpticalCenter"),
        };
        let boards: Vec<&Checkerboards> = boards.iter().map(|(_, found)| *found).collect();
        let (result, statistics) =
            calibrate(camera, &boards, &settings).with_context(|| format!("intrinsic {id}"))?;
        if statistics.last_decile > 1.0 {
            tracing::warn!("The calibration of intrinsic {id} does not fit its images well.");
        }
        if let Some(focal) = equivalent_focal(&result) {
            tracing::info!("The model's focal length is that of a lens of {focal:.2} mm.");
        }
        if let Some(model) = &result.undistortion {
            tracing::info!("Parameters of {kind}: {:?}", model.params);
            if let Some(squeeze) = squeeze(model)
                && !(0.8..1.25).contains(&squeeze)
            {
                tracing::warn!(
                    "A squeeze of {squeeze:.3} besides that of the pixels is unlikely: the \
                     boards may show too little of it. Use more images, from different angles, or \
                     check the pixel aspect ratio."
                );
            }
            let off = model.offset.norm();
            if off > 0.0 {
                tracing::info!(
                    "The centre of the distortion is {:.2}, {:.2} pixels from that of the image.",
                    model.offset.x,
                    model.offset.y
                );
            }
            // More than 2 % of the image's diagonal, of which the model has half.
            if off > 0.02 * 2.0 * model.diagonal {
                tracing::warn!(
                    "That is far: check the result, or lock the centre (lockOpticalCenter)."
                );
            }
        }
        *camera = result;
        calibrated += 1;
        calibrating.add(1);
    }
    if calibrated == 0 {
        bail!("no camera has an image with a checkerboard");
    }

    calibrating.then(&writing);
    let output = text("output");
    av_sfmdata::save(&sfm, Path::new(output), Parts::ALL)
        .with_context(|| format!("cannot write the SfMData file '{output}'"))
}
