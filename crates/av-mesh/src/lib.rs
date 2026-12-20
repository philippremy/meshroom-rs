//! Meshing, mesh processing and texturing.
//!
//! Ports the upstream modules: mesh, mvsData, mvsUtils, fuseCut, sfmMvsUtils.
//!
//! So far only the part of mvsUtils that the depth map steps need: the cameras of a scene as
//! the images to work on have them, the choice of views to compare with, the blending of tiles
//! and the filtering of depth maps against each other.

mod cameras;
mod filter;
pub mod geometry;
mod maps;
mod select;
mod tiles;

pub use cameras::{Camera, Cameras, Error};
pub use filter::{FilterSettings, ViewMaps, consistent_views, filter};
pub use maps::DepthSimMaps;
pub use select::{ViewAngles, nearest_cameras, nearest_cameras_in_image};
pub use tiles::{Region, TileMerge, TileParams, one_tile, tile_regions};
