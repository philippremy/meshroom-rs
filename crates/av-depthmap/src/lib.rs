//! Depth maps on the GPU: upstream's `depthMap` library, with kernels in CubeCL.
//!
//! A prototype: the normal map kernel, and semi-global matching from the images to a depth map.

#[cfg(any(feature = "cuda", feature = "rocm", feature = "vulkan"))]
use av_gpu as _;

mod backend;
mod camera;
mod depth_list;
mod downscale;
mod eigen;
mod gpu;
mod math;
mod normal_map;
mod optimize;
mod pyramid;
mod refine;
mod retrieve;
mod sgm;
mod similarity;

pub use backend::{Backend, client};
pub use camera::Camera;
pub use cubecl::prelude::Client;
pub use depth_list::{DepthList, DepthListSettings, depth_list};
pub use downscale::downscale;
pub use gpu::{Gpu, Request, Selection, gpus};
pub use math::Float3;
pub use normal_map::normal_map;
pub use optimize::OptimizeSettings;
pub use pyramid::Pyramid;
pub use refine::{RefineSettings, Refined, refine, smooth_thickness};
pub use retrieve::{DepthMap, RetrieveSettings};
pub use sgm::{Image, SgmSettings, image_pyramid, semi_global_matching};
pub use similarity::{SimilaritySettings, SimilarityVolume, View};
