//! AliceVision's SIFT describers on top of VLFeat: `SIFT`, `SIFT_float`, `SIFT_upright`
//! and DSP-SIFT, with the choice of which features to keep.

mod contrast;
mod dsp;
mod filter;
mod plain;

use crate::vlfeat::Buffers;
use crate::{DescriberType, Descriptors, Regions};

av_core::named_enum! {
    /// How many features to look for, or how carefully.
    Level as "level" {
        Low = "low",
        Medium = "medium",
        Normal = "normal",
        High = "high",
        Ultra = "ultra",
    }
}

av_core::named_enum! {
    /// How weak and crowded features are thrown out.
    ContrastFiltering as "contrast filtering" {
        Static = "Static",
        AdaptiveToMedianVariance = "AdaptiveToMedianVariance",
        NoFiltering = "NoFiltering",
        GridSortOctaves = "GridSortOctaves",
        GridSort = "GridSort",
        GridSortScaleSteps = "GridSortScaleSteps",
        GridSortOctaveSteps = "GridSortOctaveSteps",
        NonExtremaFiltering = "NonExtremaFiltering",
    }
}

/// What the user chooses.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// How many features to keep.
    pub preset: Level,
    /// How finely to sample the scales.
    pub quality: Level,
    pub contrast: ContrastFiltering,
    /// Spread the kept features over the image.
    pub grid_filtering: bool,
    /// Overrides the preset's number; 0 keeps it.
    pub max_features: usize,
    /// For [`ContrastFiltering::AdaptiveToMedianVariance`].
    pub relative_peak_threshold: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            preset: Level::Normal,
            quality: Level::Normal,
            contrast: ContrastFiltering::Static,
            grid_filtering: true,
            max_features: 0,
            relative_peak_threshold: 0.02,
        }
    }
}

const EDGE_THRESHOLD: f64 = 10.0;
/// The image is divided into this many cells each way.
const GRID: usize = 4;

/// One describer with its parameters, `SiftParams` and `DspSiftParams`.
#[derive(Clone, Debug)]
pub struct Describer {
    kind: DescriberType,
    /// Before the adjustment for small images.
    first_octave: i32,
    levels: usize,
    peak_threshold: f32,
    relative_peak_threshold: f32,
    contrast: ContrastFiltering,
    grid: usize,
    max_features: usize,
    /// The number of domain sizes DSP-SIFT averages over.
    domain_sizes: usize,
}

impl Describer {
    /// `None` if `kind` is not a SIFT describer.
    pub fn new(kind: DescriberType, options: &Options) -> Option<Describer> {
        use DescriberType::{DspSift, Sift, SiftFloat, SiftUpright};
        if !matches!(kind, Sift | SiftFloat | SiftUpright | DspSift) {
            return None;
        }
        let (max_features, peak_threshold) = match options.preset {
            Level::Low => (5000, 0.02),
            Level::Medium => (10_000, 0.01),
            Level::Normal => (20_000, 0.005),
            Level::High => (50_000, 0.001),
            Level::Ultra => (100_000, 0.0001),
        };
        let max_features = match options.max_features {
            0 => max_features,
            chosen => chosen,
        };
        Some(Describer {
            kind,
            first_octave: if options.quality == Level::Low { 1 } else { 0 },
            levels: match options.quality {
                Level::High | Level::Ultra => 6,
                _ => 3,
            },
            peak_threshold,
            relative_peak_threshold: options.relative_peak_threshold,
            contrast: options.contrast,
            grid: if options.grid_filtering { GRID } else { 0 },
            max_features,
            domain_sizes: match options.quality {
                Level::Low => 1,
                Level::Medium => 3,
                Level::Normal => 6,
                Level::High => 9,
                Level::Ultra => 10,
            },
        })
    }

    pub fn kind(&self) -> DescriberType {
        self.kind
    }

    /// The features of a gray image with values from 0 to 1, row by row. The work is
    /// shared by the threads of the current rayon pool; the result does not depend on
    /// their number. Pass the same `buffers` for the next image.
    pub fn describe(
        &self,
        image: &[f32],
        width: usize,
        height: usize,
        buffers: &mut Buffers,
    ) -> Regions {
        let image = &image[..width * height];
        match self.kind {
            DescriberType::DspSift => dsp::describe(self, image, width, height, buffers),
            DescriberType::SiftFloat => {
                plain::describe::<[f32; 128]>(self, image, width, height, buffers)
            }
            _ => plain::describe::<[u8; 128]>(self, image, width, height, buffers),
        }
    }

    /// Upstream's estimate of the memory that describing an image takes, in bytes.
    pub fn memory_needed(&self, width: usize, height: usize) -> u64 {
        let first_octave = self.first_octave_for(width, height);
        let scale = 2f64.powi(-first_octave);
        let full = ((width * height) as f64 * scale * scale) as u64;
        let smaller = (width.min(height).max(1) as f64).log2().floor();
        let octaves = (smaller as i32 - first_octave - 3).max(1);
        let pyramid: u64 = (0..octaves).map(|o| full >> (2 * o).min(63)).sum();
        let pyramid = pyramid * self.levels as u64 * 4;
        // The image, four pyramids and the descriptors.
        full * 16 + 4 * pyramid + self.max_features as u64 * 128 * 4
    }

    /// Small images are enlarged once more.
    fn first_octave_for(&self, width: usize, height: usize) -> i32 {
        self.first_octave - i32::from(width * height <= 3000 * 2000)
    }

    /// The threshold on the difference of Gaussians, or `None` for the filterings that
    /// keep everything and choose afterwards.
    fn detection_threshold(&self, image: &[f32], width: usize, height: usize) -> Option<f64> {
        let threshold = match self.contrast {
            ContrastFiltering::Static => self.peak_threshold,
            ContrastFiltering::AdaptiveToMedianVariance => {
                self.relative_peak_threshold * contrast::contrast_factor(image, width, height)
            }
            _ => return None,
        };
        Some(f64::from(threshold / self.levels as f32))
    }
}

/// A descriptor in the form a describer stores it, as RootSIFT: the square roots of the
/// values' shares of their sum.
trait Stored: Copy + Send + Sync {
    fn from_sift(descriptor: &[f32; 128]) -> Self;
    fn collect(descriptors: Vec<Self>) -> Descriptors;
}

fn root(values: &[f32; 128]) -> [f32; 128] {
    let sum = values.iter().fold(0.0, |sum, &v| sum + v);
    values.map(|v| 512.0 * (v / sum).sqrt())
}

impl Stored for [u8; 128] {
    fn from_sift(descriptor: &[f32; 128]) -> Self {
        // Values past 255 saturate. Upstream's cast is undefined there and keeps the low
        // byte on arm64, which turns the strongest values into weak ones.
        root(descriptor).map(|v| v as u8)
    }

    fn collect(descriptors: Vec<Self>) -> Descriptors {
        Descriptors::Bytes(descriptors)
    }
}

impl Stored for [f32; 128] {
    fn from_sift(descriptor: &[f32; 128]) -> Self {
        root(descriptor).map(f32::floor)
    }

    fn collect(descriptors: Vec<Self>) -> Descriptors {
        Descriptors::Floats(descriptors)
    }
}
