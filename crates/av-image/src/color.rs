//! Color conversion through AliceVision's OpenColorIO configuration, as upstream does it.

use std::path::{Path, PathBuf};

use crate::Error;

/// The linear color space a configuration must use to replace the one AliceVision ships.
const SCENE_LINEAR: &str = "scene-linear Rec.709-sRGB";

/// The color spaces upstream knows, by the names it gives the configuration, each with the
/// other names it takes for it.
const SPACES: [(&str, &[&str]); 21] = [
    ("linear", &[]),
    ("srgb", &[]),
    ("aces2065-1", &[]),
    ("acescg", &[]),
    ("rec709", &["aces_lut"]),
    (
        "Linear ARRI Wide Gamut 3",
        &[
            "lineararriwidegamut3",
            "lin_arri_wide_gamut_3",
            "input - arri - linear - alexa wide gamut",
            "lin_alexawide",
        ],
    ),
    (
        "ARRI LogC3 (EI800)",
        &[
            "arrilogc3(ei800)",
            "arri_logc3_ei800",
            "input - arri - v3 logc(ei800) - wide gamut",
            "logc3ei800_alexawide",
        ],
    ),
    (
        "Linear ARRI Wide Gamut 4",
        &["lineararriwidegamut4", "lin_arri_wide_gamut_4", "lin_awg4"],
    ),
    ("ARRI LogC4", &["arrilogc4", "arri_logc4"]),
    (
        "Linear BMD WideGamut Gen5",
        &["linearbmdwidegamutgen5", "lin_bmd_widegamut_gen5"],
    ),
    ("BMDFilm WideGamut Gen5", &["bmdfilm_widegamut_gen5"]),
    (
        "CanonLog2 CinemaGamut D55",
        &[
            "canonlog2cinemagamutd55",
            "canonlog2_cinemagamut_d55",
            "input - canon - canon - log2 - cinema gamut daylight",
            "canonlog2_cgamutday",
        ],
    ),
    (
        "CanonLog3 CinemaGamut D55",
        &[
            "canonlog3cinemagamutd55",
            "canonlog3_cinemagamut_d55",
            "input - canon - canon - log3 - cinema gamut daylight",
            "canonlog3_cgamutday",
        ],
    ),
    (
        "Linear CinemaGamut D55",
        &[
            "linearcinemagamutd55",
            "lin_cinemagamut_d55",
            "input - canon - linear - canon cinema gamut daylight",
            "lin_canoncgamutday",
        ],
    ),
    (
        "Linear V-Gamut",
        &[
            "linearv-gamut",
            "lin_vgamut",
            "input - panasonic - linear - v - gamut",
        ],
    ),
    (
        "V-Log V-Gamut",
        &[
            "v-logv-gamut",
            "vlog_vgamut",
            "input - panasonic - v - log - v - gamut",
        ],
    ),
    (
        "Linear REDWideGamutRGB",
        &[
            "linearredwidegamutrgb",
            "lin_redwidegamutrgb",
            "input - red - linear - redwidegamutrgb",
            "lin_rwg",
        ],
    ),
    (
        "Log3G10 REDWideGamutRGB",
        &[
            "log3g10redwidegamutrgb",
            "log3g10_redwidegamutrgb",
            "input - red - redlog3g10 - redwidegamutrgb",
            "rl3g10_rwg",
        ],
    ),
    (
        "Linear Venice S-Gamut3.Cine",
        &[
            "linearvenices-gamut3.cine",
            "lin_venice_sgamut3cine",
            "input - sony - linear - venice s-gamut3.cine",
        ],
    ),
    (
        "S-Log3 Venice S-Gamut3.Cine",
        &[
            "s-log3venices-gamut3.cine",
            "slog3_venice_sgamut3cine",
            "input - sony - s-log3 - venice s-gamut3.cine",
            "slog3_venice_sgamutcine",
        ],
    ),
    (NO_CONVERSION, &[]),
];

/// The name that stands for leaving the values of a file as they are.
pub(crate) const NO_CONVERSION: &str = "no_conversion";

/// The color space a program's option names, in any of upstream's spellings.
pub fn color_space(name: &str) -> Option<&'static str> {
    SPACES
        .iter()
        .find(|(space, others)| {
            space.eq_ignore_ascii_case(name) || others.iter().any(|o| o.eq_ignore_ascii_case(name))
        })
        .map(|&(space, _)| space)
}

/// The color configuration, if one is installed.
pub struct ColorConfig {
    config: Option<ocio::Config>,
}

impl ColorConfig {
    /// The configuration named by `ALICEVISION_OCIO`, else the one installed in
    /// `ALICEVISION_ROOT`.
    pub fn from_environment() -> Result<Self, Error> {
        let path = |name| std::env::var_os(name).map(PathBuf::from);
        Self::find(
            path("ALICEVISION_OCIO").as_deref(),
            path("ALICEVISION_ROOT").as_deref(),
        )
    }

