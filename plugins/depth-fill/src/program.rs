//! `depthMapFill`: fills what is missing in measured depth maps with a network's depths.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;

use anyhow::{Context, Result, ensure};
use av_camera::Intrinsic;
use av_mesh::{Camera, Cameras, DepthSimMaps, TileParams};
use clap::{Arg, ArgMatches, Command, value_parser};
use nalgebra::{Matrix3, Vector2, Vector3};
use rayon::prelude::*;

use crate::fill::{Fitted, Image, fit, sample};

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name);
    Command::new("depthMapFill")
        .about("Fills what is missing in depth maps with depths that a network estimated")
        .arg(
            text("input")
                .short('i')
                .required(true)
                .help("SfMData file of the depth maps."),
        )
        .arg(
            text("depthMapsFolder")
                .required(true)
                .help("The measured depth maps, as DepthMapFilter leaves them."),
        )
        .arg(
            text("estimatedInput")
                .required(true)
                .help("SfMData file that the network's depths were estimated from."),
        )
        .arg(
            text("estimatedFolder")
                .required(true)
                .help("The network's depth maps, as DepthAnything3 writes them."),
        )
        .arg(
            text("output")
                .short('o')
                .required(true)
                .help("Output folder for the filled depth maps."),
        )
        .arg(text("imagesFolder").default_value("").help(
            "The images the depth maps were computed from: nothing is filled where their alpha \
             masks them.",
        ))
        .arg(
            text("minViews")
                .value_parser(value_parser!(u32).range(1..=16))
                .default_value("2")
                .help("How many other images have to have a place at the same depth."),
        )
        .arg(
            text("tolerance")
                .value_parser(value_parser!(f64))
                .default_value("1")
                .help("How far off they may have it, in percent of the depth."),
        )
}

/// Runs the program with these arguments, those after its name.
pub fn run(arguments: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), arguments) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    let result = fill(&matches);
    if let Err(error) = &result {
        tracing::error!("{error:#}");
    }
    av_telemetry::finish();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// The name of a view's estimated depth map: the one `depthmapTracksInjecting` looks for too.
fn file_name(view: &av_sfmdata::View) -> String {
    let stem = Path::new(&view.image.path).file_stem().unwrap_or_default();
    format!("depth_{}.exr", stem.to_string_lossy())
}

fn load(path: &str) -> Result<av_sfmdata::SfmData> {
    av_sfmdata::load(Path::new(path))
        .with_context(|| format!("the input SfMData file '{path}' cannot be read"))
}

fn fill(arguments: &ArgMatches) -> Result<()> {
    let text = |name| {
        let value = arguments.get_one::<String>(name);
        value.expect("is required").as_str()
    };
    let [folder, estimated, output] =
        ["depthMapsFolder", "estimatedFolder", "output"].map(|name| Path::new(text(name)));
    let views = *arguments.get_one::<u32>("minViews").expect("has a default") as usize;
    let tolerance: f64 = *arguments.get_one("tolerance").expect("has a default");
    ensure!(tolerance > 0.0, "the tolerance has to be above zero");
    let [reading, fitting, writing] = av_cli::progress().steps([
        ("Read the depth maps", 2.0),
        ("Fit the estimated depths", 2.0),
        ("Fill the depth maps", 4.0),
    ]);
    reading.start();
    let scene = load(text("input"))?;
    let source = load(text("estimatedInput"))?;
    let cameras = Cameras::load_depth_maps(&scene, folder, 1)?.cameras;
    let images_folder = text("imagesFolder");
    // Of each camera, in the same order.
    let masks: Vec<Option<PathBuf>> = if images_folder.is_empty() {
        vec![None; cameras.len()]
    } else {
        (Cameras::load(&scene, Some(Path::new(images_folder)), 1)?.cameras)
            .into_iter()
            .map(|camera| Some(camera.path))
            .collect()
    };
    fs::create_dir_all(output)
        .with_context(|| format!("cannot create the folder '{}'", output.display()))?;
    if cameras.is_empty() {
        tracing::warn!("There are no images with a camera.");
        return Ok(());
    }

    reading.set_total(cameras.len() as u64);
    let images = (cameras.par_iter())
        .map(|camera| {
            let measured = read(folder, camera, "depthMap")?;
            let view = source.views.get(&camera.view).with_context(|| {
                format!(
                    "the scene of the estimated depths has no view {}",
                    camera.view
                )
            })?;
            let path = estimated.join(file_name(view));
            let map = av_image::read_exr_map(&path).context("no estimated depths")?;
            ensure!(
                map.width > 1 && map.height > 1,
                "'{}' is too small",
                path.display()
            );
            let intrinsic = view.intrinsic.and_then(|id| source.intrinsics.get(&id));
            let intrinsic = intrinsic.with_context(|| {
                format!(
                    "the scene of the estimated depths has no camera for view {}",
                    camera.view
                )
            })?;
            let image = image(camera, &measured, &map, intrinsic);
            reading.add(1);
            Ok(image)
        })
        .collect::<Result<Vec<_>>>()?;
    reading.finish();

    fitting.set_total(1000);
    fitting.start();
    let fitted = fit(&images, views, tolerance / 100.0, |share| {
        fitting.set((share * 1000.0) as u64);
    });
    if fitted.is_none() {
        tracing::warn!(
            "No image has enough measured depths to fit the estimated ones to: the depth maps \
             stay as they are."
        );
    }
    fitting.finish();

    writing.set_total(cameras.len() as u64);
    writing.start();
    let one_image = Mutex::new(());
    (cameras.par_iter().enumerate()).try_for_each(|(i, camera)| {
        let fitted = fitted.as_ref().map(|fitted| (&images[i], &fitted[i]));
        let masked = match &masks[i] {
            Some(path) => {
                // The images are large: one at a time.
                let _one = one_image.lock().unwrap_or_else(|e| e.into_inner());
                masked(path, (camera.width as usize, camera.height as usize))?
            }
            None => None,
        };
        one(&scene, folder, output, camera, fitted, masked.as_deref())?;
        writing.add(1);
        anyhow::Ok(())
    })?;
    writing.finish();
    Ok(())
}

