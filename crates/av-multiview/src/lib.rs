//! Multiple view geometry.
//!
//! Ports the upstream modules: multiview, linearProgramming.

mod essential;
mod fundamental;
mod homography;
pub mod kernels;
mod linear;
mod polynomial;
mod relative;

pub use essential::{five_points, five_points_rays};
pub use fundamental::{eight_points, seven_points, seven_points_spherical, ten_points};
pub use homography::four_points;
pub use relative::{Motion, motion_from_essential, rotation, triangulate, triangulate_in_front};

#[cfg(test)]
mod tests;
