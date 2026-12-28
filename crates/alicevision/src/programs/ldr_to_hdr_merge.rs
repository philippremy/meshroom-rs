//! `aliceVision_LdrToHdrMerge`: merges groups of images with different exposures into HDR images.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_core::IndexT;
use av_hdr::brackets::best_exposed;
use av_hdr::{Curve, Function, Highlights, MergeOptions, correct_highlights, merge};
use av_image::{Attribute, ColorConfig, exr_attributes, write_exr_rgb};
use av_sfmdata::{Parts, SfmData, View};
use clap::{Arg, ArgMatches, Command, value_parser};

use super::hdr::{self, Groups, get};
use super::storage::StorageType;

fn command() -> Command {
    let number = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("number")
            .value_parser(value_parser!(f64))
            .default_value(default)
    };
    Command::new("aliceVision_LdrToHdrMerge")
        .about("This program merges LDR images into HDR images.")
        .next_help_heading("Required parameters")
        .arg(
            hdr::required("input")
                .short('i')
                .help("SfMData file input."),
        )
        .arg(hdr::required("luminanceStatistics").help("Path to the luminance statistics files."))
        .arg(hdr::required("response").help("Input path for the response files."))
        .arg(
            hdr::required("outSfMData")
                .short('o')
                .help("SfMData file output. The images are written to its folder."),
        )
        .next_help_heading("Optional parameters")
        .arg(hdr::brackets_argument())
        .arg(hdr::by_pass_argument())
        .arg(av_cli::boolean("keepSourceImageName", false).help(
            "Use the filename of the input image selected as the central image for the output \
             image filename.",
        ))
        .arg(hdr::quantization_argument())
        .arg(hdr::color_space_argument())
        .arg(
            Arg::new("fusionWeight")
                .long("fusionWeight")
                .short('W')
                .value_parser(value_parser!(Function))
                .default_value("gaussian")
                .help(
                    "Weight function used to fuse all the LDR images together (gaussian, \
                     triangle, plateau).",
                ),
        )
        .arg(
            Arg::new("offsetRefBracketIndex")
                .long("offsetRefBracketIndex")
                .value_name("integer")
                .value_parser(value_parser!(i64))
                .allow_negative_numbers(true)
                .default_value("1000")
                .help(
                    "Zero to use the center bracket. +N to use a more exposed bracket or -N to \
                     use a less exposed bracket. Beyond the brackets, the one that fits \
                     meanTargetedLumaForMerging best is used.",
                ),
        )
        .arg(number("meanTargetedLumaForMerging", "0.4").help(
            "Mean expected luminance after merging step when the input LDR images are decoded in \
             the sRGB color space. Must be in the range [0, 1].",
        ))
        .arg(
            number("minSignificantValue", "0.05").help(
                "Minimum channel input value to be considered in advanced pixelwise merging.",
            ),
        )
        .arg(
            number("maxSignificantValue", "0.995").help(
                "Maximum channel input value to be considered in advanced pixelwise merging.",
            ),
        )
        .arg(
            av_cli::boolean("computeLightMasks", false)
                .help("Compute masks of dark and high lights and missing mid lights info."),
        )
        .arg(number("highlightTargetLux", "120000").help("Highlights maximum luminance."))
        .arg(number("highlightCorrectionFactor", "0").help(
            "Float value between 0 and 1 to correct clamped highlights in dynamic range: use 0 \
             for no correction, 1 for full correction to maxLuminance.",
        ))
        .arg(
            Arg::new("storageDataType")
                .long("storageDataType")
                .value_parser(StorageType::parse)
                .default_value("float")
                .help("Storage data type: float, half, halfFinite, auto."),
        )
        .args(hdr::range_arguments())
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(hdr::on_threads(&matches, || merge_groups(&matches)))
}

