//! Meshing, mesh processing and texturing.
//!
//! Ports the upstream modules: mesh, mvsData, mvsUtils, fuseCut, sfmMvsUtils.
//!
//! So far only the part of mvsUtils that the depth map steps need: the cameras of a scene as
//! the images to work on have them, the choice of views to compare with, the blending of tiles
//! and the filtering of depth maps against each other.

mod cameras;
mod clean;
mod filter;
mod filtering;
pub mod geometry;
mod graph_cut;
pub mod hexahedron;
mod maps;
mod march;
mod maxflow;
mod mesher;
mod point_cloud;
mod select;
pub mod space;
mod tetra;
mod tiles;

pub use cameras::{Camera, Cameras, Error};
pub use clean::{Cleaner, post_process, remove_free_points};
pub use filter::{FilterSettings, ViewMaps, consistent_views, filter};
pub use filtering::ReadError;
pub use graph_cut::{GraphFiller, GraphSettings};
pub use maps::DepthSimMaps;
pub use march::{Geometry, RayMarching};
pub use maxflow::MaxFlow;
pub use mesher::{HallucinationFilter, Mesh, Mesher};
pub use point_cloud::{CloudSettings, FuseParams, PointCloud, VertexInfo};
pub use select::{ViewAngles, nearest_cameras, nearest_cameras_in_image};
pub use tetra::{Edge, Facet, Index, NO_CELL, NO_VERTEX, Tetrahedralization};
pub use tiles::{Region, TileMerge, TileParams, one_tile, tile_regions};
