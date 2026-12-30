//! `aliceVision_depthMapEstimation`: a depth map and a similarity map per view.
//!
//! Semi-global matching finds a depth for every few pixels, refinement one for every pixel of the
//! processed image. Images larger than the tile buffer are computed tile by tile and the tiles'
//! maps blended.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;
use std::time::Instant;

use anyhow::{Context, bail, ensure};
use av_depthmap::{
    Client, DepthList, DepthListSettings, Image, OptimizeSettings, Pyramid, RefineSettings,
    RetrieveSettings, SgmSettings, SimilaritySettings, depth_list, image_pyramid, refine,
    semi_global_matching,
};
use av_mesh::{
    Cameras, DepthSimMaps, Region, TileMerge, TileParams, ViewAngles, nearest_cameras,
    nearest_cameras_in_image, one_tile, tile_regions,
};
use av_sfmdata::SfmData;
use av_system::progress::Progress;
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
        .arg(int(
            "refineScale",
            "1",
            "Refine: downscale of the images, on top of --downscale.",
        ))
        .arg(int("refineStepXY", "1", "Refine: compute one pixel in N."))
        .arg(int(
            "refineMaxTCamsPerTile",
            "4",
            "Refine: neighbour views per tile.",
        ))
        .arg(int(
            "refineHalfNbDepths",
            "15",
            "Refine: depths to compare on each side of the one of SGM.",
        ))
        .arg(int(
            "refineSubsampling",
            "10",
            "Refine: depths tried between two compared ones.",
        ))
        .arg(int("refineWSH", "3", "Refine: half size of the patch."))
        .arg(real(
            "refineSigma",
            "15",
            "Refine: sigma of the Gaussian window that picks the depth.",
        ))
        .arg(real("refineGammaC", "15.5", "Refine: grouping by color."))
        .arg(real("refineGammaP", "8", "Refine: grouping by proximity."))
        .arg(boolean(
            "refineInterpolateMiddleDepth",
            false,
            "Refine: interpolate the depths of SGM when upscaling them.",
        ))
        .arg(boolean(
            "refineUseConsistentScale",
            false,
            "Refine: compare patches at the same scale.",
        ))
        .arg(boolean(
            "refineUseCustomPatchPattern",
            false,
            "Refine: not ported.",
        ))
        .arg(int(
            "colorOptimizationNbIterations",
            "100",
            "Iterations of the optimisation of the depths by the image's colors.",
        ))
        .arg(boolean(
            "refineEnabled",
            true,
            "Compare with the neighbour views; without, the depths are those of SGM, upscaled.",
        ))
        .arg(boolean(
            "colorOptimizationEnabled",
            true,
            "Optimise the depths by the image's colors.",
        ))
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
            "Also write the maps of the steps: _sgm, _sgmUpscaled and _refinedFused.",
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
        .arg(super::gpu_count_argument())
        .arg(super::backend_argument())
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(estimate(&matches))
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
    refine: RefineSettings,
    refine_views_per_tile: usize,
    /// Levels of the image pyramids.
    levels: u32,
    export_intermediate: bool,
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
    let mut refine_views_per_tile = positive(arguments, "refineMaxTCamsPerTile")? as usize;
    if single && flag(arguments, "autoAdjustSmallImage") && refine_views_per_tile < max_views {
        tracing::warn!(
            "one tile: --refineMaxTCamsPerTile is {max_views}, not {refine_views_per_tile}"
        );
        refine_views_per_tile = max_views;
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
        refine_scale.is_power_of_two(),
        "a --refineScale that is not a power of two is not ported"
    );
    ensure!(
        !flag(arguments, "refineUseCustomPatchPattern"),
        "custom patch patterns are not ported"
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
    let refine = RefineSettings {
        scale: refine_scale,
        step: refine_step,
        half_window: int(arguments, "refineWSH").max(0) as u32,
        half_depths: positive(arguments, "refineHalfNbDepths")?,
        subsamples: positive(arguments, "refineSubsampling")?,
        sigma: real(arguments, "refineSigma") as f32,
        gamma_c: real(arguments, "refineGammaC") as f32,
        gamma_p: real(arguments, "refineGammaP") as f32,
        interpolate_middle_depth: flag(arguments, "refineInterpolateMiddleDepth"),
        consistent_scale: flag(arguments, "refineUseConsistentScale"),
        fuse: flag(arguments, "refineEnabled"),
        iterations: if flag(arguments, "colorOptimizationEnabled") {
            int(arguments, "colorOptimizationNbIterations").max(0) as u32
        } else {
            0
        },
        sgm_apart: scale * step,
        keep_intermediate: flag(arguments, "exportIntermediateDepthSimMaps"),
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
        refine,
        refine_views_per_tile,
        // Down to 64 times the larger of the two scales, as upstream's mipmaps go.
        levels: scale.max(refine_scale).ilog2() + 7,
        export_intermediate: flag(arguments, "exportIntermediateDepthSimMaps"),
    })
}

