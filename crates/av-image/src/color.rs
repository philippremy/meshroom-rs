//! Color conversion through AliceVision's OpenColorIO configuration, as upstream does it.

use std::path::{Path, PathBuf};

use crate::Error;

/// The linear color space a configuration must use to replace the one AliceVision ships.
const SCENE_LINEAR: &str = "scene-linear Rec.709-sRGB";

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

    /// Converts the RGBA pixels of the image at `path` from the color space `source` to the
    /// configuration's linear one.
    pub(crate) fn to_linear(
        &self,
        path: &Path,
        source: &str,
        width: usize,
        height: usize,
        pixels: &mut [[f32; 4]],
    ) -> Result<(), Error> {
        self.convert(path, source, "linear", width, height, pixels)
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

    fn convert(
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