fn merge_groups(arguments: &ArgMatches) -> anyhow::Result<()> {
    let output = hdr::path(arguments, "outSfMData");
    let folder = output.parent().unwrap_or(Path::new(""));
    let [reading, merging] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Merge the images", 30.0)]);
    reading.start();
    let groups = Groups::load(arguments)?;
    let by_pass = get(arguments, "byPass") || groups.size == 1;
    let references = groups
        .by_intrinsic
        .iter()
        .map(|(&id, members)| {
            Ok((
                id,
                reference(arguments, &groups, id, members.len(), by_pass)?,
            ))
        })
        .collect::<anyhow::Result<BTreeMap<IndexT, usize>>>()?;

    // The images in upstream's order: all of an intrinsic, then those of the next.
    let mut merged = Vec::new();
    let mut paths = BTreeSet::new();
    for (&intrinsic, members) in &groups.by_intrinsic {
        for &group in members {
            let target = groups.view(groups.views[group][references[&intrinsic]]);
            let keep: bool = get(arguments, "keepSourceImageName");
            let stem = keep
                .then(|| Path::new(&target.image.path).file_stem())
                .flatten()
                .map(|stem| stem.to_string_lossy().into_owned());
            let path = folder.join(match &stem {
                Some(stem) => format!("{stem}.exr"),
                None => format!("hdr_{:04}.exr", merged.len()),
            });
            ensure!(
                by_pass || paths.insert(path.clone()),
                "several HDR images would be written to '{}': do not keep the names of the images",
                path.display()
            );
            merged.push(Job {
                intrinsic,
                group,
                reference: references[&intrinsic],
                target,
                path,
                stem,
                space: groups.color_space(arguments, intrinsic),
            });
        }
    }

    let range = hdr::range(arguments, merged.len())?;
    if range.start == 0 {
        av_sfmdata::save(
            &output_scene(&groups, &merged, by_pass),
            &output,
            Parts::ALL,
        )
        .with_context(|| format!("Cannot save output SfMData file at '{}'.", output.display()))?;
    }
    if by_pass {
        tracing::info!("Bypass enabled, nothing to compute.");
        return Ok(());
    }

    let colors = ColorConfig::from_environment()?;
    reading.then(&merging);
    merging.set_total(range.len() as u64);
    let mut responses: BTreeMap<IndexT, Curve> = BTreeMap::new();
    for (position, job) in merged.iter().enumerate() {
        if !range.contains(&position) {
            continue;
        }
        let response = match responses.entry(job.intrinsic) {
            Entry::Occupied(read) => read.into_mut(),
            Entry::Vacant(place) => {
                let path = hdr::path(arguments, "response");
                let file = hdr::intrinsic_file(&path, "response", job.intrinsic, "csv");
                place.insert(Curve::read(&file)?)
            }
        };
        write_merged(arguments, &groups, job, position, response, &colors)?;
        merging.add(1);
    }
    Ok(())
}

/// One HDR image to make.
struct Job<'a> {
    intrinsic: IndexT,
    group: usize,
    /// The place in the group of the image that gives the HDR image its exposure, and that image.
    reference: usize,
    target: &'a View,
    path: PathBuf,
    /// The name it keeps.
    stem: Option<String>,
    space: &'static str,
}

impl Job<'_> {
    /// The merged image is linear, so what was in sRGB no longer is.
    fn merged_space(&self) -> &'static str {
        match self.space {
            "srgb" => "linear",
            space => space,
        }
    }
}

/// Which image of an intrinsic's groups gives the HDR images their exposure.
fn reference(
    arguments: &ArgMatches,
    groups: &Groups,
    intrinsic: IndexT,
    count: usize,
    by_pass: bool,
) -> anyhow::Result<usize> {
    let middle = groups.size / 2;
    let offset: i64 = get(arguments, "offsetRefBracketIndex");
    let chosen = (middle as i64).saturating_add(offset);
    if (0..groups.size as i64).contains(&chosen) {
        return Ok(chosen as usize);
    }
    if groups.size == 1 {
        return Ok(0);
    }
    let file = hdr::intrinsic_file(
        &hdr::path(arguments, "luminanceStatistics"),
        "luminanceStatistics",
        intrinsic,
        "txt",
    );
    // Without a calibration there may be none.
    if by_pass && !file.is_file() {
        return Ok(middle);
    }
    // The option is about sRGB, and the statistics about the working color space.
    let mut luminance: f64 = get(arguments, "meanTargetedLumaForMerging");
    if groups.color_space(arguments, intrinsic) != "srgb" {
        luminance = ((luminance + 0.055) / 1.055).powf(2.2);
    }
    let found = best_exposed(&file, count, groups.size, luminance)
        .context("the luminance statistics are needed to select the exposure of the HDR images")?;
    tracing::info!(
        "offsetRefBracketIndex parameter automatically set to {}.",
        found as i64 - middle as i64
    );
    Ok(found)
}