/// A tile of one view and what it is matched against.
struct Tile {
    region: Region,
    /// The depths to try and the views to compare with in semi-global matching; `None` for a tile
    /// with nothing to compare it with or no depth to try.
    depths: Option<DepthList>,
    /// The views refinement compares with.
    refine_views: Vec<usize>,
}

impl Tile {
    fn computed(&self) -> bool {
        self.depths.is_some() && !self.refine_views.is_empty()
    }
}

fn tiles_of(camera: &av_mesh::Camera, settings: &Settings) -> Vec<Region> {
    tile_regions(
        &settings.tiles,
        settings.largest,
        (camera.width, camera.height),
        settings.tile_grid,
    )
}

/// The tiles of one view.
fn plan_view(cameras: &Cameras, sfm: &SfmData, rc: usize, settings: &Settings) -> Vec<Tile> {
    let camera = &cameras.cameras[rc];
    let candidates = nearest_cameras(cameras, sfm, rc, settings.angles, settings.max_views);
    tiles_of(camera, settings)
        .into_iter()
        .map(|region| {
            let choose = |count: usize| {
                if settings.choose_per_tile {
                    nearest_cameras_in_image(cameras, sfm, rc, region, &candidates, count)
                } else {
                    candidates.clone()
                }
            };
            let chosen = choose(settings.max_views_per_tile);
            let refine_views = choose(settings.refine_views_per_tile);
            if chosen.is_empty() || refine_views.is_empty() {
                return Tile {
                    region,
                    depths: None,
                    refine_views,
                };
            }
            let depths = DepthListSettings {
                region: settings.depths_per_tile.then_some(region),
                ..settings.depths
            };
            Tile {
                region,
                depths: depth_list(cameras, sfm, rc, &chosen, &depths),
                refine_views,
            }
        })
        .collect()
}

