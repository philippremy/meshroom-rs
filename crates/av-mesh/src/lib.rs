//! Meshing, mesh processing and texturing.
//!
//! Ports the upstream modules: mesh, mvsData, mvsUtils, fuseCut, sfmMvsUtils.
//!
//! So far only the part of mvsUtils that the depth map steps need: the cameras of a scene as
//! the images to work on have them, and the choice of views to compare with.

mod cameras;
pub mod geometry;
mod maps;
mod select;

pub use cameras::{Camera, Cameras, Error};
pub use maps::{DepthSimMaps, TileParams};
pub use select::{ViewAngles, nearest_cameras, nearest_cameras_in_image};
