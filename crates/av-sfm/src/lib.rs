//! Structure from motion.
//!
//! Ports the upstream module sfm.

pub mod align;
mod area;
pub mod bootstrap;
pub mod bundle;
pub mod colorize;
pub mod expand;
pub mod filters;
pub mod local;
pub mod merge;
pub mod nodal;
pub mod panorama;
pub mod relative_pose;
pub mod resection;
pub mod rotation_averaging;
mod score;
pub mod similarity;
pub mod smoothness;
pub mod statistics;
pub mod transfer;
pub mod triangulation;

pub use area::hull_area;
pub use score::coverage_score;
