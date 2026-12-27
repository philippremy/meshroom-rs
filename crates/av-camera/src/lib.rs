//! Camera models and geometry.
//!
//! Ports the upstream modules: camera, geometry.

mod distort;
mod distortion;
mod intrinsic;
mod lie;
pub mod projection;
mod projector;
mod undistort;

pub use distortion::{Distortion, DistortionKind, Undistortion, UndistortionKind};
pub use intrinsic::{CameraModel, FisheyeCircle, FocalAxis, InitMode, Intrinsic, Projection};
pub use lie::{rotation_exp, rotation_log};
pub use projector::{MAX_DISTORTION, Projected, Projector};