fn report(planned: &[Tile]) {
    let lists: Vec<&DepthList> = planned
        .iter()
        .filter(|tile| tile.computed())
        .filter_map(|tile| tile.depths.as_ref())
        .collect();
    if lists.is_empty() {
        tracing::warn!("no view to compare with, or the scene's points do not tell where to look");
    } else if planned.len() == 1 {
        let list = lists[0];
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

/// Depth and similarity (or another value) of each pixel of a view, row by row.
type Map = (Vec<f32>, Vec<f32>);

/// What a view's computation gives: the final maps, and those of the steps if asked for.
struct ViewMaps {
    /// At one value per pixel of refinement.
    refined: Map,
    /// Semi-global matching's, one per `sgm_apart` pixels.
    sgm: Option<Map>,
    /// Its upscaled depths and the size of their steps.
    upscaled: Option<Map>,
    fused: Option<Map>,
}

/// Blends the maps of the tiles of one view.
struct Merged {
    merge: TileMerge,
    /// Pixels per value.
    apart: u32,
}

impl Merged {
    fn new(camera: &av_mesh::Camera, apart: u32, tiles: &TileParams) -> Self {
        Self {
            merge: TileMerge::new(camera.width, camera.height, apart, tiles),
            apart,
        }
    }

    fn add(&mut self, region: &Region, map: Option<(&[f32], &[f32])>) {
        match map {
            Some((depth, other)) => self.merge.add(region, depth, other),
            None => {
                let at = region.downscaled(self.apart);
                let pixels = at.width() as usize * at.height() as usize;
                self.merge
                    .add(region, &vec![-1.0; pixels], &vec![1.0; pixels]);
            }
        }
    }
}

/// Semi-global matching and refinement of one view.
fn match_view(
    client: &Client,
    cameras: &Cameras,
    sfm: &SfmData,
    rc: usize,
    settings: &Settings,
    pyramids: &mut BTreeMap<usize, Pyramid>,
    progress: &Progress,
) -> anyhow::Result<ViewMaps> {
    let planned = plan_view(cameras, sfm, rc, settings);
    report(&planned);

    // Neighbouring views share most of their images.
    let needed: BTreeSet<usize> = planned
        .iter()
        .filter(|tile| tile.computed())
        .flat_map(|tile| {
            let list = tile.depths.as_ref().expect("computed");
            let sgm = list.views.iter().map(|(tc, _)| *tc);
            sgm.chain(tile.refine_views.iter().copied()).chain([rc])
        })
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
    let sgm_apart = similarity.downscale * similarity.step;
    let refine_apart = settings.refine.scale * settings.refine.step;
    let steps = settings.export_intermediate;
    let mut sgm = Merged::new(camera, sgm_apart, &settings.tiles);
    let mut upscaled = Merged::new(camera, refine_apart, &settings.tiles);
    let mut fused = Merged::new(camera, refine_apart, &settings.tiles);
    let mut refined = Merged::new(camera, refine_apart, &settings.tiles);
    for tile in &planned {
        let region = &tile.region;
        let Some(list) = tile.depths.as_ref().filter(|_| tile.computed()) else {
            for merged in [&mut sgm, &mut upscaled, &mut fused, &mut refined] {
                merged.add(region, None);
            }
            progress.add(1);
            continue;
        };
        let others: Vec<_> = list
            .views
            .iter()
            .map(|(tc, range)| (image(*tc), range.clone()))
            .collect();
        let map = semi_global_matching(
            client,
            image(rc),
            &others,
            &list.depths,
            *region,
            &settings.sgm,
        )
        .context("a camera's matrices cannot be inverted")?;
        sgm.add(region, Some((&map.depth, &map.similarity)));

        let views: Vec<_> = tile.refine_views.iter().map(|&tc| image(tc)).collect();
        let maps = refine(client, image(rc), &views, &map, *region, &settings.refine)
            .context("a camera's matrices cannot be inverted")?;
        refined.add(region, Some((&maps.depth, &maps.similarity)));
        if steps {
            upscaled.add(region, Some((&maps.upscaled_depth, &maps.upscaled_step)));
            fused.add(region, Some((&maps.fused_depth, &maps.fused_similarity)));
        }
        progress.add(1);
    }
    Ok(ViewMaps {
        refined: refined.merge.finish(),
        sgm: steps.then(|| sgm.merge.finish()),
        upscaled: steps.then(|| upscaled.merge.finish()),
        fused: steps.then(|| fused.merge.finish()),
    })
}

fn maps_of<'a>(
    camera: &'a av_mesh::Camera,
    metadata: &'a BTreeMap<String, String>,
    tiles: TileParams,
    map: &'a Map,
    step: u32,
) -> DepthSimMaps<'a> {
    DepthSimMaps {
        camera,
        metadata,
        tiles,
        step,
        depth: &map.0,
        similarity: &map.1,
    }
}

fn estimate(arguments: &ArgMatches) -> anyhow::Result<()> {
    let path = |name| Path::new(arguments.get_one::<String>(name).expect("is required"));
    let downscale = positive(arguments, "downscale")?;
    let (input, images, output) = (path("input"), path("imagesFolder"), path("output"));
    let [reading, matching] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Compute the depth maps", 50.0)]);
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
    let sgm_apart = similarity.downscale * similarity.step;
    let refine_apart = settings.refine.scale * settings.refine.step;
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

    let clients = super::gpus(arguments)?;
    fs::create_dir_all(output)
        .with_context(|| format!("cannot create the folder '{}'", output.display()))?;
    reading.then(&matching);
    let tiles = cameras.cameras[range.clone()]
        .iter()
        .map(|camera| tiles_of(camera, &settings).len());
    matching.set_total(tiles.sum::<usize>() as u64);
    super::on_gpus(&clients, range, BTreeMap::new, |client, pyramids, rc| {
        let camera = &cameras.cameras[rc];
        let view = camera.view;
        tracing::info!("depth map of view {view} ({} / {count})", rc + 1);
        let start = Instant::now();
        // A view that cannot be matched still gets its maps, without any depth.
        let computed = match_view(client, &cameras, &sfm, rc, &settings, pyramids, &matching)?;
        let metadata = &sfm.views[&view].image.metadata;
        let maps = |map, step| maps_of(camera, metadata, settings.tiles, map, step);
        maps(&computed.refined, refine_apart).write(output, "")?;
        if let Some(map) = &computed.sgm {
            maps(map, sgm_apart).write(output, "_sgm")?;
        }
        if let Some(map) = &computed.upscaled {
            maps(map, refine_apart).write_second(
                output,
                "_sgmUpscaled",
                "pixSizeMap",
                av_image::Storage::Float,
            )?;
        }
        if let Some(map) = &computed.fused {
            maps(map, refine_apart).write(output, "_refinedFused")?;
        }
        tracing::info!("view {view} done in {:.2} s", start.elapsed().as_secs_f64());
        Ok(())
    })
}
