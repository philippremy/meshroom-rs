use std::path::{Path, PathBuf};

use av_camera::{CameraModel, DistortionKind, FocalAxis, Intrinsic, UndistortionKind};
use av_features::DescriberType;
use nalgebra::{Matrix3, Vector2, Vector3};

use super::{archive, from_archive};
use crate::*;

fn image(name: &str) -> ImageInfo {
    ImageInfo {
        path: format!("/images/{name}.jpg"),
        width: 4000,
        height: 3000,
        metadata: [("Exif:Model".to_owned(), "x".to_owned())].into(),
    }
}

fn rotation(angle: f64) -> Matrix3<f64> {
    let (s, c) = angle.sin_cos();
    Matrix3::new(c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0)
}

fn camera_pose(angle: f64, x: f64) -> CameraPose {
    CameraPose {
        pose: Pose {
            rotation: rotation(angle),
            center: Vector3::new(x, -2.5, 1.0),
        },
        locked: true,
        rotation_only: false,
        removable: true,
        uncertainty: [0.0; 6],
    }
}

/// A scene with a plain camera, two cameras of a rig, one without a pose, an ancestor and
/// three kinds of lens.
fn scene() -> SfmData {
    let mut data = SfmData {
        features_folders: vec![PathBuf::from("/scene/features")],
        matches_folders: vec![PathBuf::from("/scene/matches")],
        ..SfmData::default()
    };
    let view = |id, pose, rig, intrinsic, independent| View {
        id,
        pose,
        rig,
        frame: Some(id + 100),
        image_group: Some(9),
        intrinsic: Some(intrinsic),
        resection: pose.map(|_| id),
        independent_pose: independent,
        image: image(&format!("v{id}")),
        ancestors: vec![11],
    };
    data.views.insert(1, view(1, Some(1), None, 2, true));
    data.views.insert(
        2,
        view(
            2,
            Some(2),
            Some(RigMember {
                rig: 5,
                sub_pose: 0,
            }),
            3,
            false,
        ),
    );
    data.views.insert(
        3,
        view(
            3,
            Some(2),
            Some(RigMember {
                rig: 5,
                sub_pose: 1,
            }),
            3,
            false,
        ),
    );
    data.views.insert(4, view(4, None, None, 4, true));
    data.image_groups.insert(9, ImageGroupKind::Sequence);
    data.ancestors.insert(11, image("ancestor"));

    let mut pinhole = Intrinsic::new(
        CameraModel::Pinhole,
        Some(DistortionKind::Brown),
        None,
        4000,
        3000,
    );
    pinhole.set_focal_length(30.0, 1.0, FocalAxis::Y);
    pinhole.set_initial_focal_length(29.0, 1.0, FocalAxis::Y);
    pinhole.sensor_width = 36.0;
    pinhole.sensor_height = 24.0;
    pinhole.serial_number = "serial".to_owned();
    pinhole.offset = Vector2::new(12.0, -7.5);
    pinhole.scale_locked = true;
    if let Some(d) = &mut pinhole.distortion {
        d.params = vec![0.1, -0.2, 0.3, 0.01, 0.02];
        d.locked = true;
    }
    data.intrinsics.insert(2, pinhole);

    let mut fisheye = Intrinsic::new(
        CameraModel::Equidistant,
        Some(DistortionKind::RadialK3Pt),
        None,
        4000,
        3000,
    );
    fisheye.set_focal_length(8.0, 1.0, FocalAxis::Y);
    fisheye.set_initial_focal_length(-1.0, 1.0, FocalAxis::Y);
    if let av_camera::Projection::Equidistant(circle) = &mut fisheye.projection {
        circle.center = Vector2::new(2000.0, 1500.0);
        circle.radius = 1400.0;
    }
    data.intrinsics.insert(3, fisheye);

    let mut anamorphic = Intrinsic::new(
        CameraModel::Pinhole,
        None,
        Some(UndistortionKind::Anamorphic4),
        4000,
        3000,
    );
    anamorphic.set_focal_length(40.0, 1.0, FocalAxis::Y);
    data.intrinsics.insert(4, anamorphic);

    data.poses.insert(1, camera_pose(0.3, 1.0));
    data.poses.insert(2, camera_pose(-0.2, 3.0));
    data.rigs.insert(
        5,
        Rig {
            sub_poses: vec![
                SubPose {
                    status: SubPoseStatus::Estimated,
                    pose: Pose {
                        rotation: rotation(0.1),
                        center: Vector3::new(0.5, 0.0, 0.0),
                    },
                },
                SubPose {
                    status: SubPoseStatus::Estimated,
                    pose: Pose {
                        rotation: rotation(0.2),
                        center: Vector3::new(-0.5, 0.25, 0.0),
                    },
                },
            ],
        },
    );
    data.landmarks.insert(
        3,
        Landmark {
            describer: DescriberType::DspSift,
            parallax_robust: true,
            locked: false,
            reference_view: Some(1),
            color: [0, 128, 255],
            position: Vector3::new(0.5, 0.25, 0.125),
            observations: [(
                1,
                Observation {
                    feature: Some(4),
                    position: Vector2::new(10.5, 20.25),
                    scale: 2.0,
                    depth: -1.0,
                },
            )]
            .into(),
        },
    );
    data.landmarks.insert(
        8,
        Landmark {
            describer: DescriberType::Sift,
            parallax_robust: false,
            locked: true,
            reference_view: None,
            color: [10, 20, 30],
            position: Vector3::new(-1.0, 2.0, -4.0),
            observations: Default::default(),
        },
    );
    data.survey_points.insert(
        1,
        vec![SurveyPoint {
            position: Vector3::new(1.0, 2.0, 3.0),
            observed: Vector2::new(4.0, 5.0),
            residual: Vector2::new(0.5, -0.5),
        }],
    );
    data
}

