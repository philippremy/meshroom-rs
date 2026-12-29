//! The local bundle adjustment strategy: only what is near the views just added is refined.
//! Nearness is counted in steps through the graph of views that share enough landmarks.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use av_core::IndexT;
use av_sfmdata::SfmData;

use crate::bundle::{State, States};

/// A view is linked to every view it shares this many landmarks with,
const SHARED: usize = 50;
/// and to at least this many views, those it shares most with.
const LINKS: usize = 10;
/// A focal length counts as settled once this many views were added without it moving.
const WINDOW: usize = 25;
/// Its spread over them, as a part of its whole range, below which it has not moved.
const SPREAD: f64 = 0.01;

/// The number of views of each intrinsic and its focal length, after each step.
#[derive(Debug, Default)]
pub struct History(BTreeMap<IndexT, Vec<(usize, f64)>>);

impl History {
    pub fn record(&mut self, sfm: &SfmData) {
        let mut usage: BTreeMap<IndexT, usize> = BTreeMap::new();
        for view in sfm.views.values() {
            if let Some(id) = view.intrinsic
                && sfm.camera(view).is_some()
            {
                *usage.entry(id).or_default() += 1;
            }
        }
        for (&id, intrinsic) in &sfm.intrinsics {
            let views = usage.get(&id).copied().unwrap_or(0);
            self.0
                .entry(id)
                .or_default()
                .push((views, intrinsic.scale.x));
        }
    }

    /// Whether the focal length of an intrinsic has stopped moving.
    fn is_settled(&self, id: IndexT) -> bool {
        // The latest record of each number of views, going back while that number falls.
        let mut filtered: Vec<(usize, f64)> = Vec::new();
        for &(views, focal) in self.0.get(&id).into_iter().flatten().rev() {
            if filtered.last().is_none_or(|&(last, _)| views < last) {
                filtered.push((views, focal));
            }
        }
        let Some(&(largest, _)) = filtered.first() else {
            return false;
        };
        if largest < WINDOW {
            return false;
        }
        let end = filtered
            .iter()
            .position(|&(views, _)| largest - views > WINDOW)
            .map_or(filtered.len(), |at| at + 1);
        let recent = &filtered[..end];
        let mean = recent.iter().map(|r| r.1).sum::<f64>() / recent.len() as f64;
        let variance =
            recent.iter().map(|r| (r.1 - mean).powi(2)).sum::<f64>() / recent.len() as f64;
        let low = filtered.iter().map(|r| r.1).fold(f64::INFINITY, f64::min);
        let high = filtered
            .iter()
            .map(|r| r.1)
            .fold(f64::NEG_INFINITY, f64::max);
        // A focal length that never moved gives 0 / 0, and stays refined.
        variance.sqrt() / (high - low) < SPREAD
    }
}

/// The steps from the nearest of `starts` to each view with a camera that can be reached.
fn distances(
    sfm: &SfmData,
    intrinsics: &BTreeMap<IndexT, State>,
    starts: &BTreeSet<IndexT>,
) -> BTreeMap<IndexT, usize> {
    let posed: BTreeSet<IndexT> = sfm
        .views
        .iter()
        .filter(|(_, view)| sfm.camera(view).is_some())
        .map(|(&id, _)| id)
        .collect();

    let mut shared: BTreeMap<(IndexT, IndexT), usize> = BTreeMap::new();
    for landmark in sfm.landmarks.values() {
        let views: Vec<IndexT> = landmark.observations.keys().copied().collect();
        for (k, &first) in views.iter().enumerate() {
            for &second in &views[k + 1..] {
                *shared.entry((first, second)).or_default() += 1;
            }
        }
    }
    let mut covisible: BTreeMap<IndexT, Vec<(usize, IndexT)>> = BTreeMap::new();
    for (&(first, second), &count) in &shared {
        covisible.entry(first).or_default().push((count, second));
        covisible.entry(second).or_default().push((count, first));
    }
    let mut links: BTreeMap<IndexT, Vec<IndexT>> = BTreeMap::new();
    for (view, mut others) in covisible {
        if others.len() >= LINKS {
            others.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            let strong = others.iter().take_while(|o| o.0 >= SHARED).count();
            others.truncate(strong.max(LINKS));
        }
        for (_, other) in others {
            if posed.contains(&view) && posed.contains(&other) {
                links.entry(view).or_default().push(other);
                links.entry(other).or_default().push(view);
            }
        }
    }

    // Views that share an intrinsic which is refined are all one step apart.
    let mut groups: BTreeMap<IndexT, Vec<IndexT>> = BTreeMap::new();
    for &view in &posed {
        if let Some(id) = sfm.views[&view].intrinsic
            && intrinsics.get(&id).copied().unwrap_or_default() == State::Refined
        {
            groups.entry(id).or_default().push(view);
        }
    }

    let mut found: BTreeMap<IndexT, usize> = starts.intersection(&posed).map(|&v| (v, 0)).collect();
    let mut queue: VecDeque<IndexT> = found.keys().copied().collect();
    while let Some(view) = queue.pop_front() {
        let next = found[&view] + 1;
        // Once one of a group has been passed, the others are all found.
        let group = sfm.views[&view]
            .intrinsic
            .and_then(|id| groups.remove(&id))
            .unwrap_or_default();
        for &other in links.get(&view).into_iter().flatten().chain(&group) {
            found.entry(other).or_insert_with(|| {
                queue.push_back(other);
                next
            });
        }
    }
    found
}

/// What to do with each part of the scene after the views `added`: poses within `limit` steps
/// of them are refined, those one step farther are held and the others left out, as are the
/// landmarks no refined pose sees or a left out one does.
pub fn states(sfm: &SfmData, history: &History, added: &BTreeSet<IndexT>, limit: usize) -> States {
    let mut states = States::default();
    for (&id, intrinsic) in &sfm.intrinsics {
        if intrinsic.locked || history.is_settled(id) {
            states.intrinsics.insert(id, State::Constant);
        }
    }

    let mut nearest: BTreeMap<IndexT, usize> = BTreeMap::new();
    for (view, steps) in distances(sfm, &states.intrinsics, added) {
        if let Some(pose) = sfm.views[&view].pose {
            let known = nearest.entry(pose).or_insert(steps);
            *known = steps.min(*known);
        }
    }
    for (&id, camera) in &sfm.poses {
        let state = match nearest.get(&id) {
            Some(&steps) if steps <= limit && !camera.locked => State::Refined,
            Some(&steps) if steps <= limit + 1 => State::Constant,
            _ => State::Ignored,
        };
        states.poses.insert(id, state);
    }

    for (&id, landmark) in &sfm.landmarks {
        let mut refined = false;
        let mut left_out = false;
        for view in landmark.observations.keys() {
            let pose = sfm.views.get(view).and_then(|v| v.pose);
            match pose.and_then(|p| states.poses.get(&p)) {
                Some(State::Refined) => refined = true,
                Some(State::Ignored) => left_out = true,
                _ => {}
            }
        }
        // One held in a view's frame needs that view, even if it does not observe it any more.
        if let Some(view) = &landmark.reference_view {
            let pose = sfm.views.get(view).and_then(|v| v.pose);
            left_out |= pose.and_then(|p| states.poses.get(&p)) == Some(&State::Ignored);
        }
        if !refined || left_out {
            states.landmarks.insert(id, State::Ignored);
        }
    }
    states
}

#[cfg(test)]
mod tests {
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
}
