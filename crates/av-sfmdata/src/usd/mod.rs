//! Upstream's USD layout.
//!
//! Scene data lives in prims of its own under `/SfM`, with `av:` attributes. The landmarks are
//! in a binary layer of their own, brought in as a payload, and `/Cameras` repeats the cameras
//! as ordinary USD cameras for other tools.
//!
//! USD holds positions as `float`, and the scale and depth of observations as `half`, so
//! writing loses precision.

mod read;
mod write;

use nalgebra::{Matrix3, Vector3};
use openusd::gf::{Mat3d, Mat4d};

use crate::Pose;

pub use read::read;
pub use write::layers;

/// Bits of a landmark's `av:flags`.
const PARALLAX_ROBUST: u8 = 1 << 0;
const LOCKED: u8 = 1 << 1;

/// Upstream stores positions and rotations with y up and cameras looking down -z, which
/// flips the sign of y and z.
const AXES: [f64; 3] = [1.0, -1.0, -1.0];

/// The transformation from camera to world, as USD writes it: row by row, the translation in
/// the last row. The rotation block then has the layout of the world to camera rotation.
fn pose_matrix(pose: &Pose) -> Mat4d {
    let mut matrix = [0.0; 16];
    for row in 0..3 {
        for column in 0..3 {
            matrix[row * 4 + column] = AXES[row] * AXES[column] * pose.rotation[(row, column)];
        }
        matrix[12 + row] = AXES[row] * pose.center[row];
    }
    matrix[15] = 1.0;
    Mat4d(matrix)
}

/// The inverse of [`pose_matrix`]. The rotation block must be a rotation.
fn matrix_pose(matrix: &Mat4d) -> Pose {
    Pose {
        rotation: Matrix3::from_fn(|row, column| {
            AXES[row] * AXES[column] * matrix.0[row * 4 + column]
        }),
        center: Vector3::from_fn(|row, _| AXES[row] * matrix.0[12 + row]),
    }
}

fn rotation_matrix(rotation: &Matrix3<f64>) -> Mat3d {
    let mut matrix = [0.0; 9];
    for row in 0..3 {
        for column in 0..3 {
            matrix[row * 3 + column] = AXES[row] * AXES[column] * rotation[(row, column)];
        }
    }
    Mat3d(matrix)
}

fn matrix_rotation(matrix: &Mat3d) -> Matrix3<f64> {
    Matrix3::from_fn(|row, column| AXES[row] * AXES[column] * matrix.0[row * 3 + column])
}

#[cfg(test)]
#[path = "../../tests/unit/usd/mod.rs"]
mod tests;
