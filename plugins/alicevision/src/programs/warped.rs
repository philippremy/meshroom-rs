//! What the panorama programs pass on to each other: images as the panorama shows them, with
//! their place in it in their metadata.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use av_image::{Attribute, ColorConfig, read_exr_map, read_rgba_in, read_spec};
use av_panorama::raster::{Raster, Region, Rgb};
use av_sfmdata::{SfmData, View};
use clap::{Arg, ArgMatches, value_parser};

use super::storage::StorageType;

/// The metadata of a view that names its warped image.
pub const NAME: &str = "AliceVision:warpedPath";
/// The metadata of a view that says which view it was before its image was warped.
pub const PREVIOUS: &str = "AliceVision:previousViewId";

/// Where an image is in the panorama.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub region: Region,
    pub panorama: (usize, usize),
}

impl Place {
    pub fn read(path: &Path) -> anyhow::Result<Self> {
        let spec = read_spec(path)?;
        let number = |name: &str| -> anyhow::Result<i64> {
            spec.metadata
                .get(&format!("AliceVision:{name}"))
                .and_then(|text| text.trim().parse().ok())
                .with_context(|| format!("'{}' has no metadata {name}", path.display()))
        };
        let size = |name| anyhow::Ok(usize::try_from(number(name)?)?);
        let panorama = (size("panoramaWidth")?, size("panoramaHeight")?);
        if panorama.0 == 0 || panorama.1 == 0 {
            bail!("the size of the panorama in '{}' is empty", path.display());
        }
        Ok(Self {
            region: Region {
                left: number("offsetX")?,
                top: number("offsetY")?,
                width: spec.width as i64,
                height: spec.height as i64,
            },
            panorama,
        })
    }

    pub fn add_to(&self, attributes: &mut BTreeMap<String, Attribute>) {
        for (name, value) in [
            ("offsetX", self.region.left),
            ("offsetY", self.region.top),
            ("panoramaWidth", self.panorama.0 as i64),
            ("panoramaHeight", self.panorama.1 as i64),
        ] {
            attributes.insert(format!("AliceVision:{name}"), Attribute::Int(value as i32));
        }
    }
}

pub fn name(view: &View) -> anyhow::Result<&str> {
    let name = view.image.metadata.get(NAME);
    name.map(String::as_str).with_context(|| {
        format!(
            "view {} does not name its warped image; the scene has to be that of panoramaSeams",
            view.id
        )
    })
}

/// The file with an image's colours, or with `_mask` or `_weight` that of these.
pub fn file(folder: &Path, name: &str, suffix: &str) -> PathBuf {
    folder.join(format!("{name}{suffix}.exr"))
}

pub fn read_map(path: &Path) -> anyhow::Result<Raster<f32>> {
    let map = read_exr_map(path)?;
    Ok(Raster::new(map.width, map.height, map.values))
}

/// The colours of an image as they are stored.
pub fn read_colors(path: &Path, colors: &ColorConfig) -> anyhow::Result<Raster<Rgb>> {
    let image = read_rgba_in(path, "no_conversion", colors)?;
    let pixels = image.pixels.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
    Ok(Raster::new(image.width, image.height, pixels))
}

/// The views that have a camera, with their warped images' names.
pub fn views(sfm: &SfmData) -> anyhow::Result<Vec<(&View, &str)>> {
    sfm.views
        .values()
        .filter(|view| sfm.camera(view).is_some())
        .map(|view| Ok((view, name(view)?)))
        .collect()
}

pub fn load(path: &str) -> anyhow::Result<SfmData> {
    av_sfmdata::load(Path::new(path))
        .with_context(|| format!("the input SfMData file '{path}' cannot be read"))
}

pub fn path_argument(name: &'static str, short: Option<char>) -> Arg {
    let argument = Arg::new(name).long(name).value_name("path").required(true);
    match short {
        Some(short) => argument.short(short),
        None => argument,
    }
}

pub fn integer(name: &'static str, default: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name("number")
        .value_parser(value_parser!(i64))
        .allow_negative_numbers(true)
        .default_value(default)
}

pub fn storage_argument() -> Arg {
    Arg::new("storageDataType")
        .long("storageDataType")
        .value_parser(StorageType::parse)
        .default_value("float")
        .help("How to store the numbers: float, half, halfFinite or auto.")
}

pub fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("has a value").clone()
}

pub fn text<'a>(matches: &'a ArgMatches, name: &str) -> &'a str {
    matches.get_one::<String>(name).expect("has a value")
}

pub fn start_threads(matches: &ArgMatches, limit: usize) -> anyhow::Result<()> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(matches, limit))
        .build_global()
        .context("cannot start the threads")
}