/// A map of a view, which has to have the size of its camera.
fn read(folder: &Path, camera: &Camera, kind: &str) -> Result<Vec<f32>> {
    let path = folder.join(format!("{}_{kind}.exr", camera.view));
    let map = av_image::read_exr_map(&path)?;
    ensure!(
        (map.width, map.height) == (camera.width as usize, camera.height as usize),
        "'{}' does not have the size of the view's depth map",
        path.display()
    );
    Ok(map.values)
}

/// From the pixels of a map to those of one of another size: both have the center of the first
/// pixel at zero.
fn resized(from: (usize, usize), to: (usize, usize)) -> Matrix3<f64> {
    let (x, y) = (to.0 as f64 / from.0 as f64, to.1 as f64 / from.1 as f64);
    Matrix3::new(
        x,
        0.0,
        (x - 1.0) / 2.0,
        0.0,
        y,
        (y - 1.0) / 2.0,
        0.0,
        0.0,
        1.0,
    )
}

/// What a view has, at the size of its estimated depths but as its depth map's camera sees it:
/// that one has no distortion, while the photo the network looked at may have.
fn image(camera: &Camera, measured: &[f32], map: &av_image::Map, source: &Intrinsic) -> Image {
    let (width, height) = (map.width, map.height);
    let full = (camera.width as usize, camera.height as usize);
    let to_full = resized((width, height), full);
    let pixel_to_ray = camera.pixel_to_ray * to_full;
    let from_source = resized(
        (source.width as usize, source.height as usize),
        (width, height),
    );
    let (mut near, mut far) = (Vec::new(), Vec::new());
    for i in 0..width * height {
        let pixel = Vector3::new((i % width) as f64, (i / width) as f64, 1.0);
        let ray = pixel_to_ray * pixel;
        let seen = source.project(camera.rotation * ray);
        let seen = from_source * seen.push(1.0);
        // The border's pixels may see a little outside of what the network saw.
        let clamp = |v: f64, size: usize| {
            let last = (size - 1) as f64;
            if (-1.0..=last + 1.0).contains(&v) {
                v.clamp(0.0, last)
            } else {
                -1.0
            }
        };
        let (x, y) = (clamp(seen.x, width), clamp(seen.y, height));
        let depth = sample(&map.values, width, height, x, y);
        far.push(depth.filter(|d| d.is_finite()).unwrap_or(f32::NAN));

        let at = to_full * pixel;
        let nearest = |v: f64, size: usize| (v.round().max(0.0) as usize).min(size - 1);
        let (x, y) = (nearest(at.x, full.0), nearest(at.y, full.1));
        // Depth maps have the distance from the camera, not along its axis.
        let length = camera.ray(Vector2::new(x as f64, y as f64)).norm();
        near.push((f64::from(measured[y * full.0 + x]).max(0.0) / length) as f32);
    }
    Image {
        width,
        height,
        estimated: far,
        measured: near,
        pixel_to_ray,
        to_pixel: resized(full, (width, height)) * camera.calibration * camera.rotation,
        center: camera.center,
    }
}