/// The scene with the HDR images as its views, and the images they are made of as ancestors.
fn output_scene(groups: &Groups, jobs: &[Job], by_pass: bool) -> SfmData {
    let mut scene = SfmData {
        intrinsics: groups.scene.intrinsics.clone(),
        rigs: groups.scene.rigs.clone(),
        ..SfmData::default()
    };
    for job in jobs {
        let mut view = job.target.clone();
        let views = &groups.views[job.group];
        if views.len() > 1 {
            view.ancestors.extend(views);
        }
        if !by_pass {
            view.image.path = job.path.to_string_lossy().into_owned();
            view.image.metadata.insert(
                "AliceVision:ColorSpace".to_owned(),
                job.merged_space().to_owned(),
            );
        }
        scene.views.insert(view.id, view);
        for &id in views {
            scene.ancestors.insert(id, groups.view(id).image.clone());
        }
    }
    scene
}

fn write_merged(
    arguments: &ArgMatches,
    groups: &Groups,
    job: &Job,
    position: usize,
    response: &Curve,
    colors: &ColorConfig,
) -> anyhow::Result<()> {
    let exposures = groups.exposures(job.group)?;
    let images = groups.read_images(job.group, job.space, colors)?;
    let pixels: Vec<&[[f32; 3]]> = images.pixels.iter().map(Vec::as_slice).collect();
    let weight = Curve::weight(get(arguments, "fusionWeight"), hdr::quantization(arguments));
    let options = MergeOptions {
        min_significant: get(arguments, "minSignificantValue"),
        max_significant: get(arguments, "maxSignificantValue"),
        reference: job.reference,
        reference_exposure: exposures[job.reference],
        light_masks: get(arguments, "computeLightMasks"),
    };
    let mut merged = merge(&pixels, &exposures, &weight, response, &options);
    let highlights = Highlights {
        factor: get::<f64>(arguments, "highlightCorrectionFactor") as f32,
        lux: get::<f64>(arguments, "highlightTargetLux") as f32,
    };
    if highlights.factor > 0.0 {
        let exposure = options.reference_exposure;
        correct_highlights(
            &mut merged.radiance,
            pixels[0],
            images.size,
            exposure,
            highlights,
        );
    }

    let metadata = job
        .target
        .image
        .metadata
        .iter()
        .map(|(name, value)| {
            // What the RAW file said is no longer about this file.
            let name = match name.strip_prefix("raw") {
                Some(_) => format!("AliceVision:{name}"),
                None => name.clone(),
            };
            (name, value.clone())
        })
        .collect();
    let mut attributes = exr_attributes(&metadata);
    let mut set = |name: &str, value: &str| {
        attributes.insert(name.to_owned(), Attribute::Text(value.to_owned()));
    };
    set("AliceVision:ColorSpace", job.merged_space());
    let storage: StorageType = get(arguments, "storageDataType");
    set("AliceVision:storageDataType", storage.name());
    let values = merged.radiance.as_flattened_mut();
    let storage = storage.prepare(values);
    tracing::info!("Write {}", job.path.display());
    write_exr_rgb(&job.path, images.size, values, storage, &attributes)?;

    if let Some(masks) = &merged.masks {
        let linear = Attribute::Text("linear".to_owned());
        let attributes = BTreeMap::from([("AliceVision:ColorSpace".to_owned(), linear)]);
        for (name, mask) in [
            ("lowLight", &masks.low),
            ("highLight", &masks.high),
            ("noMidLight", &masks.no_mid),
        ] {
            let path = job.path.with_file_name(match &job.stem {
                Some(stem) => format!("{stem}_{name}.exr"),
                None => format!("hdrMask_{name}_{position:04}.exr"),
            });
            let storage = av_image::Storage::Half;
            write_exr_rgb(
                &path,
                images.size,
                mask.as_flattened(),
                storage,
                &attributes,
            )?;
        }
    }
    Ok(())
}
