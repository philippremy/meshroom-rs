//! What the three `LdrToHdr` programs share: the options they all have, and which images belong
//! together.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail, ensure};
use av_core::IndexT;
use av_hdr::brackets::{groups_by_intrinsic, scene_groups};
use av_image::{ColorConfig, color_space, is_raw, read_rgba_in};
use av_numeric::random::Mt19937;
use av_sfmdata::{SfmData, View};
use clap::{Arg, ArgMatches, value_parser};
use rayon::prelude::*;

pub fn required(name: &'static str) -> Arg {
    Arg::new(name).long(name).required(true)
}

pub fn count(name: &'static str, default: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name("integer")
        .value_parser(value_parser!(u32))
        .default_value(default)
}

fn integer(name: &'static str, default: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name("integer")
        .value_parser(value_parser!(i64))
        .allow_negative_numbers(true)
        .default_value(default)
}

pub fn brackets_argument() -> Arg {
    count("nbBrackets", "0")
        .short('b')
        .help("Bracket count per HDR image (0 means automatic).")
}

pub fn by_pass_argument() -> Arg {
    av_cli::boolean("byPass", false)
        .help("Bypass HDR creation and use a single bracket as the input for the next steps.")
}

pub fn quantization_argument() -> Arg {
    Arg::new("channelQuantizationPower")
        .long("channelQuantizationPower")
        .value_name("integer")
        .value_parser(value_parser!(u32).range(2..=16))
        .default_value("10")
        .help("Quantization level like 8 bits or 10 bits.")
}

pub fn color_space_argument() -> Arg {
    Arg::new("workingColorSpace")
        .long("workingColorSpace")
        .value_parser(|name: &str| {
            if name.eq_ignore_ascii_case("auto") {
                return Ok("auto");
            }
            color_space(name).ok_or_else(|| "not a color space this program knows".to_owned())
        })
        .default_value("auto")
        .help("Working color space: auto (linear for RAW images, else srgb), linear, srgb, aces2065-1, acescg, rec709, no_conversion, or that of a camera, such as 'ARRI LogC4'.")
}

pub fn range_arguments() -> [Arg; 2] {
    [
        integer("rangeStart", "-1").help("Range image index start."),
        integer("rangeSize", "1").help("Range size."),
    ]
}

pub fn seed_argument() -> Arg {
    integer("randomSeed", "5489").help("Seed of the random choices. -1 to use a random seed.")
}

pub fn method_argument() -> Arg {
    Arg::new("calibrationMethod")
        .long("calibrationMethod")
        .short('m')
        .value_parser(Method::parse)
        .default_value("auto")
        .help(
            "Method used for the camera calibration: auto (linear for RAW images, else debevec), \
             linear, debevec, grossberg, laguerre.",
        )
}

pub fn get<T: Clone + Send + Sync + 'static>(arguments: &ArgMatches, name: &str) -> T {
    arguments.get_one::<T>(name).expect("has a value").clone()
}

pub fn path(arguments: &ArgMatches, name: &str) -> PathBuf {
    PathBuf::from(get::<String>(arguments, name))
}

pub fn seed(arguments: &ArgMatches) -> u32 {
    match get::<i64>(arguments, "randomSeed") {
        -1 => {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |t| t.as_nanos() as u64);
            Mt19937::from_seed_sequence(&[time as u32, (time >> 32) as u32, std::process::id()])
                .next_u32()
        }
        seed => seed as u32,
    }
}

/// How many different values a channel is taken to have.
pub fn quantization(arguments: &ArgMatches) -> usize {
    1 << get::<u32>(arguments, "channelQuantizationPower")
}

/// Runs `work` on as many threads as the program may use.
pub fn on_threads<T: Send>(
    arguments: &ArgMatches,
    work: impl FnOnce() -> anyhow::Result<T> + Send,
) -> anyhow::Result<T> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build()
        .context("cannot start the threads")?
        .install(work)
}

