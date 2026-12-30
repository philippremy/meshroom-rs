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
#[path = "../tests/unit/lib.rs"]
mod tests;
