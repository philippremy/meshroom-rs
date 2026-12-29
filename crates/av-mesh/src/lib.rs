//! Meshing, mesh processing and texturing.
//!
//! Ports the upstream modules: mesh, mvsData, mvsUtils, fuseCut, sfmMvsUtils.
//!
//! So far only the part of mvsUtils that the depth map steps need: the cameras of a scene as
//! the images to work on have them, the choice of views to compare with, the blending of tiles
//! and the filtering of depth maps against each other.

mod bvh;
mod cameras;
mod clean;
mod closest;
mod colored;
mod decimate;
mod filter;
mod filtering;
mod formats;
pub mod geometry;
mod graph_cut;
pub mod hexahedron;
mod maps;
mod march;
mod mesher;
mod point_cloud;
pub mod scans;
mod select;
pub mod space;
mod subdivide;
mod tetra;
mod textured;
mod texturing;
mod tiles;
mod unwrap;
mod uvatlas;
mod views;
mod visibility;

pub use bvh::{Hit, RayMesh, TriangleBvh};
pub use cameras::{Camera, Cameras, Error};
pub use clean::{Cleaner, post_process, remove_free_points};
pub use closest::point_triangle;
pub use colored::{ColoredMesh, NONE as NO_COLOR, Surface, TextureSource};
pub use decimate::{decimate, decimate_within};
pub use filter::{FilterSettings, ViewMaps, consistent_views, filter};
pub use filtering::ReadError;
pub use formats::{MeshFormat, Scene, SceneMaterial, SceneMesh, WriteOptions, write_scene};
pub use graph_cut::{GraphFiller, GraphSettings};
pub use maps::DepthSimMaps;
pub use march::{Geometry, RayMarching};
pub use mesher::{HallucinationFilter, Mesh, Mesher};
pub use point_cloud::{CloudSettings, FuseParams, PointCloud, VertexInfo};
pub use select::{ViewAngles, nearest_cameras, nearest_cameras_in_image};
pub use subdivide::subdivide;
pub use tetra::{Edge, Facet, Index, NO_CELL, NO_VERTEX, Tetrahedralization};
pub use textured::{Material, TexturedMesh, format_g9, texture_id};
pub use texturing::{
    Error as TexturingError, Image3, Inputs, Params as TextureParams, generate_textures,
    laplacian_pyramid,
};
pub use tiles::{Region, TileMerge, TileParams, one_tile, tile_regions};
pub use unwrap::{UnwrapError, unwrap_charts};
pub use uvatlas::{Chart, UvAtlas, unwrap_basic};
pub use views::{Projection, Views};
pub use visibility::{PointTree, Remapping, Visibility, pull, push, reference_points};
