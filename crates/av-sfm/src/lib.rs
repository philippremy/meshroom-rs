//! Structure from motion and calibration.
//!
//! Ports the upstream modules: sfm, calibration.

pub mod align;
mod area;
pub mod bootstrap;
pub mod bundle;
pub mod calibration;
pub mod checkerboard;
pub mod colorize;
pub mod expand;
pub mod filters;
pub mod lens;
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
pub mod undistortion;

pub use area::hull_area;
pub use score::coverage_score;
