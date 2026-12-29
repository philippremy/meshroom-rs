//! `depthAnything3`: the depth of a scene's images, each estimated on its own.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use av_camera::{CameraModel, Intrinsic};
use av_image::{Attribute, ColorConfig, Storage, write_exr_channel};
use clap::{Arg, ArgMatches, Command, value_parser};

use crate::network::{FOCAL, Network};
use crate::picture;

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name);
    Command::new("depthAnything3")
        .about("Estimates the depth of single images with Depth Anything 3")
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
                .help("Output folder for the depth maps."),
        )
        .arg(
            text("modelPath")
                .required(true)
                .help("The folder of the model's file, as Meshroom downloads it."),
        )
        .arg(
            text("resolution")
                .value_parser(value_parser!(u32).range(252..=1008))
                .default_value("504")
                .help("The longer side of the image that the model looks at, in pixels."),
        )
        .arg(
            text("rangeStart")
                .value_parser(value_parser!(i64))
                .default_value("-1")
                .help("The first image; -1 for all."),
        )
        .arg(
            text("rangeSize")
                .value_parser(value_parser!(u32))
                .default_value("1")
                .help("How many images."),
        )
}

/// Runs the program with these arguments, those after its name.
pub fn run(arguments: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), arguments) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    let result = estimate(&matches);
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

fn estimate(arguments: &ArgMatches) -> Result<()> {
    let text = |name| {
        let value = arguments.get_one::<String>(name);
        value.expect("is required").as_str()
    };
    let number = |name| *arguments.get_one::<u32>(name).expect("has a default") as usize;
    let folder = Path::new(text("output"));
    let input = text("input");
    let scene = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;
    let start = *arguments
        .get_one::<i64>("rangeStart")
        .expect("has a default");
    let (skip, take) = match usize::try_from(start) {
        Ok(start) => (start, number("rangeSize")),
        Err(_) => (0, usize::MAX),
    };
    fs::create_dir_all(folder)
        .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;

    // What reads them, `depthmapTracksInjecting`, finds them by this name.
    let file = |view: &av_sfmdata::View| -> PathBuf {
        let stem = Path::new(&view.image.path).file_stem().unwrap_or_default();
        folder.join(format!("depth_{}.exr", stem.to_string_lossy()))
    };
    let mut names = HashSet::new();
    let twice: Vec<_> = (scene.views.values().map(file))
        .filter(|path| !names.insert(path.clone()))
        .collect();
    ensure!(
        twice.is_empty(),
        "{} images have the same name as another, so their depth maps would replace each \
         other, such as '{}'",
        twice.len(),
        twice[0].display()
    );
    let views: Vec<_> = scene.views.values().skip(skip).take(take).collect();
    if views.is_empty() {
        tracing::warn!("There are no images.");
        return Ok(());
    }

    let [load, look] = av_cli::progress().steps([("Load the model", 1.0), ("Estimate", 10.0)]);
    load.start();
    let colors = ColorConfig::from_environment()?;
    let network = Network::load(Path::new(text("modelPath")))?;
    load.finish();

    look.set_total(views.len() as u64);
    look.start();
    for view in views {
        let path = Path::new(&view.image.path);
        let camera = view.intrinsic.and_then(|id| scene.intrinsics.get(&id));
        one(
            &network,
            path,
            camera,
            &file(view),
            number("resolution"),
            &colors,
        )
        .with_context(|| format!("cannot estimate the depth of '{}'", path.display()))?;
        look.add(1);
    }
    look.finish();
    Ok(())
}

/// Estimates the depth of one image.
fn one(
    network: &Network,
    path: &Path,
    camera: Option<&Intrinsic>,
    output: &Path,
    resolution: usize,
    colors: &ColorConfig,
) -> Result<()> {
    let started = std::time::Instant::now();
    let camera = camera.filter(|c| c.width > 0 && c.scale.x > 0.0 && c.scale.y > 0.0);
    ensure!(
        camera.is_none_or(|c| c.model() != CameraModel::Equirectangular),
        "the model does not know images that show all directions"
    );
    let aspect = camera.map_or(1.0, |c| c.scale.y / c.scale.x);
    let picture = picture::read(path, aspect, resolution, colors)?;
    let focal = camera.map(|c| focal(c, picture.small));
    if focal.is_none() {
        tracing::warn!(
            "{}: the focal length is not known, so its depths are not in meters",
            path.display()
        );
    }
    let depth = network.depth(picture.values, picture.orientation.turned(picture.small))?;
    let factor = (focal.unwrap_or(FOCAL) / FOCAL) as f32;
    let depth: Vec<f32> = depth.into_iter().map(|d| d * factor).collect();

    let mut sorted: Vec<f32> = depth.iter().copied().filter(|d| d.is_finite()).collect();
    sorted.sort_unstable_by(f32::total_cmp);
    let at = |share: f64| {
        let index = (sorted.len().saturating_sub(1)) as f64 * share;
        sorted.get(index as usize).copied().unwrap_or(f32::INFINITY)
    };
    tracing::info!(
        "{}: {:.2} to {:.2} m, half of it nearer than {:.2} m; {:.0} % sky, {:.1} s",
        path.display(),
        at(0.0),
        at(1.0),
        at(0.5),
        100.0 * (depth.len() - sorted.len()) as f64 / depth.len().max(1) as f64,
        started.elapsed().as_secs_f64()
    );
    let depth = picture.orientation.as_stored(&depth, picture.small);
    let attributes = BTreeMap::from(
        [
            ("DeepModelName", "DepthAnything3"),
            ("DeepModelVersion", "DA3METRIC-LARGE"),
        ]
        .map(|(name, value)| {
            let name = format!("Meshroom:DepthEstimation:{name}");
            (name, Attribute::Text(value.to_owned()))
        }),
    );
    write_exr_channel(output, picture.small, &depth, Storage::Float, &attributes)?;
    Ok(())
}

/// A camera's focal length in the pixels of its image resized to `small`: the mean of both
/// directions, which differ a little by rounding.
fn focal(camera: &Intrinsic, small: (usize, usize)) -> f64 {
    let x = camera.scale.x * small.0 as f64 / f64::from(camera.width);
    let y = camera.scale.y * small.1 as f64 / f64::from(camera.height);
    (x + y) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_valid() {
        command().debug_assert();
    }

    #[test]
    fn focal_lengths_follow_the_size() {
        let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 4000, 3000);
        camera.scale.x = 3000.0;
        camera.scale.y = 3000.0;
        assert_eq!(focal(&camera, (504, 378)), 378.0);
        // Pixels twice as wide as high: the image was stretched to its true width.
        let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 1000, 1000);
        camera.scale.x = 500.0;
        camera.scale.y = 1000.0;
        assert_eq!(focal(&camera, (504, 252)), 252.0);
    }
}
