//! `aliceVision_panoramaWarping`: draws each image as the panorama shows it.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_image::{
    Attribute, ColorConfig, Storage, color_space, exr_attributes, read_rgba_in, read_spec,
    write_exr_channel, write_exr_rgb,
};
use av_panorama::raster::Raster;
use av_panorama::warp::{Pyramid, TILE, Viewer, suitable_width};
use av_sfmdata::View;
use clap::{Arg, ArgMatches, Command};

use super::storage::StorageType;
use super::warped::{self, Place, get, integer, path_argument, text};

fn command() -> Command {
    Command::new("aliceVision_panoramaWarping")
        .about(
            "Warps the input images in the panorama coordinate system.\n\
             AliceVision panoramaWarping",
        )
        .next_help_heading("Required parameters")
        .arg(path_argument("input", Some('i')).help("SfMData file."))
        .arg(path_argument("output", Some('o')).help("Folder to write the images to."))
        .next_help_heading("Optional parameters")
        .arg(
            integer("panoramaWidth", "0")
                .short('w')
                .help("Width of the panorama in pixels. 0: found from the images."),
        )
        .arg(integer("maxPanoramaWidth", "0").help("Largest width to find. 0: any."))
        .arg(integer("percentUpscale", "50").help("Percentage of pixels that may be enlarged."))
        .arg(
            Arg::new("workingColorSpace")
                .long("workingColorSpace")
                .value_parser(|name: &str| {
                    color_space(name)
                        .ok_or_else(|| "not a color space this program knows".to_owned())
                })
                .default_value("linear")
                .help("Color space of the warped images, as those of panoramaPostProcessing."),
        )
        .arg(warped::storage_argument())
        .arg(integer("rangeStart", "-1").help("First image to compute. -1: all."))
        .arg(integer("rangeSize", "1").help("How many images to compute."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match warp(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn warp(arguments: &ArgMatches) -> anyhow::Result<()> {
    let sfm = warped::load(text(arguments, "input"))?;
    let folder = Path::new(text(arguments, "output"));
    let space: &'static str = get(arguments, "workingColorSpace");
    let storage: StorageType = get(arguments, "storageDataType");
    warped::start_threads(arguments, 0)?;

    let mut views: Vec<&View> = sfm.views.values().collect();
    views.sort_by(|a, b| a.image.path.cmp(&b.image.path));
    let count = views.len();
    let start: i64 = get(arguments, "rangeStart");
    let range = if start == -1 {
        0..count
    } else {
        let size: i64 = get(arguments, "rangeSize");
        ensure!(
            start >= 0 && size >= 0 && start as usize <= count,
            "the range is not one of the {count} images"
        );
        start as usize..(start as usize + size as usize).min(count)
    };

    let mut width: i64 = get(arguments, "panoramaWidth");
    if width <= 0 {
        let enlarged = get::<i64>(arguments, "percentUpscale").clamp(0, 100) as f64 / 100.0;
        let cameras = views
            .iter()
            .filter_map(|view| sfm.camera(view))
            .map(|(camera, pose)| (camera, pose.rotation));
        width = suitable_width(cameras, enlarged)
            .context("no image with a camera to find the panorama's size from")?
            as i64;
        let most: i64 = get(arguments, "maxPanoramaWidth");
        if most > 0 && width > most {
            tracing::info!("the images are fit for a panorama {width} pixels wide");
            width = most;
        }
    }
    ensure!(width >= 2, "the panorama is too small");
    let panorama = (width as usize, width as usize / 2);
    tracing::info!("the panorama has {}x{} pixels", panorama.0, panorama.1);

    let colors = ColorConfig::from_environment()?;
    let progress = av_cli::progress();
    progress.set_total(range.len() as u64);
    for (number, view) in views[range.clone()].iter().enumerate() {
        tracing::info!("[{}/{}] view {}", number + 1, range.len(), view.id);
        if let Some((camera, pose)) = sfm.camera(view) {
            let viewer = Viewer::new(camera, pose.rotation, panorama);
            draw(view, &viewer, panorama, folder, space, storage, &colors)?;
        }
        progress.add(1);
    }
    Ok(())
}

fn draw(
    view: &View,
    viewer: &Viewer,
    panorama: (usize, usize),
    folder: &Path,
    space: &str,
    storage: StorageType,
    colors: &ColorConfig,
) -> anyhow::Result<()> {
    let regions = viewer.regions();
    if regions.is_empty() {
        tracing::warn!("the panorama shows nothing of view {}", view.id);
        return Ok(());
    }
    let path = Path::new(&view.image.path);
    let mut metadata = read_spec(path)?.metadata;
    // As the panorama is turned, the image is.
    metadata.retain(|name, _| !name.eq_ignore_ascii_case("orientation"));
    let mut attributes = exr_attributes(&metadata);
    attributes.insert(
        "AliceVision:tileSize".to_owned(),
        Attribute::Int(TILE as i32),
    );
    attributes.insert(
        "AliceVision:ColorSpace".to_owned(),
        Attribute::Text(space.to_owned()),
    );
    let image = read_rgba_in(path, space, colors)?;
    ensure!(
        (image.width, image.height) == viewer.image_size(),
        "'{}' has {}x{} pixels, but its camera {}x{}",
        view.image.path,
        image.width,
        image.height,
        viewer.image_size().0,
        viewer.image_size().1
    );
    let pyramid = Pyramid::new(Raster::new(image.width, image.height, image.pixels));

    for (number, region) in regions.into_iter().enumerate() {
        let drawn = viewer.draw(&pyramid, &region);
        let size = (region.width as usize, region.height as usize);
        Place { region, panorama }.add_to(&mut attributes);
        let name = format!("{}_{number}", view.id);
        let mut values = drawn.colors.values.into_flattened();
        let kept = storage.prepare(&mut values);
        write_exr_rgb(
            &warped::file(folder, &name, ""),
            size,
            &values,
            kept,
            &attributes,
        )?;
        let weights = &drawn.weights.values;
        let mask: Vec<f32> = weights.iter().map(|&w| f32::from(w >= 0.0)).collect();
        let weights: Vec<f32> = weights.iter().map(|w| w.max(0.0)).collect();
        for (suffix, values) in [("_mask", mask), ("_weight", weights)] {
            let path = warped::file(folder, &name, suffix);
            write_exr_channel(&path, size, &values, Storage::Half, &attributes)?;
        }
    }
    Ok(())
}
