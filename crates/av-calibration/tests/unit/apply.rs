use av_camera::DistortionKind;
use av_sfmdata::{ImageInfo, Pose, Rig, RigMember, SubPose, View};
use nalgebra::Vector3;

use super::*;

fn camera(width: u32, height: u32) -> Intrinsic {
    let distortion = Some(DistortionKind::RadialK3);
    let mut camera = Intrinsic::new(CameraModel::Pinhole, distortion, None, width, height);
    camera.scale = Vector2::new(f64::from(width), f64::from(width));
    camera
}

fn one(intrinsic: Intrinsic) -> SfmData {
    SfmData {
        intrinsics: [(1, intrinsic)].into(),
        ..SfmData::default()
    }
}

/// A calibration with a focal length of 1.2 widths.
fn calibrated(width: u32, height: u32) -> Intrinsic {
    let mut result = camera(width, height);
    result.scale *= 1.2;
    result.offset = Vector2::new(10.0, -4.0);
    result.initialization_mode = InitMode::Calibrated;
    result.distortion = None;
    let mut undistortion = Undistortion::new(UndistortionKind::RadialK3, width, height);
    undistortion.params = vec![0.1, 0.0, 0.0];
    undistortion.offset = Vector2::new(8.0, 6.0);
    result.undistortion = Some(undistortion);
    result.distortion_initialization_mode = InitMode::Calibrated;
    result
}

#[test]
fn a_calibration_is_scaled_to_the_images() {
    let mut sfm = one(camera(2000, 1000));
    apply(&mut sfm, &one(calibrated(4000, 2000))).unwrap();
    let got = &sfm.intrinsics[&1];
    assert_eq!(got.scale, Vector2::new(2400.0, 2400.0));
    assert_eq!(got.offset, Vector2::new(5.0, -2.0));
    assert_eq!(got.distortion, None);
    let undistortion = got.undistortion.as_ref().unwrap();
    assert_eq!(undistortion.size(), (2000, 1000));
    assert_eq!(undistortion.offset, Vector2::new(4.0, 3.0));

    // The same point of the image is undistorted to the same place.
    let whole = calibrated(4000, 2000).undistortion.unwrap();
    let half = undistortion.undistort(Vector2::new(300.0, 200.0)) * 2.0;
    assert!((whole.undistort(Vector2::new(600.0, 400.0)) - half).norm() < 1e-9);
}

#[test]
fn what_does_not_fit_is_refused() {
    let mut sfm = one(camera(2000, 1500));
    let before = sfm.clone();
    let mut calibration = one(calibrated(4000, 2000));
    assert!(matches!(
        apply(&mut sfm, &calibration),
        Err(Error::Ratio { .. })
    ));
    // Only the distortion is calibrated, and the images may be a part of the others.
    calibration
        .intrinsics
        .get_mut(&1)
        .unwrap()
        .initialization_mode = InitMode::Unknown;
    apply(&mut sfm, &calibration).unwrap();
    assert_eq!(sfm.intrinsics[&1].scale, before.intrinsics[&1].scale);
    calibration.intrinsics.get_mut(&1).unwrap().undistortion = None;
    assert!(matches!(
        apply(&mut sfm, &calibration),
        Err(Error::NoUndistortion)
    ));
    assert!(matches!(
        apply(&mut sfm, &SfmData::default()),
        Err(Error::Setup { .. })
    ));
}

#[test]
fn a_rigs_cameras_are_told_by_their_place() {
    let view = |id: IndexT, intrinsic, sub_pose| View {
        id,
        pose: Some(id),
        rig: Some(RigMember { rig: 9, sub_pose }),
        frame: Some(1),
        image_group: None,
        intrinsic: Some(intrinsic),
        resection: None,
        independent_pose: true,
        image: ImageInfo::default(),
        ancestors: Vec::new(),
    };
    let rig = |status, x| Rig {
        sub_poses: (0..2)
            .map(|k| SubPose {
                status,
                pose: Pose {
                    center: Vector3::new(x * f64::from(k), 0.0, 0.0),
                    ..Pose::default()
                },
            })
            .collect(),
    };
    let mut sfm = SfmData {
        intrinsics: [(1, camera(100, 50)), (2, camera(100, 50))].into(),
        views: [(1, view(1, 1, 0)), (2, view(2, 2, 1))].into(),
        rigs: [(9, rig(SubPoseStatus::Uninitialized, 0.0))].into(),
        ..SfmData::default()
    };
    let mut second = calibrated(100, 50);
    second.scale *= 2.0;
    let calibration = SfmData {
        // In the other order.
        intrinsics: [(3, second), (4, calibrated(100, 50))].into(),
        views: [(1, view(1, 4, 0)), (2, view(2, 3, 1))].into(),
        rigs: [(5, rig(SubPoseStatus::Constant, 0.3))].into(),
        ..SfmData::default()
    };
    apply(&mut sfm, &calibration).unwrap();
    assert_eq!(sfm.intrinsics[&1].scale.x, 120.0);
    assert_eq!(sfm.intrinsics[&2].scale.x, 240.0);
    assert_eq!(sfm.rigs[&9], rig(SubPoseStatus::Estimated, 0.3));
    assert!(sfm.views.values().all(|view| !view.independent_pose));

    sfm.views.get_mut(&2).unwrap().rig = None;
    assert!(matches!(
        apply(&mut sfm, &calibration),
        Err(Error::NoIntrinsic(2))
    ));
}

#[test]
fn a_lens_file_gives_the_sensor_and_the_distortion() {
    let text = r#"{"distortionModel": "classicLD", "focalLength": 40.0,
            "focusDistance": 100.0, "filmbackWidth": 48.0, "filmbackHeight": 18.0,
            "filmbackOffsetX": 0.0, "filmbackOffsetY": 0.0, "pixelAspect": 2.0,
            "distortion": 0.02, "anamorphicSqueeze": 1.1, "curvatureX": 0.03,
            "curvatureY": 0.04, "quarticDistortion": 0.05}"#;
    let lens = parse_lens(text).unwrap();
    // Squeezed images have the filmback's ratio only with their pixels' width.
    let mut squeezed = one(camera(2400, 1800));
    apply_lens(&mut squeezed, &lens).unwrap();
    let got = &squeezed.intrinsics[&1];
    assert_eq!((got.sensor_width, got.sensor_height), (24.0, 18.0));
    assert!((got.focal_length() - 40.0).abs() < 1e-9);
    assert!((got.pixel_aspect_ratio() - 2.0).abs() < 1e-12);
    let undistortion = got.undistortion.as_ref().unwrap();
    assert_eq!(undistortion.params, [0.02, 1.1, 0.03, 0.04, 0.05]);
    assert!(!undistortion.is_desqueezed());

    let mut desqueezed = one(camera(4800, 1800));
    apply_lens(&mut desqueezed, &lens).unwrap();
    let got = &desqueezed.intrinsics[&1];
    assert_eq!(got.sensor_width, 48.0);
    assert!(got.undistortion.as_ref().unwrap().is_desqueezed());

    let mut other = one(camera(3000, 1800));
    assert!(matches!(
        apply_lens(&mut other, &lens),
        Err(Error::Filmback { .. })
    ));
}