    fn find(chosen: Option<&Path>, root: Option<&Path>) -> Result<Self, Error> {
        if let Some(chosen) = chosen.filter(|p| p.is_file()) {
            match load(chosen) {
                Ok(config) if config.role_color_space("scene_linear") == SCENE_LINEAR => {
                    return Ok(Self {
                        config: Some(config),
                    });
                }
                _ => tracing::warn!(
                    "ALICEVISION_OCIO is ignored: '{}' is not a configuration whose scene_linear \
                     role is '{SCENE_LINEAR}'",
                    chosen.display()
                ),
            }
        }
        let installed = root
            .map(|root| root.join("share/aliceVision/config.ocio"))
            .filter(|p| p.is_file());
        Ok(Self {
            config: installed.as_deref().map(load).transpose()?,
        })
    }

    /// A configuration that has no color spaces, so only what needs none can be converted.
    #[cfg(test)]
    pub(crate) fn empty() -> Self {
        Self { config: None }
    }

    /// Whether `name` is a color space of the configuration.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.config
            .as_ref()
            .is_some_and(|c| c.get_color_space(name).is_some())
    }

    /// Converts the RGBA pixels of the image at `path` from the color space `source` to sRGB.
    pub(crate) fn to_srgb(
        &self,
        path: &Path,
        source: &str,
        width: usize,
        height: usize,
        pixels: &mut [[f32; 4]],
    ) -> Result<(), Error> {
        self.convert(path, source, "sRGB", width, height, pixels)
    }

    /// Converts RGB pixels, three values each, from the color space `source` to `target`; the
    /// names are those of the configuration, and `linear` is its linear one. `path` is only
    /// named in errors.
    pub fn convert_rgb(
        &self,
        path: &Path,
        source: &str,
        target: &str,
        width: usize,
        height: usize,
        values: &mut [f32],
    ) -> Result<(), Error> {
        assert_eq!(values.len(), width * height * 3);
        self.convert_packed(path, source, target, width, height, 3, values)
    }

    /// The same for RGBA pixels, whose alpha is left alone.
    pub fn convert(
        &self,
        path: &Path,
        source: &str,
        target: &str,
        width: usize,
        height: usize,
        pixels: &mut [[f32; 4]],
    ) -> Result<(), Error> {
        self.convert_packed(
            path,
            source,
            target,
            width,
            height,
            4,
            pixels.as_flattened_mut(),
        )
    }

    /// The same for pixels that are multiplied by their alpha, if there is one: converted are
    /// the colors without it, as OpenImageIO does.
    pub(crate) fn convert_visible(
        &self,
        path: &Path,
        source: &str,
        target: &str,
        (width, height): (usize, usize),
        has_alpha: bool,
        pixels: &mut [[f32; 4]],
    ) -> Result<(), Error> {
        let divisor = |a: f32| if a >= f32::MIN_POSITIVE { a } else { 1.0 };
        if has_alpha {
            for p in &mut *pixels {
                let a = divisor(p[3]);
                p[..3].iter_mut().for_each(|v| *v /= a);
            }
        }
        self.convert(path, source, target, width, height, pixels)?;
        if has_alpha {
            for p in pixels {
                let a = divisor(p[3]);
                p[..3].iter_mut().for_each(|v| *v *= a);
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn convert_packed(
        &self,
        path: &Path,
        source: &str,
        target: &str,
        width: usize,
        height: usize,
        channels: usize,
        values: &mut [f32],
    ) -> Result<(), Error> {
        let config = self
            .config
            .as_ref()
            .ok_or_else(|| Error::NoColorConfig(path.to_owned()))?;
        // OpenImageIO's name for the linear color space of the configuration.
        fn name(name: &str) -> &str {
            if name.eq_ignore_ascii_case("linear") {
                "scene_linear"
            } else {
                name
            }
        }
        let failed = |source| Error::Color {
            path: path.to_owned(),
            source,
        };
        let processor = config
            .get_processor(name(source), name(target))
            .map_err(failed)?;
        let data = ocio::ImageData::F32(values);
        let mut image =
            ocio::PackedImageDesc::new(data, width, height, channels).map_err(failed)?;
        processor.default_cpu_processor().apply(&mut image);
        Ok(())
    }
}

fn load(path: &Path) -> Result<ocio::Config, Error> {
    let failed = |source| Error::ColorConfig {
        path: path.to_owned(),
        source,
    };
    // `ocio` takes text paths only.
    let text = path
        .to_str()
        .ok_or_else(|| failed(ocio::Error::msg("the path is not valid UTF-8")))?;
    ocio::Config::create_from_file(text).map_err(failed)
}
