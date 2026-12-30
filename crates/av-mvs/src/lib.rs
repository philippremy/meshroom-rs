//! What the steps with depth maps share: the cameras of a scene as the images to work on have
//! them, the choice of views to compare with, the blending of tiles, the depth maps on disk and
//! their filtering against each other.
//!
//! Ports the upstream modules: mvsData, mvsUtils, and the depth map filter of fuseCut.

mod cameras;
mod filter;
pub mod geometry;
mod maps;
mod select;
mod tiles;

pub use cameras::{Camera, Cameras, Error};
pub use filter::{FilterSettings, ViewMaps, consistent_views, filter, pixel_size};
pub use maps::DepthSimMaps;
pub use select::{ViewAngles, nearest_cameras, nearest_cameras_in_image};
pub use tiles::{Region, TileMerge, TileParams, one_tile, tile_regions};
