//! The steps `imageProcessing` takes an image through, and what becomes of its size, metadata
//! and camera.
//!
//! Ports the upstream module imageProcessing.

use av_camera::Intrinsic;
use av_image::filters::{self, Noise, NonLocalMeans, Pixel, Size};
use av_image::{Filter, contains, resize_with, sample_linear};
use av_sfmdata::ImageInfo;
use nalgebra::Vector2;
use rayon::prelude::*;

/// What to do, in this order. By default, nothing.
#[derive(Clone, Debug, Default)]
pub struct Steps {
    /// The color, 0 to 2, that all three become.
    pub channel: Option<usize>,
    /// Makes up for exposures that differ from this one.
    pub exposure: Option<f64>,
    pub fix_non_finite: bool,
    pub vignetting: bool,
    pub chromatic_aberration: bool,
    /// Removes the camera's distortion.
    pub undistort: bool,
    pub resize: Option<Resize>,
    /// Turns the image as its metadata says.
    pub reorient: bool,
    /// 1 is the contrast there is.
    pub contrast: Option<f32>,
    /// The side of the square a median is taken of.
    pub median: Option<usize>,
    pub sharpen: Option<Sharpen>,
    pub bilateral: Option<Bilateral>,
    pub equalize: Option<Equalize>,
    pub fill_holes: bool,
    pub noise: Option<(Noise, bool)>,
    pub non_local_means: Option<NonLocalMeans>,
    /// Only the metadata.
    pub pixel_aspect_ratio: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resize {
    /// Up to 1.
    pub scale: f64,
    /// In pixels, if there is a limit.
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    /// Makes pixels square that are not.
    pub square: Option<Square>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Square {
    ByWidth,
    ByHeight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sharpen {
    pub width: f32,
    pub contrast: f32,
    pub threshold: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bilateral {
    pub diameter: usize,
    pub space: f64,
    pub color: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Equalize {
    pub grid: usize,
    pub limit: f64,
}

/// What an image is after the steps.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub image: ImageInfo,
    pub camera: Option<Intrinsic>,
    /// The image was turned, but its lens model cannot be.
    pub lens_left_behind: bool,
}

impl Resize {
    /// The factors along x and y, and the new size.
    fn of(&self, (width, height): Size, ratio: f64) -> (Vector2<f64>, Size) {
        let square = match self.square {
            Some(Square::ByWidth) => Vector2::new(ratio, 1.0),
            Some(Square::ByHeight) => Vector2::new(1.0, 1.0 / ratio),
            None => Vector2::new(1.0, 1.0),
        };
        let full = Vector2::new(width as f64, height as f64).component_mul(&square);
        let limit = |most: Option<u32>, size: f64| most.map_or(1.0, |most| f64::from(most) / size);
        let scale = (self.scale)
            .min(limit(self.max_width, full.x))
            .min(limit(self.max_height, full.y));
        // Down, but not because of how numbers are rounded.
        let size = full.map(|v| (v * scale + 1e-6).floor().max(1.0) as usize);
        (square * scale, (size.x, size.y))
    }
}

/// The EXIF orientation of an image that is not upright.
fn orientation(image: &ImageInfo) -> Option<i32> {
    image.orientation().filter(|o| (2..=8).contains(o))
}

/// How much wider than high the camera's pixels are, for a camera that says it.
fn pixel_aspect_ratio(camera: Option<&Intrinsic>) -> f64 {
    camera
        .map(Intrinsic::pixel_aspect_ratio)
        .filter(|ratio| ratio.is_normal() && *ratio > 0.0)
        .unwrap_or(1.0)
}

impl Steps {
    /// What the steps make of an image of this size and its camera, without its pixels.
    pub fn outcome(&self, image: &ImageInfo, camera: Option<&Intrinsic>, size: Size) -> Outcome {
        let mut image = image.clone();
        let mut camera = camera.cloned();
        let mut size = size;
        let mut lens_left_behind = false;
        if self.undistort
            && let Some(camera) = &mut camera
        {
            camera.distortion = None;
            camera.undistortion = None;
        }
        if let Some(resize) = &self.resize {
            let (factor, new) = resize.of(size, pixel_aspect_ratio(camera.as_ref()));
            if let Some(camera) = &mut camera {
                camera.rescale(factor, (new.0 as u32, new.1 as u32));
            }
            if resize.square.is_some() {
                put(&mut image, "PixelAspectRatio", "1");
            }
            size = new;
        }
        if self.reorient
            && let Some(orientation) = orientation(&image)
        {
            if orientation >= 5 {
                size = (size.1, size.0);
                if let Some(ratio) = image.pixel_aspect_ratio() {
                    put(&mut image, "PixelAspectRatio", &(1.0 / ratio).to_string());
                }
            }
            if let Some(camera) = &mut camera {
                lens_left_behind = !camera.reorient(orientation);
            }
            for name in ["Orientation", "Exif:Orientation"] {
                if name == "Orientation" || image.metadata.contains_key(name) {
                    put(&mut image, name, "1");
                }
            }
        }
        if let Some(ratio) = self.pixel_aspect_ratio {
            put(&mut image, "PixelAspectRatio", &ratio.to_string());
        }
        (image.width, image.height) = (size.0 as _, size.1 as _);
        Outcome {
            image,
            camera,
            lens_left_behind,
        }
    }

    /// Takes an image through the steps. The size is then that of the [`Outcome`].
    pub fn process(
        &self,
        mut pixels: Vec<Pixel>,
        mut size: Size,
        image: &ImageInfo,
        camera: Option<&Intrinsic>,
    ) -> (Vec<Pixel>, Size) {
        if let Some(channel) = self.channel {
            pixels.par_iter_mut().for_each(|p| {
                let v = p[channel];
                p[..3].fill(v);
            });
        }
        if let Some(wanted) = self.exposure {
            let exposure = image.exposure_setting().standard_exposure();
            if wanted > 0.0 && exposure > 0.0 {
                let factor = (wanted / exposure) as f32;
                brighten(&mut pixels, |_, _| factor, size);
            } else {
                tracing::warn!("{}: its exposure is not known and is kept", image.path);
            }
        }
        if self.fix_non_finite || self.fill_holes {
            let fixed = filters::fix_non_finite(&mut pixels, size);
            tracing::debug!("fixed {fixed} pixels that were not finite");
        }
        if self.vignetting
            && let Some(lens) = Vignetting::of(image)
        {
            brighten(&mut pixels, |x, y| lens.gain(x, y), size);
        }
        if self.chromatic_aberration
            && let Some(lens) = ChromaticAberration::of(image)
        {
            pixels = lens.remove(&pixels, size);
        }
        if self.undistort
            && let Some(camera) = camera.filter(|c| c.has_distortion())
        {
            pixels = undistort(&pixels, size, camera);
        }
        if let Some(resize) = &self.resize {
            let (_, new) = resize.of(size, pixel_aspect_ratio(camera));
            if new != size {
                // As OpenImageIO chooses.
                let filter = if new.0 > size.0 || new.1 > size.1 {
                    Filter::BlackmanHarris
                } else {
                    Filter::Lanczos3
                };
                let values = pixels.as_flattened();
                let out = resize_with(values, size.0, size.1, 4, new.0, new.1, filter);
                pixels = out.as_chunks::<4>().0.to_vec();
                size = new;
            }
        }
        if self.reorient
            && let Some(orientation) = orientation(image)
        {
            (pixels, size) = filters::reorient(pixels, size, orientation);
        }
        if let Some(contrast) = self.contrast {
            filters::contrast(&mut pixels, contrast);
        }
        if let Some(side) = self.median {
            pixels = filters::median(&pixels, size, side);
        }
        if let Some(s) = self.sharpen {
            pixels = filters::sharpen(&pixels, size, s.width, s.contrast, s.threshold);
        }
        if let Some(b) = self.bilateral {
            pixels = filters::bilateral(&pixels, size, b.diameter, b.space, b.color);
        }
        if let Some(e) = self.equalize {
            filters::equalize_histogram(&mut pixels, size, e.grid, e.limit);
        }
        if self.fill_holes {
            filters::fill_holes(&mut pixels, size);
        }
        if let Some((kind, same_for_all)) = self.noise {
            filters::noise(&mut pixels, size, kind, same_for_all);
        }
        if let Some(options) = self.non_local_means {
            filters::non_local_means(&mut pixels, size, options);
        }
        (pixels, size)
    }
}

fn put(image: &mut ImageInfo, name: &str, value: &str) {
    image.metadata.insert(name.to_owned(), value.to_owned());
}

/// Multiplies the colors by a factor for each column and row.
fn brighten(pixels: &mut [Pixel], factor: impl Fn(usize, usize) -> f32 + Sync, size: Size) {
    (pixels.par_chunks_mut(size.0.max(1)).enumerate()).for_each(|(y, line)| {
        for (x, p) in line.iter_mut().enumerate() {
            let factor = factor(x, y);
            p[..3].iter_mut().for_each(|v| *v *= factor);
        }
    });
}

/// The image without the distortion of its camera. Where that shows nothing it is black.
fn undistort(pixels: &[Pixel], (width, height): Size, camera: &Intrinsic) -> Vec<Pixel> {
    let mut out = vec![[0.0, 0.0, 0.0, 1.0]; pixels.len()];
    (out.par_chunks_mut(width.max(1)).enumerate()).for_each(|(y, line)| {
        for (x, out) in line.iter_mut().enumerate() {
            let place = camera.image_to_camera(Vector2::new(x as f64, y as f64));
            let seen = camera.camera_to_image(camera.add_distortion(place));
            if contains(width, height, seen.y, seen.x) {
                *out = sample_linear(pixels, width, height, seen.y as f32, seen.x as f32);
            }
        }
    });
    out
}

/// The numbers under these names after `AliceVision:`, which `cameraInit` writes for lenses it
/// has a profile of. `None` unless all are there.
fn numbers<const N: usize>(image: &ImageInfo, names: [&str; N]) -> Option<[f32; N]> {
    let mut found = [0.0; N];
    for (found, name) in found.iter_mut().zip(names) {
        let text = image.metadata.get(&format!("AliceVision:{name}"))?;
        *found = text.trim().parse().ok()?;
    }
    Some(found)
}

/// How a lens darkens the corners, by Adobe's model. The lengths are parts of the image's
/// sides.
struct Vignetting {
    focal: [f32; 2],
    centre: [f32; 2],
    size: [f32; 2],
    gains: [f32; 4],
}

impl Vignetting {
    fn of(image: &ImageInfo) -> Option<Self> {
        let [fx, fy, cx, cy, a, b, c] = numbers(
            image,
            [
                "VignParamFocX",
                "VignParamFocY",
                "VignParamCenterX",
                "VignParamCenterY",
                "VignParam1",
                "VignParam2",
                "VignParam3",
            ],
        )?;
        // The first terms of the reciprocal of 1 + a r² + b r⁴ + c r⁶.
        let gains = [
            -a,
            a * a - b,
            -(a * a * a - 2.0 * a * b + c),
            a * a * a * a + b * b + 2.0 * a * c - 3.0 * a * a * b,
        ];
        (fx != 0.0 && fy != 0.0).then_some(Self {
            focal: [fx, fy],
            centre: [cx, cy],
            size: [image.width as f32, image.height as f32],
            gains,
        })
    }

    fn gain(&self, x: usize, y: usize) -> f32 {
        let at = |k: usize, p: usize| (p as f32 / self.size[k] - self.centre[k]) / self.focal[k];
        let (x, y) = (at(0, x), at(1, y));
        let square = x * x + y * y;
        let [a, b, c, d] = self.gains;
        1.0 + square * (a + square * (b + square * (c + square * d)))
    }
}

/// How differently a lens shows red and blue than green, by Adobe's model.
struct ChromaticAberration {
    /// In pixels.
    focal: [f32; 2],
    centre: [f32; 2],
    /// Three parameters of the distance from the centre, and a factor.
    red: [f32; 4],
    blue: [f32; 4],
}

impl ChromaticAberration {
    fn of(image: &ImageInfo) -> Option<Self> {
        let [mut fx, mut fy, cx, cy] = numbers(
            image,
            [
                "CAGreenFocX",
                "CAGreenFocY",
                "CAGreenCenterX",
                "CAGreenCenterY",
            ],
        )?;
        let red = numbers(
            image,
            [
                "CARedGreenParam1",
                "CARedGreenParam2",
                "CARedGreenParam3",
                "CARedGreenScaleFactor",
            ],
        )?;
        let blue = numbers(
            image,
            [
                "CABlueGreenParam1",
                "CABlueGreenParam2",
                "CABlueGreenParam3",
                "CABlueGreenScaleFactor",
            ],
        )?;
        let size = [image.width as f32, image.height as f32];
        let longer = size[0].max(size[1]);
        // The profile may leave the focal length to the picture.
        let known = |name, side: f32| {
            let [sensor] = numbers(image, [name])?;
            Some(side * image.focal_length()? as f32 / sensor / longer)
        };
        if fx == 0.0 {
            fx = known("SensorWidth", size[0])?;
        }
        if fy == 0.0 {
            fy = known("SensorHeight", size[1])?;
        }
        (fx > 0.0 && fy > 0.0).then_some(Self {
            focal: [fx * longer, fy * longer],
            centre: [cx * size[0], cy * size[1]],
            red,
            blue,
        })
    }

    /// Moves red and blue to where green is.
    fn remove(&self, pixels: &[Pixel], (width, height): Size) -> Vec<Pixel> {
        let mut out = pixels.to_vec();
        (out.par_chunks_mut(width.max(1)).enumerate()).for_each(|(v, line)| {
            for (u, out) in line.iter_mut().enumerate() {
                let x = (u as f32 - self.centre[0]) / self.focal[0];
                let y = (v as f32 - self.centre[1]) / self.focal[1];
                let square = x * x + y * y;
                for (channel, [a, b, c, factor]) in [(0, self.red), (2, self.blue)] {
                    let radial = 1.0 + square * (a + square * (b + square * c));
                    let column = factor * radial * x * self.focal[0] + self.centre[0];
                    let row = factor * radial * y * self.focal[1] + self.centre[1];
                    let seen = contains(width, height, f64::from(row), f64::from(column));
                    out[channel] = if seen {
                        sample_linear(pixels, width, height, row, column)[channel]
                    } else {
                        0.0
                    };
                }
            }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use av_camera::{CameraModel, DistortionKind};

    fn camera(width: u32, height: u32) -> Intrinsic {
        let kind = Some(DistortionKind::RadialK3);
        let mut camera = Intrinsic::new(CameraModel::Pinhole, kind, None, width, height);
        camera.scale = Vector2::new(100.0, 150.0);
        if let Some(distortion) = &mut camera.distortion {
            distortion.params = vec![-0.1, 0.0, 0.0];
        }
        camera
    }

    fn info(metadata: &[(&str, &str)]) -> ImageInfo {
        let mut image = ImageInfo::default();
        for (name, value) in metadata {
            put(&mut image, name, value);
        }
        image
    }

    fn resize(scale: f64) -> Resize {
        Resize {
            scale,
            max_width: None,
            max_height: None,
            square: None,
        }
    }

    #[test]
    fn sizes_are_rounded_down_and_kept_within_the_limits() {
        let of = |resize: Resize, size, ratio| resize.of(size, ratio).1;
        // 0.29 * 100 is a little less than 29 to a computer.
        assert_eq!(of(resize(0.29), (100, 1001), 1.5), (29, 290));
        let most = |max_width, max_height| Resize {
            max_width,
            max_height,
            ..resize(1.0)
        };
        assert_eq!(of(most(Some(1920), None), (6016, 4016), 1.0), (1920, 1281));
        assert_eq!(of(most(Some(9000), Some(100)), (400, 200), 1.0), (200, 100));
        let squared = |square| Resize {
            max_width: Some(300),
            square: Some(square),
            ..resize(1.0)
        };
        assert_eq!(of(squared(Square::ByWidth), (200, 100), 2.0), (300, 75));
        assert_eq!(of(squared(Square::ByHeight), (200, 100), 2.0), (200, 50));
    }

    #[test]
    fn the_outcome_is_what_becomes_of_the_pixels() {
        let steps = Steps {
            undistort: true,
            resize: Some(Resize {
                square: Some(Square::ByWidth),
                ..resize(0.5)
            }),
            reorient: true,
            ..Steps::default()
        };
        let image = info(&[("Orientation", "6"), ("PixelAspectRatio", "1.5")]);
        let camera = camera(60, 40);
        let outcome = steps.outcome(&image, Some(&camera), (60, 40));
        let pixels = vec![[0.5, 0.5, 0.5, 1.0]; 60 * 40];
        let (pixels, size) = steps.process(pixels, (60, 40), &image, Some(&camera));
        assert_eq!(size, (20, 45));
        assert_eq!(pixels.len(), 20 * 45);
        assert_eq!((outcome.image.width, outcome.image.height), (20, 45));
        assert_eq!(outcome.image.metadata["Orientation"], "1");
        assert_eq!(outcome.image.metadata["PixelAspectRatio"], "1");
        assert!(!outcome.lens_left_behind);
        let camera = outcome.camera.unwrap();
        assert_eq!((camera.width, camera.height), (20, 45));
        assert_eq!(camera.scale, Vector2::new(75.0, 75.0));
        assert!(!camera.has_distortion());
    }

    #[test]
    fn exposures_are_made_equal_only_if_known() {
        let steps = Steps {
            exposure: Some(0.02),
            ..Steps::default()
        };
        let run = |image: &ImageInfo| steps.process(vec![[0.1; 4]], (1, 1), image, None).0[0];
        let known = info(&[("ExposureTime", "0.01"), ("FNumber", "1"), ("ISO", "100")]);
        let [r, _, _, a] = run(&known);
        assert!((r - 0.2).abs() < 1e-6 && a == 0.1);
        assert_eq!(run(&info(&[])), [0.1; 4]);
    }

    #[test]
    fn the_corners_get_brighter_and_colors_meet() {
        let mut image = info(&[
            ("AliceVision:VignParamFocX", "1"),
            ("AliceVision:VignParamFocY", "1"),
            ("AliceVision:VignParamCenterX", "0.5"),
            ("AliceVision:VignParamCenterY", "0.5"),
            ("AliceVision:VignParam1", "-0.3"),
            ("AliceVision:VignParam2", "0"),
        ]);
        (image.width, image.height) = (40, 40);
        let steps = Steps {
            vignetting: true,
            chromatic_aberration: true,
            ..Steps::default()
        };
        let flat = vec![[0.5, 0.5, 0.5, 1.0]; 1600];
        // A parameter is missing.
        assert_eq!(steps.process(flat.clone(), (40, 40), &image, None).0, flat);
        put(&mut image, "AliceVision:VignParam3", "0");
        let (bright, _) = steps.process(flat.clone(), (40, 40), &image, None);
        let expected = 0.5 / (1.0 - 0.3 * 0.5);
        assert!((bright[0][0] - expected).abs() < 1e-2, "{:?}", bright[0]);
        assert_eq!(bright[20 * 40 + 20], [0.5, 0.5, 0.5, 1.0]);

        // Red is a tenth larger than green.
        for (name, value) in [
            ("CAGreenFocX", "1"),
            ("CAGreenFocY", "1"),
            ("CAGreenCenterX", "0.5"),
            ("CAGreenCenterY", "0.5"),
            ("CARedGreenScaleFactor", "1.1"),
            ("CABlueGreenScaleFactor", "1"),
        ] {
            put(&mut image, &format!("AliceVision:{name}"), value);
        }
        for color in ["Red", "Blue"] {
            for k in 1..=3 {
                put(
                    &mut image,
                    &format!("AliceVision:CA{color}GreenParam{k}"),
                    "0",
                );
            }
        }
        let ramp: Vec<Pixel> = (0..1600)
            .map(|k| {
                let x = (k % 40) as f32 - 20.0;
                [x / 1.1, x, x, 1.0]
            })
            .collect();
        let lens = ChromaticAberration::of(&image).unwrap();
        let found = lens.remove(&ramp, (40, 40));
        for x in 5..35 {
            let [r, g, b, a] = found[20 * 40 + x];
            assert!((r - g).abs() < 1e-4 && (b - g).abs() < 1e-4 && a == 1.0);
        }
    }
}
