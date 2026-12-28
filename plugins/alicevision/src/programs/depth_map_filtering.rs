//! `aliceVision_depthMapFiltering`: removes the depths of depth maps that other views do not agree
//! with.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;
use std::time::Instant;

use anyhow::{Context, bail, ensure};
use av_mesh::{
    Cameras, DepthSimMaps, FilterSettings, TileParams, ViewAngles, ViewMaps, consistent_views,
    filter, nearest_cameras,
};
use clap::{Arg, ArgMatches, Command};

/// A numeric option.
fn number<T>(name: &'static str, default: &'static str, help: &'static str) -> Arg
where
    T: FromStr + Clone + Send + Sync + 'static,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    Arg::new(name)
        .long(name)
        .value_parser(|text: &str| text.parse::<T>())
        .default_value(default)
        .help(help)
}

fn command() -> Command {
    let required = |name: &'static str, help: &'static str| {
        Arg::new(name).long(name).required(true).help(help)
    };
    Command::new("aliceVision_depthMapFiltering")
        .about(
            "This program filters depth maps to remove values that are not consistent with \
             other depth maps.\nAliceVision depthMapFiltering",
        )
        .next_help_heading("Required parameters")
        .arg(required("input", "SfMData file.").short('i'))
        .arg(required("depthMapsFolder", "Input depth map folder."))
        .arg(required("output", "Output folder for filtered depth maps.").short('o'))
        .next_help_heading("Optional parameters")
        .arg(number::<i32>(
            "rangeStart",
            "-1",
            "Compute only a sub-range of images from index rangeStart to rangeStart+rangeSize.",
        ))
        .arg(number::<i32>(
            "rangeSize",
            "-1",
            "Compute only a sub-range of N images (N=rangeSize).",
        ))
        .arg(number::<f32>(
            "minViewAngle",
            "2",
            "Minimum angle between two views.",
        ))
        .arg(number::<f32>(
            "maxViewAngle",
            "70",
            "Maximum angle between two views.",
        ))
        .arg(number::<i32>(
            "minNumOfConsistentCams",
            "3",
            "Minimal number of consistent cameras to consider the pixel.",
        ))
        .arg(number::<i32>(
            "minNumOfConsistentCamsWithLowSimilarity",
            "4",
            "Minimal number of consistent cameras to consider the pixel when the similarity is \
             weak or ambiguous.",
        ))
        .arg(number::<f32>(
            "pixToleranceFactor",
            "2",
            "Filtering tolerance size factor (in px).",
        ))
        .arg(number::<i32>(
            "pixSizeBall",
            "0",
            "Filter ball size (in px).",
        ))
        .arg(number::<i32>(
            "pixSizeBallWithLowSimilarity",
            "0",
            "Filter ball size (in px) when the similarity is weak or ambiguous.",
        ))
        .arg(number::<i32>(
            "nNearestCams",
            "10",
            "Number of nearest cameras.",
        ))
        .arg(av_cli::boolean("computeNormalMaps", false).help("Compute normal maps per depth map."))
        .arg(super::gpu_count_argument())
        .arg(super::backend_argument())
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(filter_maps(&matches))
}

fn int(arguments: &ArgMatches, name: &str) -> i32 {
    *arguments.get_one(name).expect("has a default")
}