fn close(a: &Pose, b: &Pose) {
    assert!((a.rotation - b.rotation).norm() < 1e-12, "{a:?} {b:?}");
    assert!((a.center - b.center).norm() < 1e-12, "{a:?} {b:?}");
}

#[test]
fn everything_survives_a_round_trip() {
    let data = scene();
    let base = Path::new("/scene");
    let bytes = av_alembic::write_bytes(&archive(&data, Parts::ALL, base)).unwrap();
    let read = from_archive(&av_alembic::read_bytes(&bytes).unwrap(), base).unwrap();

    // Poses go through a matrix inverse.
    for (id, pose) in &data.poses {
        let got = &read.poses[id];
        close(&pose.pose, &got.pose);
        assert_eq!((pose.locked, pose.removable), (got.locked, got.removable));
    }
    for (id, rig) in &data.rigs {
        for (a, b) in rig.sub_poses.iter().zip(&read.rigs[id].sub_poses) {
            assert_eq!(a.status, b.status);
            close(&a.pose, &b.pose);
        }
    }
    let mut expected = data.clone();
    expected.poses = read.poses.clone();
    expected.rigs = read.rigs.clone();
    // The camera without a pose keeps its identifiers as they were.
    assert_eq!(read, expected);
}

#[test]
fn parts_can_be_left_out() {
    let parts = Parts {
        structure: false,
        surveys: false,
        ancestors: false,
        ..Parts::ALL
    };
    let base = Path::new("/scene");
    let read = from_archive(&archive(&scene(), parts, base), base).unwrap();
    assert!(read.landmarks.is_empty());
    assert!(read.survey_points.is_empty());
    assert!(read.ancestors.is_empty());
    assert_eq!(read.views.len(), 4);
}

/// Writes the scene for other programs to read: `AV_ABC_OUT=path cargo test -- --ignored`.
#[test]
#[ignore]
fn write_the_scene() {
    let path = std::env::var("AV_ABC_OUT").expect("AV_ABC_OUT");
    crate::save(&scene(), Path::new(&path), Parts::ALL).unwrap();
}
