//! Takes out of a scene what an adjustment has shown to be wrong or weak.

use std::collections::{BTreeMap, BTreeSet};

use av_camera::Projection;
use av_core::IndexT;
use av_sfmdata::SfmData;
use nalgebra::Vector3;
use rayon::prelude::*;

use crate::triangulation::cameras;

/// Removes the observations that are behind their camera or farther than `max_error` from
/// where it sees the point, in feature scales, then the landmarks left with fewer than
/// `min_length` observations. Returns the number of observations removed.
pub fn remove_far_observations(sfm: &mut SfmData, max_error: f64, min_length: usize) -> usize {
    let mut landmarks = std::mem::take(&mut sfm.landmarks);
    let cameras = cameras(sfm);
    let mut removed = 0;
    landmarks.retain(|_, landmark| {
        landmark.observations.retain(|view, o| {
            let Some(camera) = cameras.get(view) else {
                return true;
            };
            let point = camera.pose.to_camera(landmark.position);
            let mut error = camera.intrinsic.undistorted_pixel(o.position)
                - camera.intrinsic.project_ideal(point);
            if o.scale > 0.0 {
                error /= o.scale;
            }
            // Cameras other than pinhole see behind their image plane.
            let behind = match camera.intrinsic.projection {
                Projection::Pinhole => point.z < 0.0,
                _ => camera.intrinsic.back_project(o.position).dot(&point) < 0.0,
            };
            let keep = !(behind || error.norm() > max_error);
            removed += usize::from(!keep);
            keep
        });
        !landmark.observations.is_empty() && landmark.observations.len() >= min_length
    });
    sfm.landmarks = landmarks;
    removed
}

/// Removes the landmarks that no two of their cameras see under an angle above `min_angle`
/// degrees. Returns their number.
pub fn remove_narrow_landmarks(sfm: &mut SfmData, min_angle: f64) -> usize {
    let max_cosine = min_angle.to_radians().cos();
    let cameras = cameras(sfm);
    let narrow: BTreeSet<IndexT> = sfm
        .landmarks
        .par_iter()
        .filter(|(_, landmark)| {
            if landmark.parallax_robust {
                return false;
            }
            let rays: Vec<Vector3<f64>> = landmark
                .observations
                .iter()
                .filter_map(|(view, o)| {
                    let camera = cameras.get(view)?;
                    let ray = camera.intrinsic.back_project(o.position);
                    Some((camera.pose.rotation.transpose() * ray).normalize())
                })
                .collect();
            // From the last: a small angle cannot hide among many views.
            !rays
                .iter()
                .enumerate()
                .rev()
                .any(|(i, a)| rays[..i].iter().any(|b| a.dot(b) < max_cosine))
        })
        .map(|(&id, _)| id)
        .collect();
    drop(cameras);
    sfm.landmarks.retain(|id, _| !narrow.contains(id));
    narrow.len()
}

/// The smallest a scene's poses and landmarks may be.
#[derive(Clone, Copy, Debug)]
pub struct Support {
    /// A pose needs this many observations of landmarks.
    pub points_per_pose: usize,
    /// Only landmarks with this many observations count towards a pose's.
    pub observations_per_supporting_landmark: usize,
    /// A landmark needs this many observations.
    pub track_length: usize,
}

/// Removes the poses that too few landmarks support, with the observations of their views,
/// until the scene holds still.
pub fn remove_unsupported_poses(sfm: &mut SfmData, support: &Support) {
    loop {
        let mut count: BTreeMap<IndexT, usize> = sfm
            .poses
            .iter()
            .filter(|(_, camera)| camera.removable)
            .map(|(&id, _)| (id, 0))
            .collect();
        for landmark in sfm.landmarks.values() {
            if landmark.observations.len() < support.observations_per_supporting_landmark {
                continue;
            }
            for view in landmark.observations.keys() {
                if let Some(pose) = sfm.views.get(view).and_then(|v| v.pose)
                    && let Some(n) = count.get_mut(&pose)
                {
                    *n += 1;
                }
            }
        }
        let mut removed = false;
        for (id, n) in count {
            if n < support.points_per_pose {
                sfm.poses.remove(&id);
                removed = true;
            }
        }
        if !removed {
            return;
        }

        let mut changed = false;
        let (views, poses) = (&sfm.views, &sfm.poses);
        sfm.landmarks.retain(|_, landmark| {
            let before = landmark.observations.len();
            landmark.observations.retain(|view, _| {
                views
                    .get(view)
                    .and_then(|v| v.pose)
                    .is_some_and(|pose| poses.contains_key(&pose))
            });
            // One held in a view's frame cannot do without that view.
            let held = landmark.reference_view.is_none_or(|view| {
                let pose = views.get(&view).and_then(|v| v.pose);
                pose.is_some_and(|pose| poses.contains_key(&pose))
            });
            changed |= landmark.observations.len() != before || !held;
            held && !landmark.observations.is_empty()
                && landmark.observations.len() >= support.track_length
        });
        if !changed {
            return;
        }
    }
}
