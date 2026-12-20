//! Depth maps on the GPU: upstream's `depthMap` library, with kernels in CubeCL.
//!
//! A prototype: the normal map kernel, and the similarity volume of semi-global matching with
//! its optimisation.

mod camera;
mod eigen;
mod math;
mod normal_map;
mod optimize;
mod pyramid;
mod similarity;

pub use camera::Camera;
pub use math::Float3;
pub use normal_map::normal_map;
pub use optimize::OptimizeSettings;
pub use pyramid::Pyramid;
pub use similarity::{SimilaritySettings, SimilarityVolume, View};
