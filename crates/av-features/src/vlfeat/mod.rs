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
mod tests {
    use super::Buffers;
    use super::covdet::{Detector, Options};
    use super::sift::Sift;

    const SIZE: usize = 64;

    /// A bright round blob in the middle of a dark image.
    fn blob() -> Vec<f32> {
        (0..SIZE * SIZE)
            .map(|i| {
                let x = (i % SIZE) as f32 - 32.0;
                let y = (i / SIZE) as f32 - 32.0;
                (-(x * x + y * y) / 50.0).exp()
            })
            .collect()
    }

    #[test]
    fn detector_finds_a_blob() {
        let options = Options {
            first_octave: -1,
            octave_resolution: 3,
            peak_threshold: 0.01,
            edge_threshold: 10.0,
        };
        let mut buffers = Buffers::default();
        let detector = Detector::new(&blob(), SIZE, SIZE, &options, &mut buffers).unwrap();
        let features = detector.detect(&mut buffers);
        assert_eq!(features.len(), 1);
        let frame = features[0].frame;
        assert!((frame.x - 32.0).abs() < 0.1 && (frame.y - 32.0).abs() < 0.1);
        assert!(Detector::new(&[0.0; 100], 10, 10, &options, &mut buffers).is_none());
    }

    #[test]
    fn sift_describes_a_blob() {
        let mut sift = Sift::new(SIZE, SIZE, 3, 0, &mut Buffers::default());
        sift.peak_threshold = 0.01;
        let mut more = sift.first_octave(&blob());
        let mut described = 0;
        while more {
            for keypoint in sift.detect() {
                for angle in sift.orientations(&keypoint) {
                    let descriptor = sift.descriptor(&keypoint, angle).unwrap();
                    let squares: f32 = descriptor.iter().map(|v| v * v).sum();
                    assert!((squares - 1.0).abs() < 0.01);
                    described += 1;
                }
            }
            more = sift.next_octave();
        }
        assert!(described > 0);
    }
}
