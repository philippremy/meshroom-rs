//! `aliceVision_exportMeshroomMaya`: a scene for the MeshroomMaya plugin: the scene as an
//! Alembic file and small versions of the undistorted images.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_image::{ColorConfig, read_linear_rgba, write_rgb8};
use av_sfmdata::Parts;
use clap::{Arg, ArgMatches, Command, value_parser};

use super::export_animated_camera::{is_valid, undistort};

fn command() -> Command {
    Command::new("aliceVision_exportMeshroomMaya")
        .about("AliceVision exportMeshroomMaya")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("SfMData file."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("Output folder."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(export(&matches))
}

/// The image at `size`, each of its pixels the one of the source whose area contains its
/// centre.
fn resample(
    pixels: &[[f32; 4]],
    (width, height): (usize, usize),
    (w, h): (usize, usize),
) -> Vec<f32> {
    let mut values = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let source_y = (((y as f64 + 0.5) / h as f64) * height as f64) as usize;
        for x in 0..w {
            let source_x = (((x as f64 + 0.5) / w as f64) * width as f64) as usize;
            let pixel = pixels[source_y.min(height - 1) * width + source_x.min(width - 1)];
            values.extend_from_slice(&pixel[..3]);
        }
    }
    values
}

fn write_small(
    colors: &ColorConfig,
    path: &Path,
    pixels: &[[f32; 4]],
    source: (usize, usize),
    size: (usize, usize),
) -> anyhow::Result<()> {
    let mut values = resample(pixels, source, size);
    colors.convert_rgb(path, "linear", "sRGB", size.0, size.1, &mut values)?;
    write_rgb8(path, size, &values).with_context(|| format!("cannot write '{}'", path.display()))
}

fn export(matches: &ArgMatches) -> anyhow::Result<()> {
    let input = matches.get_one::<PathBuf>("input").expect("required");
    let folder = matches.get_one::<PathBuf>("output").expect("required");

    let proxies = folder.join("undistort/proxy");
    let thumbnails = folder.join("undistort/thumbnail");
    for directory in [folder, &proxies, &thumbnails] {
        fs::create_dir_all(directory)
            .with_context(|| format!("cannot create '{}'", directory.display()))?;
    }

    let [reading, writing, shrinking] = av_cli::progress().steps([
        ("Read the scene", 1.0),
        ("Write the scene", 1.0),
        ("Write the small images", 20.0),
    ]);
    reading.start();
    let data = av_sfmdata::load(input).with_context(|| {
        format!(
            "The input SfMData file '{}' cannot be read.",
            input.display()
        )
    })?;

    tracing::info!("Exporting SfM scene for MeshroomMaya ...");
    reading.then(&writing);
    let scene = folder.join("scene.abc");
    av_sfmdata::save(&data, &scene, Parts::ALL)
        .with_context(|| format!("cannot save '{}'", scene.display()))?;

    let colors = ColorConfig::from_environment()?;
    writing.then(&shrinking);
    shrinking.set_total(data.views.len() as u64);
    for view in data.views.values() {
        let camera = view.intrinsic.and_then(|i| data.intrinsics.get(&i));
        let Some(camera) = camera else {
            bail!(
                "Can't find intrinsic id '{}' in SfMData file.",
                view.intrinsic.map_or(-1, i64::from)
            );
        };
        let source = Path::new(&view.image.path);
        let image = read_linear_rgba(source, &colors)
            .with_context(|| format!("impossible to read the image '{}'", source.display()))?;
        let size = (image.width, image.height);
        let undistorted = if is_valid(camera) && camera.has_distortion() {
            undistort(&image, camera, true, (0, 0), size)
        } else {
            image.pixels
        };

        let name = format!(
            "{}-{}",
            source.file_stem().unwrap_or_default().to_string_lossy(),
            view.id
        );
        let proxy = (size.0 / 2, size.1 / 2);
        write_small(
            &colors,
            &proxies.join(format!("{name}-UOP.jpg")),
            &undistorted,
            size,
            proxy,
        )?;
        // 256 pixels wide, with the height of the image kept in proportion.
        let thumbnail = (256, (size.1 as f32 / (size.0 as f32 / 256.0)) as usize);
        write_small(
            &colors,
            &thumbnails.join(format!("{name}-UOT.jpg")),
            &undistorted,
            size,
            thumbnail,
        )?;
        shrinking.add(1);
    }
    Ok(())
}
