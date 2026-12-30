//! Multiple view geometry.
//!
//! Ports the upstream modules: multiview, linearProgramming.

mod absolute;
mod essential;
mod fundamental;
mod homography;
pub mod kernels;
mod linear;
mod nview;
mod polynomial;
mod relative;
pub mod rotation_averaging;

pub use absolute::three_point_poses;
pub use essential::{five_points, five_points_rays};
pub use fundamental::{eight_points, seven_points, seven_points_spherical, ten_points};
pub use homography::four_points;
pub use nview::point_from_rays;
pub use relative::{Motion, motion_from_essential, rotation, triangulate, triangulate_in_front};

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
