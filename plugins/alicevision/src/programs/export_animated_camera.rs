//! `aliceVision_exportAnimatedCamera`: the cameras of a scene as animated cameras in an
//! Alembic file, with their images without distortion and maps to apply it.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_camera::{Intrinsic, Projection};
use av_core::IndexT;
use av_image::{
    Attribute, ColorConfig, RgbaImage, Storage, Windows, contains, exr_attributes,
    read_linear_rgba, read_spec, sample_linear, write_exr_rgb, write_exr_rgba, write_rgb8,
};
use av_sfmdata::{SfmData, View};
use clap::{Arg, ArgMatches, Command, value_parser};
use nalgebra::Vector2;
use rayon::prelude::*;

use super::animation::{Cameras, filter_regex};

const HALF_MAX: f32 = 65504.0;

fn command() -> Command {
    Command::new("aliceVision_exportAnimatedCamera")
        .about("AliceVision exportAnimatedCamera")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("SfMData file containing a complete SfM."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("Output folder."),
        )
        .next_help_heading("Optional parameters")
        .arg(av_cli::boolean("exportUndistortedImages", false).help(
            "Export undistorted images for the animated camera(s).\n\
                 If false, animated camera(s) exported with original frame paths.",
        ))
        .arg(av_cli::boolean("exportFullROD", false).help(
            "Export undistorted images with the full Region of Definition (RoD). Only supported \
             by the EXR image file format.",
        ))
        .arg(av_cli::boolean("exportSTMaps", false).help(
            "Export ST Maps in exr format to apply distort/undistort transformations in a \
             compositing software.",
        ))
        .arg(
            av_cli::boolean("correctPrincipalPoint", true)
                .help("Apply an offset to correct the position of the principal point."),
        )
        .arg(
            Arg::new("viewFilter")
                .long("viewFilter")
                .default_value("")
                .help(
                    "Select the cameras to export using an expression based on the image \
                     filepath. Export all cameras if empty.",
                ),
        )
        .arg(
            Arg::new("sfmDataFilter")
                .long("sfmDataFilter")
                .default_value("")
                .help(
                    "Filter out cameras from the export if they are part of this SfMData. \
                     Export all cameras if empty.",
                ),
        )
        .arg(
            Arg::new("undistortedImageType")
                .long("undistortedImageType")
                .default_value("jpg")
                .help("Image file type for the undistorted images: jpg, png or exr."),
        )
        .arg(
            Arg::new("frameRate")
                .long("frameRate")
                .value_parser(value_parser!(f64))
                .default_value("24")
                .help("Define the camera's Frames per seconds."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(export(&matches))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImageType {
    Jpg,
    Png,
    Exr,
}

impl ImageType {
    fn parse(name: &str) -> anyhow::Result<Self> {
        match name.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => Ok(Self::Jpg),
            "png" => Ok(Self::Png),
            "exr" => Ok(Self::Exr),
            other => {
                bail!("the image file type '{other}' is not supported yet: use jpg, png or exr")
            }
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Jpg => "jpg",
            Self::Png => "png",
            Self::Exr => "exr",
        }
    }
}

/// A pixel range of the undistorted image, in whole pixels.
#[derive(Clone, Copy)]
struct Rod {
    x_begin: i32,
    x_end: i32,
    y_begin: i32,
    y_end: i32,
}

fn distorted(camera: &Intrinsic, pixel: Vector2<f64>) -> Vector2<f64> {
    camera.camera_to_image(camera.add_distortion(camera.image_to_camera(pixel)))
}

/// How far the principal point is from the middle of the image, for the cameras that have one
/// to correct.
fn principal_point_correction(camera: &Intrinsic) -> Vector2<f64> {
    if matches!(camera.projection, Projection::Pinhole) {
        let center = Vector2::new(
            f64::from(camera.width) * 0.5,
            f64::from(camera.height) * 0.5,
        );
        camera.principal_point() - center
    } else {
        Vector2::zeros()
    }
}

/// The part of the undistorted image that has pixels of the distorted one.
fn region_of_definition(camera: &Intrinsic, correct_principal_point: bool) -> Rod {
    let (w, h) = (f64::from(camera.width), f64::from(camera.height));
    let center = Vector2::new(w * 0.5, h * 0.5);
    let correction = principal_point_correction(camera);
    let optical = center + correction;
    let points = [
        Vector2::new(0.0, 0.0),
        Vector2::new(w - 1.0, 0.0),
        Vector2::new(0.0, h - 1.0),
        Vector2::new(w - 1.0, h - 1.0),
        Vector2::new(optical.x, 0.0),
        Vector2::new(optical.x, h - 1.0),
        Vector2::new(0.0, optical.y),
        Vector2::new(w - 1.0, optical.y),
    ]
    .map(|p| camera.undistorted_pixel(p));
    let range = |value: fn(&Vector2<f64>) -> f64| {
        let (low, high) = points
            .iter()
            .map(value)
            .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
        (low.round() as i32, high.round() as i32)
    };
    let (x_min, x_max) = range(|p| p.x);
    let (y_min, y_max) = range(|p| p.y);
    let mut rod = Rod {
        x_begin: x_min,
        x_end: x_max + 1,
        y_begin: y_min,
        y_end: y_max + 1,
    };
    if correct_principal_point {
        // An integer minus a real, as the region of a C++ image is.
        let shift = |v: i32, c: f64| (f64::from(v) - c) as i32;
        rod.x_begin = shift(rod.x_begin, correction.x);
        rod.x_end = shift(rod.x_end, correction.x);
        rod.y_begin = shift(rod.y_begin, correction.y);
        rod.y_end = shift(rod.y_end, correction.y);
    }
    rod
}

/// The image without the distortion of its camera, over `window` of the undistorted one.
pub(super) fn undistort(
    image: &RgbaImage,
    camera: &Intrinsic,
    correct_principal_point: bool,
    origin: (i32, i32),
    size: (usize, usize),
) -> Vec<[f32; 4]> {
    let correction = if correct_principal_point {
        principal_point_correction(camera)
    } else {
        Vector2::zeros()
    };
    // Sampled one by one with the linear sampler of the image library, not resampled.
    let (width, height) = (image.width, image.height);
    let mut output = vec![[0.0, 0.0, 0.0, 1.0]; size.0 * size.1];
    output
        .par_chunks_mut(size.0.max(1))
        .enumerate()
        .for_each(|(y, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let pixel = Vector2::new(
                    f64::from(x as i32 + origin.0),
                    f64::from(y as i32 + origin.1),
                );
                let seen = distorted(camera, pixel + correction);
                if contains(width, height, seen.y, seen.x) {
                    *out =
                        sample_linear(&image.pixels, width, height, seen.y as f32, seen.x as f32);
                }
            }
        });
    output
}

pub(super) fn is_valid(camera: &Intrinsic) -> bool {
    camera.scale.x != 0.0 && camera.scale.y != 0.0
}

struct Output<'a> {
    folder: &'a Path,
    kind: ImageType,
    colors: &'a ColorConfig,
    correct_principal_point: bool,
    full_rod: bool,
}

