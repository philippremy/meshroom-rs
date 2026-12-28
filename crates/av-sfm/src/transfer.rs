//! Giving one scene the cameras and points another has for the same views.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use av_core::IndexT;
use av_sfmdata::{Pose, SfmData, SubPose, SubPoseStatus, View};

/// A view of the scene that is changed, and the one of the reference that shows the same.
pub type Pair = (IndexT, IndexT);

/// The views of both scenes that `key` gives the same text for. Those without one, and those
/// that share theirs with another view of their scene, have no partner.
pub fn views_with_same<'a>(
    sfm: &'a SfmData,
    reference: &'a SfmData,
    key: impl Fn(&'a View) -> String,
) -> Vec<Pair> {
    let unique = |sfm: &'a SfmData| {
        let mut found: BTreeMap<String, Option<IndexT>> = BTreeMap::new();
        for (&id, view) in &sfm.views {
            let key = key(view);
            if !key.is_empty() {
                found
                    .entry(key)
                    .and_modify(|only| *only = None)
                    .or_insert(Some(id));
            }
        }
        found
    };
    let theirs = unique(reference);
    (unique(sfm).into_iter())
        .filter_map(|(key, id)| Some((id?, (*theirs.get(&key)?)?)))
        .collect()
}

/// The identifier upstream gives the pose of a rig at a frame, from Boost's `hash_combine`.
fn rig_pose_id(rig: IndexT, frame: Option<IndexT>) -> IndexT {
    const FACTOR: u64 = 0x0e98_46af_9b1a_615d;
    let frame = frame.unwrap_or(av_core::UNDEFINED_INDEX);
    let mut x = u64::from(rig)
        .wrapping_add(0x9e37_79b9)
        .wrapping_add(u64::from(frame));
    x ^= x >> 32;
    x = x.wrapping_mul(FACTOR);
    x ^= x >> 32;
    x = x.wrapping_mul(FACTOR);
    x ^= x >> 28;
    x as IndexT
}

/// Gives the views the poses of their partners that have a camera. A view of a rig stays one if
/// its partner is: the rig's pose and the view's place in the rig are taken. Otherwise the view
/// gets a pose of its own.
pub fn poses(sfm: &mut SfmData, reference: &SfmData, pairs: &[Pair]) {
    // Which of the reference's poses each rig pose was taken from.
    let mut taken: HashMap<IndexT, IndexT> = HashMap::new();
    for &(to, from) in pairs {
        let source = &reference.views[&from];
        let (Some(pose), true) = (
            reference.pose_of(source),
            reference.is_pose_and_intrinsic_defined(source),
        ) else {
            continue;
        };
        let Some(view) = sfm.views.get_mut(&to) else {
            continue;
        };
        view.resection = source.resection;

        let in_rig = source.rig.filter(|_| !source.is_pose_independent());
        let rig = view
            .rig
            .and_then(|member| Some((member, sfm.rigs.get_mut(&member.rig)?)));
        if let (Some(theirs), Some((member, rig)), Some(source_pose)) = (in_rig, rig, source.pose) {
            let id = rig_pose_id(member.rig, view.frame);
            view.pose = Some(id);
            view.independent_pose = false;
            if taken
                .insert(id, source_pose)
                .is_some_and(|other| other != source_pose)
            {
                tracing::warn!(
                    "the views of a rig at the frame of '{}' match different frames of the \
                     reference; the last one's pose is taken",
                    view.image.path
                );
            }
            sfm.poses.insert(id, reference.poses[&source_pose].clone());
            let place = member.sub_pose as usize;
            if rig.sub_poses.len() <= place {
                let unknown = SubPose {
                    status: SubPoseStatus::Uninitialized,
                    pose: Pose::default(),
                };
                rig.sub_poses.resize(place + 1, unknown);
            }
            rig.sub_poses[place] =
                reference.rigs[&theirs.rig].sub_poses[theirs.sub_pose as usize].clone();
            continue;
        }

        if view.rig.is_some() && !view.independent_pose {
            view.pose = Some(to);
            view.independent_pose = true;
        }
        let id = *view.pose.get_or_insert(to);
        sfm.poses.insert(id, pose);
    }
}

/// Gives the views the intrinsics of their partners that have a camera. The first takes the
/// place of the view's own; if views that shared one match several, the others are added.
pub fn intrinsics(sfm: &mut SfmData, reference: &SfmData, pairs: &[Pair]) {
    let mut copies: HashMap<(Option<IndexT>, IndexT), IndexT> = HashMap::new();
    let mut replaced = BTreeSet::new();
    for &(to, from) in pairs {
        let source = &reference.views[&from];
        let (Some(theirs), true) = (
            source.intrinsic,
            reference.is_pose_and_intrinsic_defined(source),
        ) else {
            continue;
        };
        let Some(view) = sfm.views.get_mut(&to) else {
            continue;
        };
        let id = *copies.entry((view.intrinsic, theirs)).or_insert_with(|| {
            let own = view
                .intrinsic
                .filter(|id| sfm.intrinsics.contains_key(id) && replaced.insert(*id));
            let id = own.unwrap_or_else(|| {
                let last = sfm.intrinsics.last_key_value();
                last.map_or(0, |(id, _)| id + 1)
            });
            sfm.intrinsics
                .insert(id, reference.intrinsics[&theirs].clone());
            id
        });
        view.intrinsic = Some(id);
    }
}

/// Replaces the landmarks by the reference's that a view with a partner sees, if it has any.
pub fn landmarks(sfm: &mut SfmData, reference: &SfmData, pairs: &[Pair]) {
    if reference.landmarks.is_empty() {
        return;
    }
    let partner: HashMap<IndexT, IndexT> = pairs.iter().map(|&(to, from)| (from, to)).collect();
    sfm.landmarks = (reference.landmarks.iter())
        .filter_map(|(&id, landmark)| {
            let mut landmark = landmark.clone();
            landmark.observations = std::mem::take(&mut landmark.observations)
                .into_iter()
                .filter_map(|(view, o)| Some((*partner.get(&view)?, o)))
                .collect();
            landmark.reference_view = landmark
                .reference_view
                .and_then(|view| partner.get(&view).copied());
            (!landmark.observations.is_empty()).then_some((id, landmark))
        })
        .collect();
}

/// Gives the views the survey points of their partners that have some.
pub fn survey_points(sfm: &mut SfmData, reference: &SfmData, pairs: &[Pair]) {
    for (to, from) in pairs {
        if let Some(points) = reference.survey_points.get(from) {
            sfm.survey_points.insert(*to, points.clone());
        }
    }
}

/// Removes the poses and intrinsics of no view, and the landmarks no view sees.
pub fn remove_unused(sfm: &mut SfmData) {
    let poses: BTreeSet<IndexT> = sfm.views.values().filter_map(|v| v.pose).collect();
    let intrinsics: BTreeSet<IndexT> = sfm.views.values().filter_map(|v| v.intrinsic).collect();
    sfm.poses.retain(|id, _| poses.contains(id));
    sfm.intrinsics.retain(|id, _| intrinsics.contains(id));
    sfm.landmarks.retain(|_, l| !l.observations.is_empty());
}

#[cfg(test)]
mod tests {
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
}
