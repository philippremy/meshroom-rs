//! Numerics that several crates need: linear algebra on `nalgebra`'s matrices, and the random
//! numbers upstream draws.
//!
//! Ports part of the upstream module numeric.

mod angle;
mod hull;
mod matrix;
pub mod projection;
pub mod random;
pub mod svd;

pub use angle::{angle_between, angle_or_zero, angle_or_zero_divided};
pub use hull::hull_area;
pub use matrix::inverse;