fn undistorted_path(output: &Output<'_>, view: &View) -> PathBuf {
    let stem = Path::new(&view.image.path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    output.folder.join(format!(
        "{}_{stem}.{}",
        view.intrinsic.unwrap_or(av_core::UNDEFINED_INDEX),
        output.kind.extension()
    ))
}

fn write_undistorted(
    output: &Output<'_>,
    view: &View,
    camera: Option<&Intrinsic>,
) -> anyhow::Result<()> {
    let source = Path::new(&view.image.path);
    let destination = undistorted_path(output, view);
    let image = read_linear_rgba(source, output.colors)
        .with_context(|| format!("impossible to read the image '{}'", source.display()))?;
    let mut metadata = read_spec(source)
        .with_context(|| format!("impossible to read the metadata of '{}'", source.display()))?
        .metadata;
    metadata.insert("AliceVision:ColorSpace".to_owned(), "linear".to_owned());

    let (mut pixels, size, windows) = match camera {
        Some(camera) if is_valid(camera) && camera.has_distortion() => {
            if output.full_rod {
                let rod = region_of_definition(camera, output.correct_principal_point);
                let size = (
                    (rod.x_end - rod.x_begin) as usize,
                    (rod.y_end - rod.y_begin) as usize,
                );
                let pixels = undistort(
                    &image,
                    camera,
                    output.correct_principal_point,
                    (rod.x_begin, rod.y_begin),
                    size,
                );
                let windows = Windows {
                    data_origin: (0, 0),
                    display_origin: (-rod.x_begin, -rod.y_begin),
                    display_size: (camera.width as usize, camera.height as usize),
                };
                (pixels, size, Some(windows))
            } else {
                let size = (image.width, image.height);
                let pixels =
                    undistort(&image, camera, output.correct_principal_point, (0, 0), size);
                (pixels, size, None)
            }
        }
        other => {
            match other {
                None => tracing::error!(
                    "One camera intrinsic is undefined (intrinsic Id: {:?}, view Id: {})",
                    view.intrinsic,
                    view.id
                ),
                Some(camera) if !is_valid(camera) => tracing::error!(
                    "One camera intrinsic is not valid (intrinsic Id: {:?}, view Id: {})",
                    view.intrinsic,
                    view.id
                ),
                Some(_) => {}
            }
            // No distortion: the image is copied.
            ((image.pixels.clone()), (image.width, image.height), None)
        }
    };

    match output.kind {
        ImageType::Exr => {
            // Half precision, with what does not fit it held at its limits.
            pixels.par_iter_mut().for_each(|p| {
                p.iter_mut().for_each(|v| *v = v.clamp(-HALF_MAX, HALF_MAX));
            });
            let attributes = exr_attributes(&metadata);
            let mut attributes = attributes;
            for name in ["ExposureTime", "FNumber", "XResolution"] {
                if let Some(value) = metadata.get(name).and_then(|v| v.parse::<f32>().ok()) {
                    attributes.insert(name.to_owned(), Attribute::Float(value));
                }
            }
            write_exr_rgba(
                &destination,
                size,
                &pixels,
                Storage::Half,
                &attributes,
                windows,
            )
        }
        ImageType::Jpg | ImageType::Png => {
            let mut values: Vec<f32> = pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            output.colors.convert_rgb(
                &destination,
                "linear",
                "sRGB",
                size.0,
                size.1,
                &mut values,
            )?;
            write_rgb8(&destination, size, &values)
        }
    }
    .with_context(|| format!("impossible to write the image '{}'", destination.display()))
}

/// The maps that distort and undistort the image of a camera, as the texture coordinates a
/// compositing program samples with.
fn write_st_maps(
    folder: &Path,
    id: IndexT,
    camera: &Intrinsic,
    correct_principal_point: bool,
) -> anyhow::Result<()> {
    let (w, h) = (camera.width as usize, camera.height as usize);
    let correction = if correct_principal_point {
        principal_point_correction(camera)
    } else {
        Vector2::zeros()
    };
    tracing::debug!("ppCorrection:{};{}", correction.x, correction.y);
    let map = |name: &str, mapped: &(dyn Fn(Vector2<f64>) -> Vector2<f64> + Sync)| {
        let mut values = vec![0.0f32; w * h * 3];
        values
            .par_chunks_mut((w * 3).max(1))
            .enumerate()
            .for_each(|(y, row)| {
                for (x, out) in row.chunks_mut(3).enumerate() {
                    let p = mapped(Vector2::new(x as f64, y as f64));
                    out[0] = (p.x / (w as f64 - 1.0)) as f32;
                    out[1] = ((h as f64 - 1.0 - p.y) / (h as f64 - 1.0)) as f32;
                }
            });
        let path = folder.join(format!("{id}_STMap_{name}.exr"));
        write_exr_rgb(&path, (w, h), &values, Storage::Float, &Default::default())
            .with_context(|| format!("impossible to write the image '{}'", path.display()))
    };
    map("Undistort", &|p| distorted(camera, p) + correction)?;
    map("Distort", &|p| camera.undistorted_pixel(p) - correction)
}

fn export(matches: &ArgMatches) -> anyhow::Result<()> {
    let flag = |name| matches.get_one::<bool>(name) == Some(&true);
    let text = |name| {
        matches
            .get_one::<String>(name)
            .expect("has a default")
            .as_str()
    };
    let input = matches.get_one::<PathBuf>("input").expect("required");
    let folder = matches.get_one::<PathBuf>("output").expect("required");
    let frame_rate = *matches.get_one::<f64>("frameRate").expect("has a default");
    let (undistorted, full_rod, st_maps) = (
        flag("exportUndistortedImages"),
        flag("exportFullROD"),
        flag("exportSTMaps"),
    );
    let correct_principal_point = flag("correctPrincipalPoint");

    let kind = ImageType::parse(text("undistortedImageType"))?;
    if full_rod && kind != ImageType::Exr {
        bail!(
            "Export full RoD (Region Of Definition) is only possible in EXR file format and not in '{}'.",
            kind.extension()
        );
    }

    let share = |asked: bool, weight: f64| if asked { weight } else { 0.0 };
    let [reading, mapping, undistorting, writing] = av_cli::progress().steps([
        ("Read the scene", 1.0),
        ("Write the distortion maps", share(st_maps, 5.0)),
        ("Undistort the images", share(undistorted, 30.0)),
        ("Write the cameras", 1.0),
    ]);
    reading.start();
    let data = av_sfmdata::load(input).with_context(|| {
        format!(
            "The input SfMData file '{}' cannot be read.",
            input.display()
        )
    })?;
    if data.views.is_empty() {
        bail!("The input SfMData file '{}' is empty.", input.display());
    }
    let filter_path = text("sfmDataFilter");
    let excluded: BTreeSet<IndexT> = if filter_path.is_empty() {
        BTreeSet::new()
    } else {
        av_sfmdata::load(Path::new(filter_path))
            .with_context(|| {
                format!("The input filter SfMData file '{filter_path}' cannot be read.")
            })?
            .views
            .keys()
            .copied()
            .collect()
    };
    let view_filter = match text("viewFilter") {
        "" => None,
        filter => Some(filter_regex(filter)?),
    };

    let started = std::time::Instant::now();
    // The views and, of those with a camera, the intrinsics to export.
    let mut exported: Vec<IndexT> = Vec::new();
    let mut intrinsics: BTreeSet<IndexT> = BTreeSet::new();
    for (&id, view) in &data.views {
        if view_filter
            .as_ref()
            .is_some_and(|f| !f.is_match(&view.image.path))
            || excluded.contains(&id)
        {
            continue;
        }
        exported.push(id);
        if data.is_pose_and_intrinsic_defined(view)
            && let Some(intrinsic) = view.intrinsic
        {
            intrinsics.insert(intrinsic);
        }
    }

    fs::create_dir_all(folder).with_context(|| format!("cannot create '{}'", folder.display()))?;
    let undistort_folder = folder.join("undistort");
    if undistorted || st_maps {
        fs::create_dir_all(&undistort_folder)
            .with_context(|| format!("cannot create '{}'", undistort_folder.display()))?;
    }

    reading.then(&mapping);
    if st_maps {
        mapping.set_total(intrinsics.len() as u64);
        for &id in &intrinsics {
            write_st_maps(
                &undistort_folder,
                id,
                &data.intrinsics[&id],
                correct_principal_point,
            )?;
            mapping.add(1);
        }
    }
    mapping.then(&undistorting);

    let colors = ColorConfig::from_environment()?;
    let output = Output {
        folder: &undistort_folder,
        kind,
        colors: &colors,
        correct_principal_point,
        full_rod,
    };
    if undistorted {
        tracing::info!("Build animated camera(s)...");
        undistorting.set_total(exported.len() as u64);
        for &id in &exported {
            let view = &data.views[&id];
            write_undistorted(
                &output,
                view,
                view.intrinsic.and_then(|i| data.intrinsics.get(&i)),
            )?;
            undistorting.add(1);
        }
    }
    undistorting.then(&writing);

    let exported: BTreeSet<IndexT> = exported.into_iter().collect();
    // Equidistant cameras have no animated form: upstream does not look before it casts.
    let pinhole = |view: &View| {
        let pinhole = view
            .intrinsic
            .and_then(|i| data.intrinsics.get(&i))
            .is_none_or(|c| matches!(c.projection, Projection::Pinhole));
        if !pinhole {
            tracing::warn!("view {} has no pinhole camera: not exported", view.id);
        }
        pinhole
    };
    let cameras = Cameras::of(&data, |view| exported.contains(&view.id) && pinhole(view));
    report(&data, &cameras, &intrinsics);

    tracing::info!("Export animated camera(s)...");
    let animated = cameras.animated(&data, frame_rate, |view| {
        if undistorted {
            undistorted_path(&output, view)
                .to_string_lossy()
                .into_owned()
        } else {
            view.image.path.clone()
        }
    });
    let path = folder.join("camera.abc");
    av_sfmdata::write_animated(&animated, None, &path)
        .with_context(|| format!("cannot write '{}'", path.display()))?;
    tracing::info!("Task done in (s): {}", started.elapsed().as_secs_f64());
    Ok(())
}

fn report(data: &SfmData, cameras: &Cameras, intrinsics: &BTreeSet<IndexT>) {
    let mut text = format!(
        "Camera(s) found:\n\t- # video camera(s): {}\n",
        cameras.video.len()
    );
    for (name, frames) in &cameras.video {
        text += &format!("\t    - {name} | {} frame(s)\n", frames.len());
    }
    text += &format!("\t- # DSLR camera(s): {}\n", cameras.photos.len());
    for (name, views) in &cameras.photos {
        text += &format!("\t    - {name} | {} image(s)\n", views.len());
    }
    text += &format!("\t- # Used camera intrinsics: {}\n", intrinsics.len());
    for id in intrinsics {
        let camera = &data.intrinsics[id];
        text += &format!(
            "\t    - {id} | {}x{} {}\n",
            camera.width, camera.height, camera.serial_number
        );
    }
    tracing::info!("{text}");
}