/// Which pixels of a depth map of this size an image masks; `None` for an image without alpha.
fn masked(path: &Path, size: (usize, usize)) -> Result<Option<Vec<bool>>> {
    /// What `depthMapEstimation` takes for masked.
    const MIN_ALPHA: f32 = 0.9;
    let image = av_image::read_linear(path)?;
    let alpha = |i: usize| image.pixels[4 * i + 3];
    let count = image.width * image.height;
    if (0..count).into_par_iter().all(|i| alpha(i) >= MIN_ALPHA) {
        return Ok(None);
    }
    let from = resized(size, (image.width, image.height));
    let masked = (0..size.0 * size.1).into_par_iter().map(|i| {
        let at = from * Vector3::new((i % size.0) as f64, (i / size.0) as f64, 1.0);
        let nearest = |v: f64, size: usize| (v.round().max(0.0) as usize).min(size - 1);
        let (x, y) = (nearest(at.x, image.width), nearest(at.y, image.height));
        alpha(y * image.width + x) < MIN_ALPHA
    });
    Ok(Some(masked.collect()))
}

/// Fills a view's maps and writes them.
fn one(
    scene: &av_sfmdata::SfmData,
    folder: &Path,
    output: &Path,
    camera: &Camera,
    fitted: Option<(&Image, &Fitted)>,
    masked: Option<&[bool]>,
) -> Result<()> {
    let view = camera.view;
    let mut depth = read(folder, camera, "depthMap")?;
    let mut similarity = read(folder, camera, "simMap")?;
    let measured = depth.iter().filter(|&&d| d > 0.0).count();
    let filled = match fitted {
        Some((image, fitted)) => put(camera, image, fitted, masked, &mut depth, &mut similarity),
        None => 0,
    };
    let share = |count: usize| 100.0 * count as f64 / depth.len().max(1) as f64;
    let error = fitted.and_then(|(_, f)| f.error).map_or_else(
        || "none measured to compare with".to_owned(),
        |e| format!("{:.2} % off the measured ones", 100.0 * e),
    );
    tracing::info!(
        "view {view}: {:.0} % measured, {:.0} % filled; estimated depths {error}",
        share(measured),
        share(filled)
    );
    DepthSimMaps {
        camera,
        metadata: &scene.views[&view].image.metadata,
        tiles: TileParams::default(),
        step: 1,
        depth: &depth,
        similarity: &similarity,
    }
    .write(output, "")?;
    // In how many views each depth was confirmed; `Meshing` reads it.
    let name = format!("{view}_nmodMap.png");
    if folder.join(&name).exists() {
        fs::copy(folder.join(&name), output.join(&name))
            .with_context(|| format!("cannot copy '{name}'"))?;
    }
    Ok(())
}

/// Puts trusted depths where neither this image nor others have any, and says how many. What is masked stays so.
fn put(
    camera: &Camera,
    image: &Image,
    fitted: &Fitted,
    masked: Option<&[bool]>,
    depth: &mut [f32],
    similarity: &mut [f32],
) -> usize {
    let (width, height) = (image.width, image.height);
    let full = (camera.width as usize, camera.height as usize);
    let to_small = resized(full, (width, height));
    (depth.par_chunks_mut(full.0))
        .zip(similarity.par_chunks_mut(full.0))
        .enumerate()
        .map(|(y, (depths, similarities))| {
            let mut count = 0;
            for (x, (depth, similarity)) in depths.iter_mut().zip(similarities).enumerate() {
                let masked = masked.is_some_and(|masked| masked[y * full.0 + x]);
                if *depth > 0.0 || *depth <= -2.0 || masked {
                    continue;
                }
                let at = to_small * Vector3::new(x as f64, y as f64, 1.0);
                let at = (
                    at.x.clamp(0.0, (width - 1) as f64),
                    at.y.clamp(0.0, (height - 1) as f64),
                );
                let (left, top) = (at.0 as usize, at.1 as usize);
                let around = (top..(top + 2).min(height))
                    .flat_map(|y| (left..(left + 2).min(width)).map(move |x| y * width + x));
                if !around
                    .into_iter()
                    .all(|i| fitted.trusted[i] && !fitted.covered[i])
                {
                    continue;
                }
                let Some(z) = sample(&fitted.depth, width, height, at.0, at.1) else {
                    continue;
                };
                *depth =
                    (f64::from(z) * camera.ray(Vector2::new(x as f64, y as f64)).norm()) as f32;
                // As good as a measured one: with the weakest, 1, `Meshing` leaves out large parts of
                // surfaces that have nothing else.
                *similarity = 0.0;
                count += 1;
            }
            count
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_valid() {
        command().debug_assert();
    }

    #[test]
    fn sizes_change_around_the_pixels_centers() {
        let to = resized((100, 50), (400, 200));
        // The first pixel covers the first four, whose middle is 1.5.
        assert_eq!(
            to * Vector3::new(0.0, 0.0, 1.0),
            Vector3::new(1.5, 1.5, 1.0)
        );
        assert_eq!(
            to * Vector3::new(99.0, 49.0, 1.0),
            Vector3::new(397.5, 197.5, 1.0)
        );
    }
}
