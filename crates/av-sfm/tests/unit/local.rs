use av_camera::{CameraModel, Intrinsic};
use av_features::DescriberType;
use av_sfmdata::{CameraPose, ImageInfo, Landmark, Observation, Pose, View};
use nalgebra::Vector3;

use super::*;

/// Five views in a row, each sharing a landmark with the next, with one intrinsic.
fn row() -> SfmData {
    let mut sfm = SfmData::default();
    let camera = Intrinsic::new(CameraModel::Pinhole, None, None, 4000, 3000);
    sfm.intrinsics.insert(7, camera);
    for id in 0..5 {
        sfm.views.insert(
            id,
            View {
                id,
                pose: Some(id),
                rig: None,
                frame: None,
                image_group: None,
                intrinsic: Some(7),
                resection: None,
                independent_pose: true,
                image: ImageInfo::default(),
                ancestors: Vec::new(),
            },
        );
        let pose = CameraPose {
            pose: Pose::default(),
            locked: false,
            rotation_only: false,
            removable: true,
            uncertainty: [0.0; 6],
        };
        sfm.poses.insert(id, pose);
    }
    for first in 0..4 {
        sfm.landmarks.insert(
            first,
            Landmark {
                describer: DescriberType::Sift,
                parallax_robust: false,
                locked: false,
                reference_view: None,
                color: [255; 3],
                position: Vector3::z(),
                observations: [first, first + 1]
                    .map(|view| (view, Observation::default()))
                    .into(),
            },
        );
    }
    sfm
}

#[test]
fn only_what_is_near_the_added_views_is_refined() {
    use State::{Constant, Ignored, Refined};
    let mut sfm = row();
    // Locked, so that sharing it does not bring the views together.
    sfm.intrinsics.get_mut(&7).unwrap().locked = true;
    let found = states(&sfm, &History::default(), &BTreeSet::from([0]), 1);
    let poses: Vec<State> = found.poses.values().copied().collect();
    assert_eq!(poses, [Refined, Refined, Constant, Ignored, Ignored]);
    assert_eq!(found.intrinsics[&7], Constant);
    // The landmarks of views 2 and 3, and of 3 and 4.
    let ignored: Vec<IndexT> = found.landmarks.keys().copied().collect();
    assert_eq!(ignored, [2, 3]);

    // A refined intrinsic puts all its views one step apart.
    sfm.intrinsics.get_mut(&7).unwrap().locked = false;
    let found = states(&sfm, &History::default(), &BTreeSet::from([0]), 1);
    assert!(found.poses.values().all(|&state| state == Refined));
    assert!(found.landmarks.is_empty());
}

fn settled(records: &[(usize, f64)]) -> bool {
    History(BTreeMap::from([(1, records.to_vec())])).is_settled(1)
}

#[test]
fn a_focal_length_settles_once_it_stops_moving() {
    assert!(!settled(&[]));
    // Too few views to say.
    assert!(!settled(&[(10, 1000.0), (20, 1000.0)]));
    // It has moved by 500 in all, but not over the last views.
    assert!(settled(&[
        (2, 1500.0),
        (10, 1100.0),
        (40, 1000.0),
        (60, 1000.1),
        (70, 1000.0)
    ]));
    assert!(!settled(&[(2, 1500.0), (40, 1200.0), (70, 1000.0)]));
    assert!(!settled(&[(40, 1000.0), (70, 1000.0)]));
}
