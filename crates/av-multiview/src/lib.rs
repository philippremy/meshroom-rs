//! Multiple view geometry.
//!
//! Ports the upstream modules: multiview, linearProgramming.

mod essential;
mod fundamental;
mod homography;
pub mod kernels;
mod linear;
mod polynomial;

pub use essential::five_points;
pub use fundamental::{eight_points, seven_points, seven_points_spherical, ten_points};
pub use homography::four_points;

#[cfg(test)]
mod tests;
