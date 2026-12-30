//! The parts of VLFeat that AliceVision's SIFT describers use. BSD license, see
//! `COPYING` next to this file.
//!
//! Results are bit-exact with upstream's `aliceVision_vlsift` as Apple clang builds it
//! for arm64. That compiler fuses some `a * b + c` into one operation with a single
//! rounding, so a `mul_add` here is part of the result, and so is its absence.
//! `baseline/compare_sift.py` checks this against the upstream library.

pub mod covdet;
mod imopv;
mod math;
mod parallel;
mod scalespace;
pub mod sift;

pub use imopv::{Gradient, polar_gradient};

/// The large buffers that processing an image needs. Pass the same ones for the next
/// image: macOS's allocator keeps freed blocks of this size without reusing them well,
/// so that allocating them anew for every image makes the memory grow with each.
#[derive(Default)]
pub struct Buffers {
    /// Between the two passes of a separable convolution.
    columns: Vec<f32>,
    /// The covariant detector's Gaussian levels, one vector per octave.
    octaves: Vec<Vec<f32>>,
    /// Its difference of Gaussians of one octave.
    differences: Vec<f32>,
    /// The Gaussian levels and gradients of SIFT's current octave.
    gaussians: Vec<f32>,
    gradients: Vec<Gradient>,
}

/// A SIFT descriptor: 4×4 spatial bins of 8 orientations.
pub type Descriptor = [f32; 128];

// Upstream parity is checked by `baseline/compare_sift.py`, which needs the baseline
// build. These only check that the pieces work together.
#[cfg(test)]
#[path = "../../tests/unit/vlfeat/mod.rs"]
mod tests;
