//! `aliceVision_depthMapEstimation`: a depth map and a similarity map per view.
//!
//! So far the maps are those of semi-global matching: refinement is not ported. Images larger
//! than the tile buffer are computed tile by tile and the tiles' maps blended.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;
use std::time::Instant;

use anyhow::{Context, bail, ensure};
use av_depthmap::{
    Client, DepthList, DepthListSettings, Image, OptimizeSettings, Pyramid, RetrieveSettings,
    SgmSettings, SimilaritySettings, client, depth_list, image_pyramid, semi_global_matching,
};
use av_mesh::{
    Cameras, DepthSimMaps, Region, TileMerge, TileParams, ViewAngles, nearest_cameras,
    nearest_cameras_in_image, one_tile, tile_regions,
};
use av_sfmdata::SfmData;
use clap::{Arg, ArgAction, ArgMatches, Command};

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
    let boolean = |name, default, help: &'static str| av_cli::boolean(name, default).help(help);
    let required = |name: &'static str, help: &'static str| {
        Arg::new(name).long(name).required(true).help(help)
    };
    let int = number::<i32>;
    let real = number::<f64>;
    Command::new("aliceVision_depthMapEstimation")
        .about("AliceVision Depth Map Estimation by plane sweeping")
        .next_help_heading("Required parameters")
        .arg(required("input", "SfMData file.").short('i'))
        .arg(required(
            "imagesFolder",
            "Images folder; files are named by view id.",
        ))
        .arg(required("output", "Output folder for the depth maps.").short('o'))
        .next_help_heading("Optional parameters")
        .arg(int("rangeStart", "-1", "First view to compute."))
        .arg(int(
            "rangeSize",
            "-1",
            "Number of views to compute; -1 for all.",
        ))
        .arg(int("downscale", "2", "Downscale of the input images."))
        .arg(number::<f32>(
            "minViewAngle",
            "2",
            "Smallest angle between two views, in degrees.",
        ))
        .arg(number::<f32>(
            "maxViewAngle",
            "70",
            "Largest angle between two views, in degrees.",
        ))
        .arg(int(
            "tileBufferWidth",
            "1024",
            "Tile buffer width; 0 for the whole image.",
        ))
        .arg(int(
            "tileBufferHeight",
            "1024",
            "Tile buffer height; 0 for the whole image.",
        ))
        .arg(int("tilePadding", "64", "Overlap of tiles."))
        .arg(boolean(
            "chooseTCamsPerTile",
            true,
            "Choose neighbour views per tile.",
        ))
        .arg(int("maxTCams", "10", "Neighbour views per image."))
        .arg(int(
            "sgmScale",
            "2",
            "SGM: downscale of the images, on top of --downscale.",
        ))
        .arg(int("sgmStepXY", "2", "SGM: compute one pixel in N."))
        .arg(int("sgmStepZ", "-1", "SGM: depth step; -1 for automatic."))
        .arg(int(
            "sgmMaxTCamsPerTile",
            "4",
            "SGM: neighbour views per tile.",
        ))
        .arg(int("sgmWSH", "4", "SGM: half size of the patch."))
        .arg(boolean(
            "sgmUseSfmSeeds",
            true,
            "SGM: keep to the depths of the SfM points.",
        ))
        .arg(real(
            "sgmSeedsRangeInflate",
            "0.2",
            "SGM: margin around those depths.",
        ))
        .arg(real(
            "sgmDepthThicknessInflate",
            "0",
            "SGM: margin on the depth thickness.",
        ))
        .arg(real(
            "sgmMaxSimilarity",
            "1",
            "SGM: pixels matching worse than this get no depth.",
        ))
        .arg(real("sgmGammaC", "5.5", "SGM: grouping by color."))
        .arg(real("sgmGammaP", "8", "SGM: grouping by proximity."))
        .arg(real("sgmP1", "10", "SGM: cost of a step of one depth."))
        .arg(real("sgmP2Weighting", "100", "SGM: cost of a jump."))
        .arg(int("sgmMaxDepths", "1500", "SGM: most depths to try."))
        .arg(boolean(
            "sgmDepthListPerTile",
            false,
            "SGM: choose the depths per tile.",
        ))
        .arg(boolean(
            "sgmUseConsistentScale",
            false,
            "SGM: compare patches at the same scale.",
        ))
        .arg(boolean(
            "sgmUseCustomPatchPattern",
            false,
            "SGM: not ported.",
        ))
        .arg(int("refineScale", "1", "Refine: not ported."))
        .arg(int("refineStepXY", "1", "Refine: not ported."))
        .arg(int("refineMaxTCamsPerTile", "4", "Refine: not ported."))
        .arg(int("refineHalfNbDepths", "15", "Refine: not ported."))
        .arg(int("refineSubsampling", "10", "Refine: not ported."))
        .arg(int("refineWSH", "3", "Refine: not ported."))
        .arg(real("refineSigma", "15", "Refine: not ported."))
        .arg(real("refineGammaC", "15.5", "Refine: not ported."))
        .arg(real("refineGammaP", "8", "Refine: not ported."))
        .arg(boolean(
            "refineInterpolateMiddleDepth",
            false,
            "Refine: not ported.",
        ))
        .arg(boolean(
            "refineUseConsistentScale",
            false,
            "Refine: not ported.",
        ))
        .arg(boolean(
            "refineUseCustomPatchPattern",
            false,
            "Refine: not ported.",
        ))
        .arg(int("colorOptimizationNbIterations", "100", "Not ported."))
        .arg(boolean("refineEnabled", true, "Not ported."))
        .arg(boolean("colorOptimizationEnabled", true, "Not ported."))
        .arg(boolean(
            "autoAdjustSmallImage",
            true,
            "Adjust the parameters for images smaller than a tile.",
        ))
        .arg(
            Arg::new("customPatchPatternSubparts")
                .long("customPatchPatternSubparts")
                .num_args(0..)
                .action(ArgAction::Append)
                .help("Not ported."),
        )
        .arg(boolean(
            "customPatchPatternGroupSubpartsPerLevel",
            false,
            "Not ported.",
        ))
        .arg(boolean(
            "exportIntermediateDepthSimMaps",
            false,
            "Also write SGM's maps as such, with the suffix _sgm.",
        ))
        .arg(boolean(
            "exportIntermediateNormalMaps",
            false,
            "Not ported.",
        ))
        .arg(boolean("exportIntermediateVolumes", false, "Not ported."))
        .arg(boolean(
            "exportIntermediateCrossVolumes",
            false,
            "Not ported.",
        ))
        .arg(boolean(
            "exportIntermediateTopographicCutVolumes",
            false,
            "Not ported.",
        ))
        .arg(boolean(
            "exportIntermediateVolume9pCsv",
            false,
            "Not ported.",
        ))
        .arg(boolean("exportTilePattern", false, "Not ported."))
        .arg(int("nbGPUs", "0", "Ignored: one GPU is used."))
        .arg(int("backend", "1", "Ignored: there is one backend."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match estimate(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn int(arguments: &ArgMatches, name: &str) -> i32 {
    *arguments.get_one(name).expect("has a default")
}

fn real(arguments: &ArgMatches, name: &str) -> f64 {
    *arguments.get_one(name).expect("has a default")
}

fn flag(arguments: &ArgMatches, name: &str) -> bool {
    *arguments.get_one(name).expect("has a default")
}

fn positive(arguments: &ArgMatches, name: &str) -> anyhow::Result<u32> {
    let value = int(arguments, name);
    ensure!(value >= 1, "--{name} must be at least 1, not {value}");
    Ok(value as u32)
}

/// What is the same for every view.
struct Settings {
    tiles: TileParams,
    /// The size of the largest image, which the tiles are laid out for.
    largest: (u32, u32),
    /// Tiles start at multiples of this.
    tile_grid: u32,
    angles: ViewAngles,
    max_views: usize,
    max_views_per_tile: usize,
    choose_per_tile: bool,
    depths_per_tile: bool,
    depths: DepthListSettings,
    sgm: SgmSettings,
    /// Levels of the image pyramids.
    levels: u32,
    export_sgm: bool,
}

/// How many times smaller than the largest image `scale` times smaller must get to fit.
fn fitting_downscale(size: (u32, u32), scale: u32, fit: (u32, u32)) -> u32 {
    let (width, height) = (size.0 / scale, size.1 / scale);
    (1..)
        .find(|&d| width / d <= fit.0.max(1) && height / d <= fit.1.max(1))
        .expect("a large enough downscale fits")
}

/// The settings, adjusted to the images as upstream adjusts them.
fn settings(arguments: &ArgMatches, cameras: &Cameras) -> anyhow::Result<Settings> {
    let largest =
        |side: fn(&av_mesh::Camera) -> u32| cameras.cameras.iter().map(side).max().unwrap_or(0);
    let size = (largest(|c| c.width), largest(|c| c.height));

    let angles = ViewAngles {
        min: *arguments.get_one("minViewAngle").expect("has a default"),
        max: *arguments.get_one("maxViewAngle").expect("has a default"),
    };
    ensure!(
        0.0 <= angles.min && angles.min <= angles.max && angles.max <= 360.0,
        "--minViewAngle and --maxViewAngle must be a range within 0 and 360"
    );

    let side = |name, whole: u32| match int(arguments, name) {
        ..=0 => whole,
        side => side as u32,
    };
    let (mut width, mut height) = (
        side("tileBufferWidth", size.0),
        side("tileBufferHeight", size.1),
    );
    if int(arguments, "tileBufferWidth") <= 0 || int(arguments, "tileBufferHeight") <= 0 {
        (width, height) = size;
    }
    let padding = int(arguments, "tilePadding");
    ensure!(padding >= 0, "--tilePadding must not be negative");

    // -1 has the scale and step chosen for a volume of about 700x560 pixels.
    let (mut scale, mut step) = (int(arguments, "sgmScale"), int(arguments, "sgmStepXY"));
    let automatic = scale == -1 || step == -1;
    if automatic {
        let longest = 700 / cameras.downscale;
        let mut fit = (longest, (f64::from(longest) * 0.8) as u32);
        if size.0 < size.1 {
            fit = (fit.1, fit.0);
        }
        if scale == -1 {
            scale = fitting_downscale(size, 1, fit).min(2) as i32;
        }
        if step == -1 {
            ensure!(scale >= 1, "--sgmScale must be at least 1, or -1");
            step = fitting_downscale(size, scale as u32, fit) as i32;
        }
    }
    ensure!(
        scale >= 1 && step >= 1,
        "--sgmScale and --sgmStepXY must be at least 1, or -1"
    );
    let (scale, mut step) = (scale as u32, step as u32);
    let refine_scale = positive(arguments, "refineScale")?;
    let refine_step = positive(arguments, "refineStepXY")?;

    // Upstream checks these before it adjusts the step.
    let (sgm_apart, refine_apart) = (scale * step, refine_scale * refine_step);
    ensure!(
        sgm_apart >= refine_apart && sgm_apart % refine_apart == 0,
        "the SGM downscale (scale x step, {sgm_apart}) must be a multiple of the Refine \
         downscale ({refine_apart})"
    );

    let buffer = TileParams {
        width,
        height,
        padding: 0,
    };
    let single = one_tile(&buffer, size.0, size.1);
    let max_views = positive(arguments, "maxTCams")? as usize;
    let mut max_views_per_tile = positive(arguments, "sgmMaxTCamsPerTile")? as usize;
    if single && flag(arguments, "autoAdjustSmallImage") {
        if max_views_per_tile < max_views {
            tracing::warn!(
                "one tile: --sgmMaxTCamsPerTile is {max_views}, not {max_views_per_tile}"
            );
            max_views_per_tile = max_views;
        }
        let small = |image: u32, buffer: u32| {
            f64::from(image.div_ceil(scale * step)) < f64::from(buffer) * 0.5
        };
        if !automatic && step == 2 && small(size.0, width) && small(size.1, height) {
            tracing::warn!("one tile: --sgmStepXY is 1, not 2");
            step = 1;
        }
    }
    let tile_grid = (scale * step).max(refine_apart);
    let padding = (padding as u32).next_multiple_of(tile_grid);
    ensure!(
        single || u64::from(padding) * 2 < u64::from(width.min(height)),
        "--tilePadding ({padding} pixels) must be less than half of the tile buffer"
    );

    ensure!(
        scale.is_power_of_two(),
        "an --sgmScale that is not a power of two is not ported"
    );
    ensure!(
        scale.min(refine_scale) == 1,
        "--sgmScale and --refineScale both above 1 is not ported"
    );
    ensure!(
        !flag(arguments, "sgmUseCustomPatchPattern"),
        "custom patch patterns are not ported"
    );
    let step_z = match int(arguments, "sgmStepZ") {
        step @ 1.. => Some(step as u32),
        _ => None,
    };
    let depths = DepthListSettings {
        scale,
        step_z,
        max_depths: int(arguments, "sgmMaxDepths").max(0) as usize,
        sfm_range_margin: flag(arguments, "sgmUseSfmSeeds")
            .then(|| real(arguments, "sgmSeedsRangeInflate")),
        angles,
        region: None,
    };
    let sgm = SgmSettings {
        similarity: SimilaritySettings {
            downscale: scale,
            step,
            half_window: int(arguments, "sgmWSH").max(0) as u32,
            gamma_c: real(arguments, "sgmGammaC") as f32,
            gamma_p: real(arguments, "sgmGammaP") as f32,
            consistent_scale: flag(arguments, "sgmUseConsistentScale"),
            origin: (0, 0),
        },
        optimize: OptimizeSettings {
            p1: real(arguments, "sgmP1") as f32,
            p2: real(arguments, "sgmP2Weighting") as f32,
        },
        retrieve: RetrieveSettings {
            max_similarity: real(arguments, "sgmMaxSimilarity") as f32,
            thickness_inflate: real(arguments, "sgmDepthThicknessInflate") as f32,
        },
    };
    Ok(Settings {
        tiles: TileParams {
            width,
            height,
            padding,
        },
        largest: size,
        tile_grid,
        angles,
        max_views,
        max_views_per_tile,
        choose_per_tile: flag(arguments, "chooseTCamsPerTile"),
        depths_per_tile: flag(arguments, "sgmDepthListPerTile"),
        depths,
        sgm,
        // Down to 64 times the larger of the two scales, as upstream's mipmaps go.
        levels: scale.max(refine_scale).ilog2() + 7,
        export_sgm: flag(arguments, "exportIntermediateDepthSimMaps"),
    })
}

/// The tiles of one view and what each is matched against; `None` for one with nothing to
/// compare it with or no depth to try.
fn plan_view(
    cameras: &Cameras,
    sfm: &SfmData,
    rc: usize,
    settings: &Settings,
) -> Vec<(Region, Option<DepthList>)> {
    let camera = &cameras.cameras[rc];
    let candidates = nearest_cameras(cameras, sfm, rc, settings.angles, settings.max_views);
    tile_regions(
        &settings.tiles,
        settings.largest,
        (camera.width, camera.height),
        settings.tile_grid,
    )
    .into_iter()
    .map(|region| {
        let chosen = if settings.choose_per_tile {
            let count = settings.max_views_per_tile;
            nearest_cameras_in_image(cameras, sfm, rc, region, &candidates, count)
        } else {
            candidates.clone()
        };
        if chosen.is_empty() {
            return (region, None);
        }
        let depths = DepthListSettings {
            region: settings.depths_per_tile.then_some(region),
            ..settings.depths
        };
        (region, depth_list(cameras, sfm, rc, &chosen, &depths))
    })
    .collect()
}

fn report(planned: &[(Region, Option<DepthList>)]) {
    let lists: Vec<&DepthList> = planned
        .iter()
        .filter_map(|(_, list)| list.as_ref())
        .collect();
    if lists.is_empty() {
        tracing::warn!("no view to compare with, or the scene's points do not tell where to look");
    } else if let [(_, Some(list))] = planned {
        tracing::info!(
            "{} depths from {} to {}, against {} views",
            list.depths.len(),
            list.depths.first().unwrap_or(&0.0),
            list.depths.last().unwrap_or(&0.0),
            list.views.len()
        );
    } else {
        let depths = lists.iter().map(|list| list.depths.len());
        tracing::info!(
            "{} of {} tiles to compute, with {} to {} depths",
            lists.len(),
            planned.len(),
            depths.clone().min().unwrap_or(0),
            depths.max().unwrap_or(0)
        );
    }
}

/// Semi-global matching of one view: its depth and similarity maps.
fn match_view(
    client: &Client,
    cameras: &Cameras,
    sfm: &SfmData,
    rc: usize,
    settings: &Settings,
    pyramids: &mut BTreeMap<usize, Pyramid>,
) -> anyhow::Result<(Vec<f32>, Vec<f32>)> {
    let planned = plan_view(cameras, sfm, rc, settings);
    report(&planned);

    // Neighbouring views share most of their images.
    let needed: BTreeSet<usize> = planned
        .iter()
        .filter_map(|(_, list)| list.as_ref())
        .flat_map(|list| list.views.iter().map(|(tc, _)| *tc).chain([rc]))
        .collect();
    pyramids.retain(|index, _| needed.contains(index));
    for &index in &needed {
        if pyramids.contains_key(&index) {
            continue;
        }
        let camera = &cameras.cameras[index];
        let image = av_image::read_linear(&camera.path)?;
        let pyramid = image_pyramid(client, &image, cameras.downscale, settings.levels);
        pyramids.insert(index, pyramid);
    }
    let image = |index: usize| Image {
        camera: &cameras.cameras[index],
        pyramid: &pyramids[&index],
    };

    let camera = &cameras.cameras[rc];
    let similarity = &settings.sgm.similarity;
    let apart = similarity.downscale * similarity.step;
    let mut merge = TileMerge::new(camera.width, camera.height, apart, &settings.tiles);
    for (region, list) in &planned {
        let Some(list) = list else {
            let at = region.downscaled(apart);
            let pixels = at.width() as usize * at.height() as usize;
            merge.add(region, &vec![-1.0; pixels], &vec![1.0; pixels]);
            continue;
        };
        let others: Vec<_> = list
            .views
            .iter()
            .map(|(tc, range)| (image(*tc), range.clone()))
            .collect();
        let (rc, depths, settings) = (image(rc), &list.depths, &settings.sgm);
        let map = semi_global_matching(client, rc, &others, depths, *region, settings)
            .context("a camera's matrices cannot be inverted")?;
        merge.add(region, &map.depth, &map.similarity);
    }
    Ok(merge.finish())
}

fn estimate(arguments: &ArgMatches) -> anyhow::Result<()> {
    let path = |name| Path::new(arguments.get_one::<String>(name).expect("is required"));
    let downscale = positive(arguments, "downscale")?;
    let (input, images, output) = (path("input"), path("imagesFolder"), path("output"));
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

    let cameras = Cameras::load(&sfm, Some(images), downscale)?;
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
    let settings = settings(arguments, &cameras)?;
    let similarity = &settings.sgm.similarity;
    let apart = similarity.downscale * similarity.step;
    tracing::warn!(
        "refinement is not ported: the depth maps are those of semi-global matching, one value \
         per {apart} pixels of the processed images"
    );
    for name in [
        "exportIntermediateNormalMaps",
        "exportIntermediateVolumes",
        "exportIntermediateCrossVolumes",
        "exportIntermediateTopographicCutVolumes",
        "exportIntermediateVolume9pCsv",
        "exportTilePattern",
    ] {
        if flag(arguments, name) {
            tracing::warn!("--{name} is not ported: nothing is exported");
        }
    }

    let client = client().map_err(anyhow::Error::msg)?;
    fs::create_dir_all(output)
        .with_context(|| format!("cannot create the folder '{}'", output.display()))?;
    let mut pyramids = BTreeMap::new();
    for rc in range {
        let camera = &cameras.cameras[rc];
        let view = camera.view;
        tracing::info!("depth map of view {view} ({} / {count})", rc + 1);
        let start = Instant::now();
        // A view that cannot be matched still gets its maps, without any depth.
        let (depth, similarity) =
            match_view(&client, &cameras, &sfm, rc, &settings, &mut pyramids)?;
        let maps = DepthSimMaps {
            camera,
            metadata: &sfm.views[&view].image.metadata,
            tiles: settings.tiles,
            step: apart,
            depth: &depth,
            similarity: &similarity,
        };
        maps.write(output, "")?;
        if settings.export_sgm {
            maps.write(output, "_sgm")?;
        }
        tracing::info!("view {view} done in {:.2} s", start.elapsed().as_secs_f64());
    }
    Ok(())
}
