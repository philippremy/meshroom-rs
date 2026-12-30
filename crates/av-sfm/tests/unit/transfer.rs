use av_camera::{CameraModel, Intrinsic};
use av_features::DescriberType;
use av_sfmdata::{CameraPose, ImageInfo, Landmark, Observation, Rig, RigMember};
use nalgebra::Vector3;

use super::*;

fn view(id: IndexT, path: &str, intrinsic: IndexT) -> View {
    View {
        id,
        pose: Some(id),
        rig: None,
        frame: Some(id % 10),
        image_group: None,
        intrinsic: Some(intrinsic),
        resection: None,
        independent_pose: true,
        image: ImageInfo {
            path: path.to_owned(),
            ..ImageInfo::default()
        },
        ancestors: Vec::new(),
    }
}

fn camera(width: u32) -> Intrinsic {
    Intrinsic::new(CameraModel::Pinhole, None, None, width, 10)
}

fn pose(x: f64) -> CameraPose {
    CameraPose {
        pose: Pose {
            center: Vector3::new(x, 0.0, 0.0),
            ..Pose::default()
        },
        locked: false,
        rotation_only: false,
        removable: true,
        uncertainty: [0.0; 6],
    }
}

fn scene(views: &[(IndexT, &str, IndexT)]) -> SfmData {
    let mut sfm = SfmData::default();
    for &(id, path, intrinsic) in views {
        sfm.views.insert(id, view(id, path, intrinsic));
        sfm.intrinsics.insert(intrinsic, camera(intrinsic));
    }
    sfm
}

#[test]
fn views_match_by_what_only_one_of_each_scene_has() {
    let a = scene(&[
        (1, "x", 1),
        (2, "y", 1),
        (3, "y", 1),
        (4, "", 1),
        (5, "z", 1),
    ]);
    let b = scene(&[(11, "z", 1), (12, "y", 1), (13, "x", 1), (14, "", 1)]);
    let pairs = views_with_same(&a, &b, |view| view.image.path.clone());
    assert_eq!(pairs, [(1, 13), (5, 11)]);
}

#[test]
fn cameras_and_points_come_from_partners_with_a_camera() {
    // Views 1 and 2 share an intrinsic, their partners do not; 13 has no pose.
    let mut sfm = scene(&[(1, "", 5), (2, "", 5), (3, "", 5)]);
    let mut reference = scene(&[(11, "", 7), (12, "", 8), (13, "", 9)]);
    reference.poses.insert(11, pose(1.0));
    reference.poses.insert(12, pose(2.0));
    let landmark = |seen: &[IndexT]| Landmark {
        describer: DescriberType::Sift,
        parallax_robust: false,
        locked: false,
        reference_view: None,
        color: [255; 3],
        position: Vector3::zeros(),
        observations: seen.iter().map(|&v| (v, Observation::default())).collect(),
    };
    reference.landmarks.insert(0, landmark(&[11, 12]));
    reference.landmarks.insert(1, landmark(&[14]));
    let pairs = [(1, 11), (2, 12), (3, 13)];
    poses(&mut sfm, &reference, &pairs);
    intrinsics(&mut sfm, &reference, &pairs);
    landmarks(&mut sfm, &reference, &pairs);
    remove_unused(&mut sfm);
    assert_eq!(sfm.poses.keys().copied().collect::<Vec<_>>(), [1, 2]);
    assert_eq!(sfm.poses[&2].pose.center.x, 2.0);
    // Intrinsic 5 is now 7's copy, 8's copy is new, and view 3 keeps what 5 is.
    assert_eq!(sfm.views[&1].intrinsic, Some(5));
    assert_eq!(sfm.views[&2].intrinsic, Some(6));
    assert_eq!((sfm.intrinsics[&5].width, sfm.intrinsics[&6].width), (7, 8));
    assert_eq!(sfm.landmarks.len(), 1);
    let seen = &sfm.landmarks[&0].observations;
    assert_eq!(seen.keys().copied().collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn a_rig_stays_one_only_if_the_reference_has_one() {
    let uninitialized = SubPose {
        status: SubPoseStatus::Uninitialized,
        pose: Pose::default(),
    };
    let in_rig = |sfm: &mut SfmData, id: IndexT, sub_pose: IndexT| {
        let view = sfm.views.get_mut(&id).unwrap();
        view.rig = Some(RigMember { rig: 3, sub_pose });
        view.independent_pose = false;
        view.pose = Some(77);
        view.frame = Some(4);
    };
    let mut sfm = scene(&[(1, "", 5), (2, "", 5)]);
    in_rig(&mut sfm, 1, 0);
    in_rig(&mut sfm, 2, 1);
    sfm.rigs.insert(
        3,
        Rig {
            sub_poses: vec![uninitialized],
        },
    );
    let mut reference = scene(&[(11, "", 7), (12, "", 7)]);
    in_rig(&mut reference, 11, 0);
    in_rig(&mut reference, 12, 1);
    reference.poses.insert(77, pose(1.0));
    let place = |x| SubPose {
        status: SubPoseStatus::Estimated,
        pose: pose(x).pose,
    };
    reference.rigs.insert(
        3,
        Rig {
            sub_poses: vec![place(0.0), place(0.5)],
        },
    );
    let pairs = [(1, 11), (2, 12)];
    let mut kept = sfm.clone();
    poses(&mut kept, &reference, &pairs);
    assert_eq!(kept.views[&1].pose, kept.views[&2].pose);
    assert_eq!(kept.rigs[&3], reference.rigs[&3]);
    let there = kept.pose_of(&kept.views[&2]).unwrap();
    assert_eq!(there.pose.center.x, 1.5);

    // The same poses without a rig: each view gets its own.
    let mut apart = scene(&[(11, "", 7), (12, "", 7)]);
    apart.poses.insert(11, pose(1.0));
    apart.poses.insert(12, pose(1.5));
    poses(&mut sfm, &apart, &pairs);
    assert_eq!(sfm.views[&2].pose, Some(2));
    assert!(sfm.views[&2].independent_pose);
    assert_eq!(sfm.poses[&2].pose.center.x, 1.5);
}
