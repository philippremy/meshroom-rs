//! Meshes: their files, cleaning, simplifying and texturing.
//!
//! Ports the upstream modules: mesh, sfmMvsUtils.

mod bvh;
mod clean;
mod closest;
mod colored;
mod decimate;
mod filtering;
mod formats;
mod mesh;
mod subdivide;
mod textured;
mod texturing;
mod unwrap;
mod uvatlas;
mod views;
mod visibility;

pub use bvh::{Hit, RayMesh, TriangleBvh};
pub use clean::{Cleaner, post_process, remove_free_points};
pub use closest::point_triangle;
pub use colored::{ColoredMesh, NONE as NO_COLOR, Surface, TextureSource};
pub use decimate::{decimate, decimate_within};
pub use filtering::ReadError;
pub use formats::{MeshFormat, Scene, SceneMaterial, SceneMesh, WriteOptions, write_scene};
pub use mesh::Mesh;
pub use subdivide::subdivide;
pub use textured::{Material, TexturedMesh, format_g9, texture_id};
pub use texturing::{
    Error as TexturingError, Image3, Inputs, Params as TextureParams, generate_textures,
    laplacian_pyramid,
};
pub use unwrap::{UnwrapError, unwrap_charts};
pub use uvatlas::{Chart, UvAtlas, unwrap_basic};
pub use views::{Projection, Views};
pub use visibility::{PointTree, Remapping, TreeError, Visibility, pull, push, reference_points};
