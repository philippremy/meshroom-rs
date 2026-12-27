//! `aliceVision_panoramaCompositing`: blends the warped images, in the part of the panorama
//! that each of them shows.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_image::{ColorConfig, exr_attributes, read_exr_labels, read_spec, write_exr_rgba};
use av_panorama::compose::{Images, Layout, Method, Overlay, compose};
use av_panorama::raster::{Raster, Region, Rgb};
use av_sfmdata::SfmData;
use clap::{Arg, ArgMatches, Command};

use super::storage::StorageType;
use super::warped::{self, Place, get, integer, path_argument, text};

fn command() -> Command {
    let choice = |name: &'static str, values: &'static [&'static str]| {
        Arg::new(name)
            .long(name)
            .value_parser(clap::builder::PossibleValuesParser::new(values))
            .ignore_case(true)
    };
    Command::new("aliceVision_panoramaCompositing")
        .about(
            "Performs the panorama stiching of warped images, with an option to use \
             constraints from precomputed seams maps.\nAliceVision panoramaCompositing",
        )
        .next_help_heading("Required parameters")
        .arg(path_argument("input", Some('i')).help("SfMData file of panoramaSeams."))
        .arg(path_argument("warpingFolder", Some('w')).help("Folder with the warped images."))
        .arg(path_argument("output", Some('o')).help("Folder to write the parts to."))
        .arg(
            path_argument("labels", Some('l'))
                .help("Image of the labels, which only multiband looks at."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            choice("compositerType", &["replace", "alpha", "multiband"])
                .short('c')
                .default_value("multiband")
                .help("How to blend the images."),
        )
        .arg(
            integer("forceMinPyramidLevels", "0")
                .short('f')
                .help("For multiband, the least number of levels in the image pyramid."),
        )
        .arg(
            choice("overlayType", &["none", "borders", "seams", "all"])
                .default_value("none")
                .help("What to draw over the panorama."),
        )
        .arg(warped::storage_argument())
        .arg(integer("rangeIteration", "-1").help("Which share to compute. -1: all."))
        .arg(integer("rangeSize", "1").help("How many images a share has."))
        .arg(integer("maxThreads", "1").help("Most threads to use, for the memory. 0: any."))
        .arg(
            av_cli::boolean("useTiling", true)
                .short('n')
                .help("Compute the part of each image on its own."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match compose_all(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

struct Files<'a> {
    sfm: &'a SfmData,
    folder: &'a Path,
    colors: &'a ColorConfig,
}

impl Files<'_> {
    fn path(&self, id: u32, suffix: &str) -> anyhow::Result<std::path::PathBuf> {
        let view = self.sfm.views.get(&id).context("the view is missing")?;
        Ok(warped::file(self.folder, warped::name(view)?, suffix))
    }
}

impl Images for Files<'_> {
    type Error = anyhow::Error;

    fn colors(&self, id: u32) -> anyhow::Result<Raster<Rgb>> {
        warped::read_colors(&self.path(id, "")?, self.colors)
    }

    fn mask(&self, id: u32) -> anyhow::Result<Raster<bool>> {
        let mask = warped::read_map(&self.path(id, "_mask")?)?;
        let values = mask.values.iter().map(|&v| v > 0.0).collect();
        Ok(Raster::new(mask.width, mask.height, values))
    }

    fn weights(&self, id: u32) -> anyhow::Result<Raster<f32>> {
        warped::read_map(&self.path(id, "_weight")?)
    }
}

fn compose_all(arguments: &ArgMatches) -> anyhow::Result<()> {
    let sfm = warped::load(text(arguments, "input"))?;
    let folder = Path::new(text(arguments, "warpingFolder"));
    let output = Path::new(text(arguments, "output"));
    let method = match text(arguments, "compositerType").to_lowercase().as_str() {
        "replace" => Method::Replace,
        "alpha" => Method::Alpha,
        _ => Method::Multiband,
    };
    let overlay = text(arguments, "overlayType").to_lowercase();
    let overlay = Overlay {
        borders: overlay == "borders" || overlay == "all",
        seams: overlay == "seams" || overlay == "all",
    };
    let storage: StorageType = get(arguments, "storageDataType");
    let min_scales: i64 = get(arguments, "forceMinPyramidLevels");
    ensure!(
        (0..=16).contains(&min_scales),
        "--forceMinPyramidLevels has to be from 0 to 16"
    );
    warped::start_threads(
        arguments,
        get::<i64>(arguments, "maxThreads").max(0) as usize,
    )?;

    let views = warped::views(&sfm)?;
    let mut images = Vec::new();
    let mut panorama = None;
    for (view, name) in &views {
        let place = Place::read(&warped::file(folder, name, "_mask"))?;
        panorama = Some(place.panorama);
        images.push((view.id, place.region));
    }
    let panorama = panorama.context("no warped images")?;
    let layout = Layout::new(panorama, images, method, min_scales as u32);

    // The shares are counted in the images there were before some were split up.
    let mut previous = BTreeSet::new();
    for view in sfm.views.values() {
        let id = view.image.metadata.get(warped::PREVIOUS);
        previous.insert(id.context("the scene has to be that of panoramaSeams")?);
    }
    let iteration: i64 = get(arguments, "rangeIteration");
    let parts: Vec<(Region, String)> = if get(arguments, "useTiling") {
        let (count, number) = if iteration == -1 {
            (1, 0)
        } else {
            let size: i64 = get(arguments, "rangeSize");
            ensure!(iteration >= 0 && size > 0, "the range is incorrect");
            (previous.len().div_ceil(size as usize), iteration as usize)
        };
        let share = layout.shares(count).into_iter().nth(number);
        share
            .unwrap_or_default()
            .into_iter()
            .map(|id| {
                let region = layout.region(id).context("the view is missing")?;
                Ok((region, warped::name(&sfm.views[&id])?.to_owned()))
            })
            .collect::<anyhow::Result<_>>()?
    } else if iteration <= 0 {
        vec![(layout.whole(), "panorama".to_owned())]
    } else {
        Vec::new()
    };
    if parts.is_empty() {
        tracing::info!("nothing to compute");
        return Ok(());
    }

    let labels = if method == Method::Multiband {
        let (width, height, values) = read_exr_labels(Path::new(text(arguments, "labels")))?;
        Raster::new(width, height, values)
    } else {
        Raster::default()
    };
    // The images are all described as the first is.
    let (_, first) = views.first().context("no warped images")?;
    let mut attributes = exr_attributes(&read_spec(&warped::file(folder, first, ""))?.metadata);
    let colors = ColorConfig::from_environment()?;
    let files = Files {
        sfm: &sfm,
        folder,
        colors: &colors,
    };
    let progress = av_cli::progress();
    progress.set_total(parts.len() as u64);
    for (number, (region, name)) in parts.iter().enumerate() {
        tracing::info!("[{}/{}] {name}", number + 1, parts.len());
        let mut composed = compose(&layout, region, method, &labels, &files, overlay)?;
        let kept = storage.prepare(composed.values.as_flattened_mut());
        let place = Place {
            region: *region,
            panorama,
        };
        place.add_to(&mut attributes);
        write_exr_rgba(
            &warped::file(output, name, ""),
            (composed.width, composed.height),
            &composed.values,
            kept,
            &attributes,
            None,
        )?;
        progress.add(1);
    }
    Ok(())
}
