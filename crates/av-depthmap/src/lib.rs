//! Depth maps on the GPU: upstream's `depthMap` library, with kernels in CubeCL.
//!
//! A prototype: the normal map kernel, and the similarity volume of semi-global matching with
//! its optimisation and the depth map it gives.

mod camera;
mod depth_list;
mod eigen;
mod math;
mod normal_map;
mod optimize;
mod pyramid;
mod retrieve;
mod similarity;

pub use camera::Camera;
pub use depth_list::{DepthList, DepthListSettings, depth_list};
pub use math::Float3;
pub use normal_map::normal_map;
pub use optimize::OptimizeSettings;
pub use pyramid::Pyramid;
pub use retrieve::{DepthMap, RetrieveSettings};
pub use similarity::{SimilaritySettings, SimilarityVolume, View};
