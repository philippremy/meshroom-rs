use nalgebra::{Matrix3, Vector3};

use super::*;

fn pose() -> Pose {
    Pose {
        rotation: Matrix3::new(0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0),
        center: Vector3::new(1.0, -2.5, 3.0),
    }
}

#[test]
fn pose_matrices_are_exact_inverses() {
    assert_eq!(matrix_pose(&pose_matrix(&pose())), pose());
    let rotation = pose().rotation;
    assert_eq!(matrix_rotation(&rotation_matrix(&rotation)), rotation);
}

#[test]
fn camera_looks_down_negative_z_with_y_up() {
    let matrix = pose_matrix(&Pose {
        rotation: Matrix3::identity(),
        center: Vector3::new(1.0, 2.0, 3.0),
    });
    assert_eq!(matrix.0[12..15], [1.0, -2.0, -3.0]);
}

#[test]
fn enums_have_upstreams_numbers() {
    use av_camera::InitMode;

    use crate::{ImageGroupKind, SubPoseStatus};

    assert_eq!(
        InitMode::ALL,
        [
            InitMode::None,
            InitMode::Calibrated,
            InitMode::Estimated,
            InitMode::Unknown
        ]
    );
    assert_eq!(
        SubPoseStatus::ALL,
        [
            SubPoseStatus::Uninitialized,
            SubPoseStatus::Estimated,
            SubPoseStatus::Constant
        ]
    );
    assert_eq!(
        ImageGroupKind::ALL,
        [ImageGroupKind::Set, ImageGroupKind::Sequence]
    );
}