/// How the camera's response is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Auto,
    Linear,
    Debevec,
    Grossberg,
    Laguerre,
}

impl Method {
    fn parse(name: &str) -> Result<Self, String> {
        match name.to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "linear" => Ok(Self::Linear),
            "debevec" => Ok(Self::Debevec),
            "grossberg" => Ok(Self::Grossberg),
            "laguerre" => Ok(Self::Laguerre),
            _ => Err("expected auto, linear, debevec, grossberg or laguerre".to_owned()),
        }
    }

    /// The method for a camera's images.
    pub fn of(self, raw: bool) -> Self {
        match self {
            Self::Auto if raw => Self::Linear,
            Self::Auto => Self::Debevec,
            method => method,
        }
    }
}

/// The groups of images that make one HDR image each, all of the same size.
pub struct Groups {
    pub scene: SfmData,
    /// The views of each, by rising exposure.
    pub views: Vec<Vec<IndexT>>,
    /// How many images a group has.
    pub size: usize,
    /// The groups of each intrinsic, all in the order of the intrinsics.
    pub by_intrinsic: BTreeMap<IndexT, Vec<usize>>,
}

impl Groups {
    pub fn load(arguments: &ArgMatches) -> anyhow::Result<Self> {
        let input = path(arguments, "input");
        let scene = av_sfmdata::load(&input).with_context(|| {
            format!(
                "The input SfMData file '{}' cannot be read.",
                input.display()
            )
        })?;
        ensure!(
            !scene.views.is_empty(),
            "The input SfMData contains no image."
        );
        let brackets: u32 = get(arguments, "nbBrackets");
        let views = scene_groups(&scene, brackets as usize)?;
        let Some(size) = views.first().map(Vec::len) else {
            bail!("None of the images of the input SfMData exists.");
        };
        ensure!(
            views.iter().all(|group| group.len() == size),
            "Exposure groups do not have a consistent number of brackets."
        );
        tracing::info!(
            "Number of brackets: {size}. It will generate {} HDR images.",
            views.len()
        );
        let mut seen = BTreeSet::new();
        if !views.iter().flatten().all(|id| seen.insert(id)) {
            tracing::warn!(
                "Some images are in more than one group: the exposures do not rise or fall from \
                 the first image of each group to its last. Set the number of brackets (nbBrackets)."
            );
        }
        let by_intrinsic = groups_by_intrinsic(&scene, &views)
            .context("the images of a group have to have one intrinsic, and the same")?;
        Ok(Self {
            scene,
            views,
            size,
            by_intrinsic,
        })
    }

    pub fn view(&self, id: IndexT) -> &View {
        &self.scene.views[&id]
    }

    /// Whether an intrinsic's images are RAW files. Upstream looks at the first image the program
    /// works on, and takes all others to be like that.
    pub fn is_raw(&self, intrinsic: IndexT) -> bool {
        let first = self.views[self.by_intrinsic[&intrinsic][0]][0];
        is_raw(Path::new(&self.view(first).image.path))
    }

