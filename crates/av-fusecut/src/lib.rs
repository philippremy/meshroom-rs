//! Meshes from depth maps and laser scans: the points are joined into tetrahedra, a graph cut
//! tells full from empty ones, and the faces between them are the mesh.
//!
//! Ports the upstream module fuseCut.

mod graph_cut;
pub mod hexahedron;
mod march;
mod mesher;
mod point_cloud;
pub mod scans;
pub mod space;
mod tetra;

pub use graph_cut::{GraphFiller, GraphSettings};
pub use march::{Geometry, RayMarching};
pub use mesher::{HallucinationFilter, Mesher};
pub use point_cloud::{CloudSettings, FuseParams, PointCloud, VertexInfo};
pub use tetra::{Edge, Facet, Index, NO_CELL, NO_VERTEX, Tetrahedralization};
