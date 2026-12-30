//! Calibrating cameras: checkerboards and the distortion of lenses, charts for the colors, and
//! giving a scene a calibration made beforehand.
//!
//! Ports the upstream module calibration.

pub mod apply;
pub mod checkerboard;
pub mod color_checker;
pub mod lens;
pub mod undistortion;