    /// The color space an intrinsic's images are worked on in.
    pub fn color_space(&self, arguments: &ArgMatches, intrinsic: IndexT) -> &'static str {
        match get::<&'static str>(arguments, "workingColorSpace") {
            "auto" if self.is_raw(intrinsic) => "linear",
            "auto" => "srgb",
            name => name,
        }
    }

    /// The exposures of a group's images, which have to be known alike.
    pub fn exposures(&self, group: usize) -> anyhow::Result<Vec<f64>> {
        let settings: Vec<_> = self.views[group]
            .iter()
            .map(|&id| self.view(id).image.exposure_setting())
            .collect();
        let known = |s: &av_sfmdata::ExposureSetting| {
            (
                s.has_shutter(),
                s.has_f_number(),
                s.iso > 0.0 && s.iso.is_normal(),
            )
        };
        let exposures: Vec<f64> = settings.iter().map(|s| s.standard_exposure()).collect();
        ensure!(
            settings.iter().all(|s| known(s) == known(&settings[0]))
                && (exposures.len() < 2 || exposures.iter().all(|&e| e > 0.0)),
            "Camera exposure settings are inconsistent: {settings:?}"
        );
        Ok(exposures)
    }

    /// The images of a group, all of the same size.
    pub fn read_images(
        &self,
        group: usize,
        space: &str,
        colors: &ColorConfig,
    ) -> anyhow::Result<Images> {
        let images = self.views[group]
            .par_iter()
            .map(|&id| {
                let path = Path::new(&self.view(id).image.path);
                tracing::info!("Load {}", path.display());
                let image = read_rgba_in(path, space, colors)?;
                let pixels = image.pixels.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
                Ok(((image.width, image.height), pixels))
            })
            .collect::<Result<Vec<((usize, usize), Vec<[f32; 3]>)>, av_image::Error>>()?;
        let size = images[0].0;
        for (&id, (other, _)) in self.views[group].iter().zip(&images) {
            ensure!(
                *other == size,
                "the images of a group have to have the same size: '{}' has {}x{} pixels, not {}x{}",
                self.view(id).image.path,
                other.0,
                other.1,
                size.0,
                size.1
            );
        }
        Ok(Images {
            size,
            pixels: images.into_iter().map(|(_, pixels)| pixels).collect(),
        })
    }
}

pub struct Images {
    pub size: (usize, usize),
    pub pixels: Vec<Vec<[f32; 3]>>,
}

/// Which of `count` groups to work on.
pub fn range(arguments: &ArgMatches, count: usize) -> anyhow::Result<Range<usize>> {
    let (start, size): (i64, i64) = (get(arguments, "rangeStart"), get(arguments, "rangeSize"));
    if start == -1 {
        return Ok(0..count);
    }
    ensure!(
        start >= 0 && size >= 0 && start <= count as i64,
        "Range is incorrect."
    );
    Ok(start as usize..start.saturating_add(size).min(count as i64) as usize)
}

/// The file of an intrinsic: the path with the intrinsic in the place of `<INTRINSIC_ID>`, or if
/// it has none, the file with upstream's name in the same folder.
pub fn intrinsic_file(path: &Path, name: &str, intrinsic: IndexT, extension: &str) -> PathBuf {
    let text = path.to_string_lossy();
    if text.contains("<INTRINSIC_ID>") {
        return PathBuf::from(text.replace("<INTRINSIC_ID>", &intrinsic.to_string()));
    }
    path.with_file_name(format!("{name}_{intrinsic}.{extension}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let of = |start: &str, size: &str| {
            let command = clap::Command::new("test").args(range_arguments());
            let arguments = ["test", "--rangeStart", start, "--rangeSize", size];
            range(&command.try_get_matches_from(arguments).unwrap(), 5).ok()
        };
        assert_eq!(of("-1", "1"), Some(0..5));
        assert_eq!(of("1", "2"), Some(1..3));
        assert_eq!(of("4", "3"), Some(4..5));
        assert_eq!(of("5", "1"), Some(5..5));
        assert_eq!(of("6", "1"), None);
        assert_eq!(of("-2", "1"), None);
    }

    #[test]
    fn files_of_an_intrinsic() {
        let of = |path: &str| intrinsic_file(Path::new(path), "response", 7, "csv");
        assert_eq!(of("a/r_<INTRINSIC_ID>.csv"), Path::new("a/r_7.csv"));
        assert_eq!(of("a/response.csv"), Path::new("a/response_7.csv"));
    }

    #[test]
    fn automatic_method() {
        assert_eq!(Method::Auto.of(true), Method::Linear);
        assert_eq!(Method::Auto.of(false), Method::Debevec);
        assert_eq!(Method::Grossberg.of(true), Method::Grossberg);
    }
}
