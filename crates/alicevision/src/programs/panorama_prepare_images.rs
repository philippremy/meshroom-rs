//! `aliceVision_panoramaPrepareImages`: turns pictures that the camera stored the other way
//! round, as it does when it points up or down, like the rest.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail, ensure};
use av_core::IndexT;
use av_image::{ColorConfig, RgbaImage, Storage, exr_attributes, read_linear_rgba, write_exr_rgb};
use av_sfmdata::{Parts, View};
use clap::{Arg, ArgMatches, Command};
use rayon::prelude::*;

/// The metadata that says how the pixels were turned: LibRaw's `flip`.
const FLIP: &str = "raw:flip";

fn command() -> Command {
    let file = |name: &'static str, short: char| {
        Arg::new(name)
            .long(name)
            .short(short)
            .required(true)
            .value_name("path")
    };
    Command::new("aliceVision_panoramaPrepareImages")
        .about(
            "Prepares images for use in the panorama pipeline by correcting inconsistent \
             orientations caused by the camera being in zenith or nadir position.\n\
             AliceVision panoramaPrepareImages",
        )
        .next_help_heading("Required parameters")
        .arg(file("input", 'i').help("SfMData file."))
        .arg(file("output", 'o').help("SfMData file to write. Turned images go beside it."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(prepare(&matches))
}

/// How many quarters clockwise the pixels were turned from how the sensor has them.
fn quarters(view: &View) -> anyhow::Result<i32> {
    match view.image.metadata.get(FLIP) {
        Some(flip) => match flip.trim() {
            "0" => Ok(0),
            "3" => Ok(2),
            "5" => Ok(3),
            "6" => Ok(1),
            _ => bail!("the '{FLIP}' of '{}' is {flip}", view.image.path),
        },
        // Nothing says, so upright pictures are taken for turned.
        None if view.image.width > view.image.height => Ok(0),
        None => Ok(3),
    }
}

/// The pixels turned clockwise.
fn turned(image: &RgbaImage, quarters: i32) -> (usize, usize, Vec<f32>) {
    let (w, h) = (image.width, image.height);
    let (width, height) = if quarters % 2 == 0 { (w, h) } else { (h, w) };
    let mut values = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let (row, column) = match quarters {
                0 => (y, x),
                1 => (h - 1 - x, y),
                2 => (h - 1 - y, w - 1 - x),
                _ => (x, w - 1 - y),
            };
            values.extend_from_slice(&image.pixels[row * w + column][..3]);
        }
    }
    (width, height, values)
}

fn prepare(arguments: &ArgMatches) -> anyhow::Result<()> {
    let path = |name| arguments.get_one::<String>(name).expect("is required");
    let input = path("input");
    let output = Path::new(path("output"));
    let [reading, turning, writing] = av_cli::progress().steps([
        ("Read the scene", 1.0),
        ("Turn the images", 20.0),
        ("Write the scene", 1.0),
    ]);
    reading.start();
    let mut sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;
    ensure!(!sfm.views.is_empty(), "the scene has no views");

    let sizes: BTreeSet<(u32, u32)> = sfm
        .intrinsics
        .values()
        .map(|c| (c.width.min(c.height), c.width.max(c.height)))
        .collect();
    ensure!(
        sfm.intrinsics.len() <= 2 && sizes.len() <= 1,
        "the images have to be of one camera, but the scene has {} intrinsics{}",
        sfm.intrinsics.len(),
        if sizes.len() > 1 {
            " of different sizes"
        } else {
            ""
        }
    );

    let turns: BTreeMap<IndexT, i32> = sfm
        .views
        .iter()
        .map(|(&id, view)| Ok((id, quarters(view)?)))
        .collect::<anyhow::Result<_>>()?;
    let mut counts = [0usize; 4];
    turns.values().for_each(|&q| counts[q as usize] += 1);
    ensure!(
        sfm.intrinsics.len() < 2 || counts.iter().filter(|&&n| n > 0).count() > 1,
        "the images are of two cameras, not of one that was turned"
    );
    // LibRaw's numbers for 0 to 3 quarters. Of as many, upstream takes the lowest.
    const FLIPS: [i32; 4] = [0, 6, 3, 5];
    let common = (0..4)
        .max_by_key(|&q| (counts[q as usize], -FLIPS[q as usize]))
        .unwrap_or(0);
    let reference: BTreeSet<Option<IndexT>> = (sfm.views.iter())
        .filter(|(id, _)| turns[id] == common)
        .map(|(_, view)| view.intrinsic)
        .collect();
    ensure!(
        reference.len() == 1,
        "the images that are the same way round are of several cameras"
    );
    let reference = reference.into_iter().next().flatten();
    if let Some(reference) = reference {
        sfm.intrinsics.retain(|&id, _| id == reference);
    }

    rayon::ThreadPoolBuilder::new()
        // Whole images are held in memory.
        .num_threads(av_cli::threads(arguments, 0).min(4))
        .build_global()
        .context("cannot start the threads")?;
    let colors = ColorConfig::from_environment()?;
    let folder = output.parent().unwrap_or(Path::new(""));
    let mut taken = BTreeSet::new();
    let mut tasks = Vec::new();
    for (&id, view) in &mut sfm.views {
        if !view.image.metadata.contains_key(FLIP) {
            let flip = FLIPS[turns[&id] as usize].to_string();
            view.image.metadata.insert(FLIP.to_owned(), flip);
        }
        view.intrinsic = reference;
        let quarters = (common - turns[&id]).rem_euclid(4);
        if quarters == 0 {
            continue;
        }
        let stem = Path::new(&view.image.path)
            .file_stem()
            .map_or_else(|| id.to_string(), |s| s.to_string_lossy().into_owned());
        let name = if taken.insert(stem.clone()) {
            format!("{stem}.exr")
        } else {
            format!("{stem}_{id}.exr")
        };
        tasks.push((view, quarters, folder.join(name)));
    }
    tracing::info!("{} images to turn", tasks.len());
    reading.then(&turning);
    turning.set_total(tasks.len() as u64);
    tasks
        .into_par_iter()
        .try_for_each(|(view, quarters, path)| -> anyhow::Result<()> {
            let image = read_linear_rgba(Path::new(&view.image.path), &colors)?;
            let (width, height, values) = turned(&image, quarters);
            let attributes = exr_attributes(&view.image.metadata);
            write_exr_rgb(&path, (width, height), &values, Storage::Half, &attributes)?;
            tracing::info!("'{}' turned to '{}'", view.image.path, path.display());
            view.image.path = path.to_string_lossy().into_owned();
            (view.image.width, view.image.height) = (width as u64, height as u64);
            turning.add(1);
            Ok(())
        })?;
    turning.then(&writing);

    av_sfmdata::save(&sfm, output, Parts::ALL)
        .with_context(|| format!("cannot write '{}'", output.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_turn_clockwise() {
        // 0 1 2
        // 3 4 5
        let image = RgbaImage {
            width: 3,
            height: 2,
            pixels: (0..6).map(|v| [v as f32; 4]).collect(),
        };
        let turn = |quarters| {
            let (width, height, values) = turned(&image, quarters);
            let firsts: Vec<f32> = values.into_iter().step_by(3).collect();
            (width, height, firsts)
        };
        assert_eq!(turn(1), (2, 3, vec![3.0, 0.0, 4.0, 1.0, 5.0, 2.0]));
        assert_eq!(turn(2), (3, 2, vec![5.0, 4.0, 3.0, 2.0, 1.0, 0.0]));
        assert_eq!(turn(3), (2, 3, vec![2.0, 5.0, 1.0, 4.0, 0.0, 3.0]));
    }
}
