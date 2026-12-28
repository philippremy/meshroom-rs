//! `aliceVision_LdrToHdrSampling`: takes samples from groups of images with different exposures,
//! to calibrate the camera's response with.

use std::ffi::OsString;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_hdr::sampling::{Bracket, Options, Sample, extract, write};
use av_image::{ColorConfig, write_rgb8};
use clap::{ArgMatches, Command};

use super::hdr::{self, Groups, Images, Method, get};

fn command() -> Command {
    Command::new("aliceVision_LdrToHdrSampling")
        .about(
            "This program extracts stable samples from multiple LDR images with different \
             bracketing.",
        )
        .next_help_heading("Required parameters")
        .arg(
            hdr::required("input")
                .short('i')
                .help("SfMData file input."),
        )
        .arg(
            hdr::required("output")
                .short('o')
                .help("Output path for the samples."),
        )
        .next_help_heading("Optional parameters")
        .arg(hdr::brackets_argument())
        .arg(hdr::by_pass_argument())
        .arg(hdr::quantization_argument())
        .arg(hdr::color_space_argument())
        .arg(hdr::method_argument())
        .arg(hdr::count("blockSize", "256").help("Size of the image tile to extract a sample."))
        .arg(
            hdr::count("radius", "5")
                .help("Radius of the patch used to analyze the sample statistics."),
        )
        .arg(
            hdr::count("maxCountSample", "200").help(
                "Max number of samples per image group, for each exposure, channel and value.",
            ),
        )
        .arg(
            av_cli::boolean("debug", false)
                .help("Export debug files to analyze the sampling strategy."),
        )
        .args(hdr::range_arguments())
        .arg(hdr::seed_argument())
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(hdr::on_threads(&matches, || sample(&matches)))
}

fn sample(arguments: &ArgMatches) -> anyhow::Result<()> {
    let output = hdr::path(arguments, "output");
    let [reading, sampling] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Sample the images", 30.0)]);
    reading.start();
    let groups = Groups::load(arguments)?;
    if groups.size == 1 {
        tracing::info!("No multi-bracketing.");
        return Ok(());
    }
    let range = hdr::range(arguments, groups.views.len())?;
    let colors = ColorConfig::from_environment()?;
    let method: Method = get(arguments, "calibrationMethod");
    let number = |name| get::<u32>(arguments, name) as usize;
    let mut options = Options {
        block_size: number("blockSize"),
        radius: number("radius"),
        max_count: number("maxCountSample"),
        quantization: hdr::quantization(arguments),
        seed: hdr::seed(arguments),
        grid: false,
    };
    reading.then(&sampling);
    sampling.set_total(range.len() as u64);
    for (&intrinsic, members) in &groups.by_intrinsic {
        let method = method.of(groups.is_raw(intrinsic));
        let space = groups.color_space(arguments, intrinsic);
        options.grid = get(arguments, "byPass") || method == Method::Linear;
        for &group in members.iter().filter(|&group| range.contains(group)) {
            let views = &groups.views[group];
            tracing::info!(
                "Sampling the images {views:?} in the color space {space}, for the method {method:?}."
            );
            let exposures = groups.exposures(group)?;
            let images = groups.read_images(group, space, &colors)?;
            let camera = &groups.scene.intrinsics.get(&intrinsic);
            let camera = camera.with_context(|| format!("there is no intrinsic {intrinsic}"))?;
            ensure!(
                images.size == (camera.width as usize, camera.height as usize),
                "the images {views:?} have {}x{} pixels, and their intrinsic {}x{}",
                images.size.0,
                images.size.1,
                camera.width,
                camera.height
            );
            let brackets: Vec<Bracket> = views
                .iter()
                .zip(&exposures)
                .zip(&images.pixels)
                .map(|((&view, &exposure), pixels)| Bracket {
                    view,
                    exposure,
                    pixels,
                })
                .collect();
            let samples = extract(&brackets, images.size, &options)?;
            report(&samples);
            let name = |end: &str| output.join(format!("{}_{end}", views[0]));
            if get(arguments, "debug") {
                write_places(&name("selectedPixels.png"), &samples, &images, &colors)?;
            }
            write(&name("samples.dat"), &samples)?;
            sampling.add(1);
        }
    }
    Ok(())
}

fn report(samples: &[Sample]) {
    let counts = || samples.iter().map(|s| s.descriptions.len());
    let (Some(least), Some(most)) = (counts().min(), counts().max()) else {
        tracing::warn!("No samples were found.");
        return;
    };
    tracing::info!(
        "{} samples. Number of used brackets in them: min: {least}, max: {most}, mean: {:.2}.",
        samples.len(),
        counts().sum::<usize>() as f64 / samples.len() as f64
    );
}

/// An image of where the samples are, colored by the part of the images each can be used in.
fn write_places(
    path: &std::path::Path,
    samples: &[Sample],
    images: &Images,
    colors: &ColorConfig,
) -> anyhow::Result<()> {
    let (width, height) = images.size;
    let mut values = vec![0f32; width * height * 3];
    for sample in samples {
        let part = sample.descriptions.len() as f32 / images.pixels.len() as f32;
        let pixel = (sample.y as usize * width + sample.x as usize) * 3;
        values[pixel..pixel + 3].copy_from_slice(&jet(part));
    }
    colors.convert_rgb(path, "linear", "srgb", width, height, &mut values)?;
    write_rgb8(path, images.size, &values)?;
    Ok(())
}

/// From blue over green to red, and white for all.
fn jet(value: f32) -> [f32; 3] {
    if value >= 1.0 {
        return [1.0; 3];
    }
    [3.0, 2.0, 1.0].map(|centre| (1.5 - (4.0 * value - centre).abs()).clamp(0.0, 1.0))
}