fn filter_maps(arguments: &ArgMatches) -> anyhow::Result<()> {
    let path = |name| Path::new(arguments.get_one::<String>(name).expect("is required"));
    let (input, folder, output) = (path("input"), path("depthMapsFolder"), path("output"));
    let [reading, filtering] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Filter the depth maps", 20.0)]);
    reading.start();
    let sfm = av_sfmdata::load(input).with_context(|| {
        format!(
            "the input SfMData file '{}' cannot be read",
            input.display()
        )
    })?;
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let angles = ViewAngles {
        min: *arguments.get_one("minViewAngle").expect("has a default"),
        max: *arguments.get_one("maxViewAngle").expect("has a default"),
    };
    let cameras = Cameras::load_depth_maps(&sfm, folder, 1)?;
    let count = cameras.cameras.len();
    let range = match int(arguments, "rangeSize") {
        -1 => 0..count,
        size => {
            let start = int(arguments, "rangeStart");
            if start < 0 {
                bail!("invalid subrange of cameras to process");
            }
            let start = (start as usize).min(count);
            start..count.min(start + size.max(0) as usize)
        }
    };
    if range.is_empty() {
        tracing::info!("No camera to process.");
        return Ok(());
    }
    let ball = |name| int(arguments, name).max(0) as u32;
    let settings = FilterSettings {
        tolerance: *arguments
            .get_one("pixToleranceFactor")
            .expect("has a default"),
        ball: ball("pixSizeBall"),
        ball_weak: ball("pixSizeBallWithLowSimilarity"),
        min_consistent: int(arguments, "minNumOfConsistentCams"),
        min_consistent_weak: int(arguments, "minNumOfConsistentCamsWithLowSimilarity"),
    };
    let nearest = int(arguments, "nNearestCams").max(0) as usize;
    let normals = *arguments
        .get_one("computeNormalMaps")
        .expect("has a default");
    let clients = if normals {
        super::gpus(arguments)?
    } else {
        Vec::new()
    };
    fs::create_dir_all(output)
        .with_context(|| format!("cannot create the folder '{}'", output.display()))?;

    tracing::info!("Filter depth maps.");
    reading.then(&filtering);
    filtering.set_total(range.len() as u64);
    let read = |index: usize| {
        let camera = &cameras.cameras[index];
        let path = folder.join(format!("{}_depthMap.exr", camera.view));
        av_image::read_exr_map(&path)
    };
    let process = |client: Option<&av_depthmap::Client>, rc: usize| -> anyhow::Result<()> {
        let camera = &cameras.cameras[rc];
        let view = camera.view;
        let start = Instant::now();
        let depth = read(rc)?;
        let similarity = av_image::read_exr_map(&folder.join(format!("{view}_simMap.exr")))?;
        let size = (camera.width as usize, camera.height as usize);
        for map in [&depth, &similarity] {
            ensure!(
                (map.width, map.height) == size,
                "filterGroupsRC: bad image dimension for camera: {view}\n\
                 depthMap size: {}, simMap size: {}, width: {}, height: {}",
                depth.values.len(),
                similarity.values.len(),
                size.0,
                size.1
            );
        }

        let others: Vec<(usize, av_image::Map)> =
            nearest_cameras(&cameras, &sfm, rc, angles, nearest)
                .into_iter()
                .map(|tc| Ok((tc, read(tc)?)))
                .collect::<Result<_, av_image::Error>>()?;
        let others: Vec<ViewMaps> = others
            .iter()
            .map(|(tc, map)| ViewMaps {
                camera: &cameras.cameras[*tc],
                width: map.width,
                height: map.height,
                depth: &map.values,
                similarity: &[],
            })
            .collect();
        let this = ViewMaps {
            camera,
            width: size.0,
            height: size.1,
            depth: &depth.values,
            similarity: &similarity.values,
        };
        let consistent = consistent_views(&this, &others, &settings);
        av_image::write_png_gray(
            &output.join(format!("{view}_nmodMap.png")),
            size,
            &consistent,
        )?;

        let (mut depth, mut similarity) = (depth.values, similarity.values);
        filter(&mut depth, &mut similarity, &consistent, &settings);
        let maps = DepthSimMaps {
            camera,
            metadata: &sfm.views[&view].image.metadata,
            tiles: TileParams::default(),
            step: 1,
            depth: &depth,
            similarity: &similarity,
        };
        maps.write(output, "")?;

        if let Some(client) = client {
            let gpu = av_depthmap::Camera::at_downscale(camera, 1)
                .context("a camera's matrices cannot be inverted")?;
            let normals =
                av_depthmap::normal_map(client, gpu, &depth, size.0 as u32, size.1 as u32);
            maps.write_normals(output, &normals)?;
        }
        filtering.add(1);
        tracing::info!("view {view} done in {:.2} s", start.elapsed().as_secs_f64());
        Ok(())
    };
    if normals {
        super::on_gpus(
            &clients,
            range,
            || (),
            |client, _, rc| process(Some(client), rc),
        )
    } else {
        range.into_iter().try_for_each(|rc| process(None, rc))
    }
}
