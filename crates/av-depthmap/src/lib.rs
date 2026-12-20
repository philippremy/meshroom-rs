//! Depth maps on the GPU: upstream's `depthMap` library, with kernels in CubeCL.
//!
//! Only the normal map kernel is ported so far, as a prototype.

mod eigen;
mod math;
mod normal_map;

pub use math::Float3;
pub use normal_map::{Camera, normal_map};
