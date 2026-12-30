use std::path::{Path, PathBuf};

use av_camera::{CameraModel, DistortionKind, FocalAxis, Intrinsic, UndistortionKind};
use av_features::DescriberType;
use nalgebra::{Matrix3, Vector2, Vector3};
use serde_json::json;

use super::{from_value, to_value};
use crate::*;

fn scene() -> SfmData {
    let mut data = SfmData {
        features_folders: vec![PathBuf::from("/scene/features")],
        matches_folders: vec![PathBuf::from("/scene/matches")],
        ..SfmData::default()
    };
    let image = ImageInfo {
        path: "/images/é.jpg".to_owned(),
        width: 4000,
        height: 3000,
        metadata: [("Exif:Model".to_owned(), "x".to_owned())].into(),
    };
    data.views.insert(
        1,
        View {
            id: 1,
            pose: Some(1),
            rig: Some(RigMember {
                rig: 5,
                sub_pose: 0,
            }),
            frame: Some(7),
            image_group: Some(9),
            intrinsic: Some(2),
            resection: None,
            independent_pose: false,
            image: image.clone(),
            ancestors: vec![11],
        },
    );
    data.image_groups.insert(9, ImageGroupKind::Sequence);
    data.ancestors.insert(11, image);

    let mut camera = Intrinsic::new(
        CameraModel::Pinhole,
        Some(DistortionKind::Brown),
        Some(UndistortionKind::Anamorphic4),
        4000,
        3000,
    );
    camera.set_focal_length(30.0, 1.0, FocalAxis::Y);
    camera.set_initial_focal_length(29.0, 1.0, FocalAxis::Y);
    data.intrinsics.insert(2, camera);

    let pose = Pose {
        rotation: Matrix3::new(0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0),
        center: Vector3::new(1.0, -2.5, 1e-17),
    };
    data.poses.insert(
        1,
        CameraPose {
            pose: pose.clone(),
            locked: true,
            rotation_only: false,
            removable: true,
            uncertainty: [0.0; 6],
        },
    );
    data.rigs.insert(
        5,
        Rig {
            sub_poses: vec![SubPose {
                status: SubPoseStatus::Constant,
                pose,
            }],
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
            position: Vector3::new(0.1, 0.2, 0.3),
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

#[test]
fn everything_survives_a_round_trip() {
    let data = scene();
    let base = Path::new("/scene");
    let written = to_value(&data, Parts::ALL, base);
    assert_eq!(written["featuresFolders"], json!(["features"]));
    assert_eq!(from_value(&written, base).unwrap(), data);
}

#[test]
fn parts_can_be_left_out() {
    let parts = Parts {
        structure: false,
        surveys: false,
        ..Parts::ALL
    };
    let written = to_value(&scene(), parts, Path::new("/scene"));
    assert!(written.get("structure").is_none());
    assert!(written.get("surveys").is_none());
}

#[test]
fn empty_lists_are_empty_strings() {
    let written = to_value(&SfmData::default(), Parts::ALL, Path::new("/scene"));
    assert_eq!(written["surveys"], "");
    assert!(written.get("views").is_none());
}

#[test]
fn newer_versions_are_refused() {
    let file = json!({ "version": ["1", "3", "0"] });
    assert!(matches!(
        from_value(&file, Path::new("/")),
        Err(Error::TooRecent(_))
    ));
}

#[test]
fn dotted_metadata_keys_are_joined_again() {
    let file = json!({
        "version": ["1", "2", "14"],
        "views": [{ "viewId": "1", "path": "a", "metadata": { "a": { "b": "c" } } }],
    });
    let data = from_value(&file, Path::new("/")).unwrap();
    assert_eq!(data.views[&1].image.metadata["a.b"], "c");
}
