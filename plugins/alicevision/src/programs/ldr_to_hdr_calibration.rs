//! `aliceVision_LdrToHdrCalibration`: finds the camera's response from the samples of
//! `LdrToHdrSampling`, and how bright the images are.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_core::IndexT;
use av_hdr::brackets::{Luminance, write_statistics};
use av_hdr::sampling::{Sample, Selection, read};
use av_hdr::{Curve, Function, calibration};
use av_system::progress::Progress;
use clap::{Arg, ArgMatches, Command, value_parser};
use rayon::prelude::*;

use super::hdr::{self, Groups, Method, get};

fn command() -> Command {
    Command::new("aliceVision_LdrToHdrCalibration")
        .about(
            "This program recovers the Camera Response Function (CRF) from samples extracted from \
             LDR images with multi-bracketing.",
        )
        .next_help_heading("Required parameters")
        .arg(
            hdr::required("input")
                .short('i')
                .help("SfMData file input."),
        )
        .arg(hdr::required("response").short('o').help(
            "Output path for the response files: response_<intrinsic>.csv in the same folder.",
        ))
        .arg(hdr::required("luminanceStatistics").help(
            "Files for the luminance statistics, with <INTRINSIC_ID> in the place of the \
             intrinsic.",
        ))
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("samplesFolders")
                .long("samplesFolders")
                .short('f')
                .default_value("")
                .help("Folder of the extracted samples. Not needed for groups of one image."),
        )
        .arg(hdr::method_argument())
        .arg(
            Arg::new("calibrationWeight")
                .long("calibrationWeight")
                .short('w')
                .value_parser(weight)
                .default_value("default")
                .help(
                    "Weight function of the debevec method: default (triangle), gaussian, \
                     triangle, plateau. The other methods have none.",
                ),
        )
        .arg(hdr::brackets_argument())
        .arg(hdr::by_pass_argument())
        .arg(hdr::quantization_argument())
        .arg(hdr::color_space_argument().help("Not used, as upstream."))
        .arg(
            Arg::new("maxTotalPoints")
                .long("maxTotalPoints")
                .value_name("integer")
                .value_parser(value_parser!(u64))
                .default_value("1000000")
                .help("Maximum number of points used from the sampling."),
        )
        .arg(hdr::seed_argument())
}

fn weight(name: &str) -> Result<Function, String> {
    if name.eq_ignore_ascii_case("default") {
        return Ok(Function::Triangle);
    }
    name.parse().map_err(|error| format!("{error}, or default"))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(hdr::on_threads(&matches, || calibrate(&matches)))
}

fn calibrate(arguments: &ArgMatches) -> anyhow::Result<()> {
    let statistics = hdr::path(arguments, "luminanceStatistics");
    ensure!(
        statistics.to_string_lossy().contains("<INTRINSIC_ID>"),
        "Invalid luminance statistics path '{}': missing required token '<INTRINSIC_ID>'.",
        statistics.display()
    );
    let [reading, calibrating] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Calibrate the cameras", 30.0)]);
    reading.start();
    let groups = Groups::load(arguments)?;
    reading.then(&calibrating);
    let cameras: Vec<Progress> = (groups.by_intrinsic.iter())
        .map(|(id, members)| calibrating.step(&format!("Camera {id}"), members.len() as f64))
        .collect();
    for ((&intrinsic, members), progress) in groups.by_intrinsic.iter().zip(&cameras) {
        progress.start();
        let luminances = calibrate_intrinsic(arguments, &groups, intrinsic, members, progress)
            .with_context(|| format!("cannot calibrate the intrinsic {intrinsic}"))?;
        let file = hdr::intrinsic_file(&statistics, "luminanceStatistics", intrinsic, "txt");
        write_statistics(&file, &luminances)?;
        progress.finish();
    }
    Ok(())
}

/// Writes the response of the camera, unless it is not needed, and returns how bright its images
/// are.
fn calibrate_intrinsic(
    arguments: &ArgMatches,
    groups: &Groups,
    intrinsic: IndexT,
    members: &[usize],
    progress: &Progress,
) -> anyhow::Result<Vec<Vec<Luminance>>> {
    // One image alone says nothing about the response, and none are merged with it.
    let single = groups.size == 1;
    let method = match get::<Method>(arguments, "calibrationMethod") {
        _ if single => Method::Linear,
        method => method.of(groups.is_raw(intrinsic)),
    };
    let quantization = hdr::quantization(arguments);
    let folder = hdr::path(arguments, "samplesFolders");
    ensure!(
        single || !folder.as_os_str().is_empty(),
        "A folder with selected samples is required to calibrate the Camera Response Function \
         (CRF) and/or estimate the HDR output exposure level."
    );
    let samples_of = |group: usize| -> anyhow::Result<Vec<Sample>> {
        if single {
            return Ok(Vec::new());
        }
        Ok(read(
            &folder.join(format!("{}_samples.dat", groups.views[group][0])),
        )?)
    };

    let calibrated = !get::<bool>(arguments, "byPass") && method != Method::Linear;
    let share = if calibrated { 1.0 } else { 0.0 };
    let [analyzing, extracting, solving] = progress.steps([
        ("Analyze the samples", 8.0),
        ("Choose the samples", share),
        ("Solve for the response", share),
    ]);
    analyzing.start().set_total(members.len() as u64);
    let mut selection = Selection::new(quantization, hdr::seed(arguments));
    let mut luminances = Vec::new();
    tracing::info!("Analyzing samples for each group.");
    for (index, &group) in members.iter().enumerate() {
        // Upstream checks them here too.
        groups.exposures(group)?;
        let samples = samples_of(group)?;
        if calibrated {
            selection.add(index, &samples);
        }
        luminances.push(luminances_of(&groups.views[group], &samples));
        analyzing.add(1);
    }
    if get(arguments, "byPass") {
        return Ok(luminances);
    }
    let response = if calibrated {
        analyzing.then(&extracting);
        extracting.set_total(members.len() as u64);
        let most: u64 = get(arguments, "maxTotalPoints");
        selection.reduce(most as usize);
        tracing::info!("Extracting samples for each group.");
        let used = members
            .par_iter()
            .enumerate()
            .map(|(index, &group)| {
                let used = selection.used(index, &samples_of(group)?);
                extracting.add(1);
                Ok(used)
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        extracting.then(&solving);
        tracing::info!("Start calibration with the method {method:?}.");
        match method {
            Method::Grossberg => calibration::grossberg(&used, quantization)?,
            Method::Laguerre => calibration::laguerre(&used, quantization)?,
            _ => {
                let function: Function = get(arguments, "calibrationWeight");
                let weight = Curve::weight(function, quantization);
                let mut response = calibration::debevec(&used, &weight, quantization as f32)?;
                response.scale();
                response
            }
        }
    } else {
        Curve::linear(quantization)
    };
    let output = hdr::path(arguments, "response");
    let folder = output.parent().unwrap_or(Path::new(""));
    response.write(&folder.join(format!("response_{intrinsic}.csv")))?;
    Ok(luminances)
}

/// How bright each of a group's images is, in their order.
fn luminances_of(views: &[IndexT], samples: &[Sample]) -> Vec<Luminance> {
    let mut found: BTreeMap<IndexT, Luminance> = views
        .iter()
        .map(|&view| (view, Luminance::unknown(view)))
        .collect();
    for description in samples.iter().flat_map(|s| &s.descriptions) {
        if let Some(luminance) = found.get_mut(&description.view) {
            luminance.add(description.exposure, description.color);
        }
    }
    views.iter().map(|view| found[view]).collect()
}
