//! Structure from motion and calibration.
//!
//! Ports the upstream modules: sfm, calibration.

mod area;
pub mod bootstrap;
pub mod bundle;
pub mod relative_pose;
mod score;

pub use area::hull_area;
pub use score::coverage_score;
