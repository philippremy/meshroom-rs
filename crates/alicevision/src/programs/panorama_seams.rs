//! `aliceVision_panoramaSeams`: which image each pixel of a panorama is taken from.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_core::IndexT;
use av_image::{ColorConfig, Filter, downscale_with, write_exr_labels};
use av_panorama::raster::Raster;
use av_panorama::seams::{GraphCut, NOBODY, Strongest, suitable_levels};
use av_sfmdata::{Parts, SfmData};
use clap::{ArgMatches, Command};
use rayon::prelude::*;

use super::warped::{self, Place, get, integer, path_argument, text};

fn command() -> Command {
    Command::new("aliceVision_panoramaSeams")
        .about(
            "Estimates the ideal path for the transition between images in order to minimize \
             seams artifacts.\nAliceVision panoramaSeams",
        )
        .next_help_heading("Required parameters")
        .arg(path_argument("input", Some('i')).help("SfMData file."))
        .arg(path_argument("warpingFolder", Some('w')).help("Folder with the warped images."))
        .arg(path_argument("output", Some('o')).help("Image of the labels to write."))
        .arg(path_argument("outputSfm", None).help("SfMData file to write."))
        .next_help_heading("Optional parameters")
        .arg(integer("maxWidth", "3000").help("Largest width of the image of the labels."))
        .arg(
            av_cli::boolean("useGraphCut", true)
                .short('g')
                .help("Move the seams to where the images look alike."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(find_seams(&matches))
}

/// Replaces each view by one for each of its warped images.
fn split_views(sfm: &mut SfmData, folder: &Path) -> anyhow::Result<()> {
    let mut found: BTreeMap<IndexT, BTreeMap<u32, String>> = BTreeMap::new();
    let listing = std::fs::read_dir(folder)
        .with_context(|| format!("cannot read the folder '{}'", folder.display()))?;
    for entry in listing {
        let path = entry?.path();
        let is_exr = path.extension().is_some_and(|e| e == "exr");
        let Some(name) = path.file_stem().and_then(|s| s.to_str()).filter(|_| is_exr) else {
            continue;
        };
        if let Some((view, number)) = name.split_once('_')
            && let (Ok(view), Ok(number)) = (view.parse(), number.parse())
        {
            let images = found.entry(view).or_default();
            images.insert(number, name.to_owned());
        }
    }
    for (id, view) in std::mem::take(&mut sfm.views) {
        for (number, name) in found
            .remove(&id)
            .unwrap_or_default()
            .into_values()
            .enumerate()
        {
            let mut part = view.clone();
            let metadata = &mut part.image.metadata;
            for (key, value) in [
                (warped::PREVIOUS, id.to_string()),
                ("AliceVision:imageCounter", number.to_string()),
                (warped::NAME, name),
            ] {
                metadata.insert(key.to_owned(), value);
            }
            let mut identity = part.image.view_identity();
            identity.text(&id.to_string());
            identity.text(&number.to_string());
            part.id = identity.finish_unused(|id| id == NOBODY || sfm.views.contains_key(&id));
            sfm.views.insert(part.id, part);
        }
    }
    Ok(())
}

fn find_seams(arguments: &ArgMatches) -> anyhow::Result<()> {
    let cut: bool = get(arguments, "useGraphCut");
    let share = |weight: f64| if cut { weight } else { 0.0 };
    let [splitting, nearest, reading, cutting, writing] = av_cli::progress().steps([
        ("Read the scene", 4.0),
        ("Find the nearest images", 1.0),
        ("Read the images", share(2.0)),
        ("Move the seams", share(6.0)),
        ("Write the seams", 1.0),
    ]);
    splitting.start();
    let mut sfm = warped::load(text(arguments, "input"))?;
    let folder = Path::new(text(arguments, "warpingFolder"));
    warped::start_threads(arguments, 0)?;

    split_views(&mut sfm, folder)?;
    let output = Path::new(text(arguments, "outputSfm"));
    av_sfmdata::save(&sfm, output, Parts::ALL)
        .with_context(|| format!("cannot write '{}'", output.display()))?;

    let views = warped::views(&sfm)?;
    let places: Vec<Place> = views
        .iter()
        .map(|(_, name)| Place::read(&warped::file(folder, name, "_mask")))
        .collect::<anyhow::Result<_>>()?;
    let panorama = places
        .first()
        .with_context(|| format!("no warped images in '{}'", folder.display()))?
        .panorama;
    ensure!(
        places.iter().all(|p| p.panorama == panorama),
        "the images are not all of one panorama"
    );
    let factor = match get::<i64>(arguments, "maxWidth") {
        most if most > 0 => panorama.0.div_ceil(most as usize),
        _ => 1,
    };
    let (width, height) = (panorama.0 / factor, panorama.1 / factor);
    tracing::info!(
        "{} images in a panorama of {}x{}, with labels of {width}x{height}",
        views.len(),
        panorama.0,
        panorama.1
    );

    let smaller = |image: Raster<f32>| {
        let (values, width, height) = downscale_with(
            &image.values,
            image.width,
            image.height,
            1,
            factor,
            Filter::Lanczos3,
        );
        Raster::new(width, height, values)
    };
    let mask = |name: &str| -> anyhow::Result<Raster<bool>> {
        let shown = smaller(warped::read_map(&warped::file(folder, name, "_mask"))?);
        let values = shown.values.iter().map(|&v| v >= 0.5).collect();
        Ok(Raster::new(shown.width, shown.height, values))
    };
    let offset = |place: &Place| {
        let scaled = |at: i64| at.max(0) as usize / factor;
        (scaled(place.region.left), scaled(place.region.top))
    };

    splitting.then(&nearest);
    nearest.set_total(views.len() as u64);
    let mut strongest = Strongest::new(width, height);
    for (number, ((_, name), place)) in views.iter().zip(&places).enumerate() {
        let weights = smaller(warped::read_map(&warped::file(folder, name, "_weight"))?);
        strongest.add(number as u32, offset(place), &weights, &mask(name)?);
        nearest.add(1);
    }
    let mut labels = strongest.into_labels();
    nearest.then(&reading);

    if cut {
        reading.set_total(views.len() as u64);
        let colors = ColorConfig::from_environment()?;
        let side = |place: &Place| place.region.width.min(place.region.height) as usize / factor;
        let smallest = places.iter().map(side).min().unwrap_or(0);
        let mut graph = GraphCut::new(labels, suitable_levels(smallest));
        for ((_, name), place) in views.iter().zip(&places) {
            let image = warped::read_colors(&warped::file(folder, name, ""), &colors)?;
            let (values, width, height) = downscale_with(
                image.values.as_flattened(),
                image.width,
                image.height,
                3,
                factor,
                Filter::Lanczos3,
            );
            let image = Raster::new(width, height, values.as_chunks::<3>().0.to_vec());
            let (left, top) = offset(place);
            graph.add((left as i64, top as i64), &image, &mask(name)?);
            reading.add(1);
        }
        reading.then(&cutting);
        labels = graph.run(&cutting);
    }
    cutting.then(&writing);

    // From numbers in the list of views to their identifiers.
    labels.values.par_iter_mut().for_each(|label| {
        if let Some((view, _)) = views.get(*label as usize) {
            *label = view.id;
        }
    });
    let path = Path::new(text(arguments, "output"));
    write_exr_labels(path, (width, height), labels.values)?;
    Ok(())
}
