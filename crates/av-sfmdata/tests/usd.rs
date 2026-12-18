//! A scene survives being written to USD and read back, with every part of it.

use std::fs;
use std::path::Path;

use av_camera::{CameraModel, DistortionKind, InitMode, Intrinsic, UndistortionKind};
use av_features::DescriberType;
use av_sfmdata::{
    CameraPose, Constraint2d, ConstraintPoint, ImageGroupKind, ImageInfo, Landmark, Observation,
    Parts, Pose, Rig, RigMember, RotationPrior, SfmData, SubPose, SubPoseStatus, SurveyPoint, View,
};
use nalgebra::{Matrix3, Vector2, Vector3};

fn pose(x: f64) -> Pose {
    Pose {
        rotation: Matrix3::new(0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0),
        center: Vector3::new(x, -2.5, 3.0),
    }
}

/// Values that `float` and `half` hold exactly.
fn observation(feature: u32) -> Observation {
    Observation {
        feature: Some(feature),
        position: Vector2::new(10.5, 20.25),
        scale: 1.5,
        depth: -1.0,
    }
}

fn scene(folder: &Path) -> SfmData {
    let mut camera = Intrinsic::new(
        CameraModel::Pinhole,
        Some(DistortionKind::RadialK3),
        Some(UndistortionKind::Anamorphic4),
        4000,
        3000,
    );
    camera.scale = Vector2::new(5000.5, 5001.25);
    camera.offset = Vector2::new(1.5, -2.0);
    camera.serial_number = "serial".to_owned();
    camera.distortion_initialization_mode = InitMode::Calibrated;
    camera.distortion.as_mut().unwrap().params = vec![0.1, -0.2, 0.3];
    let undistortion = camera.undistortion.as_mut().unwrap();
    undistortion.set_desqueezed(true);
    undistortion.set_pixel_aspect_ratio(1.8);
    undistortion.offset = Vector2::new(3.5, -1.5);
    undistortion.diagonal = 3601.25;

    let view = View {
        id: 1,
        pose: Some(10),
        rig: Some(RigMember {
            rig: 2,
            sub_pose: 0,
        }),
        frame: Some(3),
        image_group: Some(40),
        intrinsic: Some(100),
        resection: None,
        independent_pose: false,
        image: ImageInfo {
            path: "/images/a b é.jpg".to_owned(),
            width: 4000,
            height: 3000,
            metadata: [("Exif:Model".to_owned(), "a \"b\" \\ c".to_owned())].into(),
        },
        ancestors: vec![900],
    };

    let mut data = SfmData {
        features_folders: vec![folder.join("features")],
        matches_folders: vec![folder.join("matches")],
        ..SfmData::default()
    };
    data.ancestors.insert(900, view.image.clone());
    data.views.insert(1, view);
    data.image_groups.insert(40, ImageGroupKind::Sequence);
    data.intrinsics.insert(100, camera);
    data.poses.insert(
        10,
        CameraPose {
            pose: pose(1.0),
            locked: true,
            rotation_only: false,
            removable: false,
            uncertainty: [0.5, 0.25, 0.125, 1.0, 2.0, 4.0],
        },
    );
    data.rigs.insert(
        2,
        Rig {
            sub_poses: vec![SubPose {
                status: SubPoseStatus::Constant,
                pose: pose(0.5),
            }],
        },
    );
    data.landmarks.insert(
        7,
        Landmark {
            describer: DescriberType::DspSift,
            parallax_robust: true,
            locked: false,
            reference_view: Some(1),
            color: [0, 127, 255],
            position: Vector3::new(0.5, -1.5, 2.25),
            observations: [(1, observation(4))].into(),
        },
    );
    let survey = SurveyPoint {
        position: Vector3::new(1.5, 2.5, -3.0),
        observed: Vector2::new(10.0, 20.0),
        residual: Vector2::new(0.25, -0.25),
    };
    data.survey_points.insert(1, vec![survey]);
    data.rotation_priors.push(RotationPrior {
        first: 1,
        second: 1,
        second_from_first: pose(0.0).rotation,
    });
    data.constraints_2d.push(Constraint2d {
        describer: DescriberType::Akaze,
        first_view: 1,
        first: observation(5),
        second_view: 1,
        second: observation(6),
    });
    data.constraint_points.insert(
        3,
        ConstraintPoint {
            landmark: 7,
            normal: Vector3::new(0.0, 0.0, 1.0),
            position: Vector3::new(1.5, -2.0, 3.0),
        },
    );
    data
}

#[test]
fn a_scene_survives_usda_and_usdc() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("usd-round-trip");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();

    let data = scene(&folder);
    for extension in ["usda", "usdc", "usd"] {
        let path = folder.join(format!("scene-{extension}.{extension}"));
        av_sfmdata::save(&data, &path, Parts::ALL).unwrap();
        let read = av_sfmdata::load(&path).unwrap();
        assert_eq!(read, data, "{extension}");

        let binary = fs::read(&path).unwrap().starts_with(b"PXR-USDC");
        assert_eq!(binary, extension != "usda");
    }
    let left_over = fs::read_dir(&folder)
        .unwrap()
        .filter(|entry| entry.as_ref().unwrap().path().extension() == Some("tmp".as_ref()))
        .count();
    assert_eq!(left_over, 0);
}

#[test]
fn a_missing_landmark_layer_is_an_error() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("usd-missing-layer");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();

    let path = folder.join("scene.usda");
    av_sfmdata::save(&scene(&folder), &path, Parts::ALL).unwrap();
    fs::remove_file(folder.join("scene_landmarks.usdc")).unwrap();
    assert!(av_sfmdata::load(&path).is_err());
}
