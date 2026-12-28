//! The start of a reconstruction: a pair of images, and the points both see.

use std::collections::BTreeMap;

use av_core::IndexT;
use av_core::progress::Progress;
use av_matching::tracks::{self, StoredTrack, StoredTracks};
use av_multiview::triangulate_in_front;
use av_sfmdata::{CameraPose, Landmark, Observation, Pose, SfmData, View};
use nalgebra::{Vector2, Vector3};
use rayon::prelude::*;

use crate::coverage_score;
use crate::relative_pose::RelativePose;

/// A pair's `errorMax` is the error of one of its points, which is an inlier. Computed again
/// it can come out a little larger.
const ROUNDING: f64 = 1.0 + 1e-9;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("view {0} of a pair is not a view of the scene with a camera and a pose id")]
    IncompleteView(IndexT),
}

/// The angles in degrees under which the two cameras of a pair may see its points. The
/// angle of a pair is the median over its points.
#[derive(Clone, Copy, Debug)]
pub struct Angles {
    pub hard_minimum: f64,
    /// Below this a pair only wins if no other can.
    pub soft_minimum: f64,
    pub maximum: f64,
}

/// The tracks of a scene, and which of them each view sees.
pub struct Tracks<'a> {
    pub all: &'a StoredTracks,
    pub per_view: &'a BTreeMap<IndexT, Vec<usize>>,
}

impl<'a> Tracks<'a> {
    /// The tracks both views see, with their numbers, in order.
    pub(crate) fn common(
        &self,
        first: IndexT,
        second: IndexT,
    ) -> impl Iterator<Item = (usize, &'a StoredTrack)> {
        let of = |view| self.per_view.get(&view).map_or(&[][..], Vec::as_slice);
        let all = self.all;
        tracks::common(of(first), of(second))
            .into_iter()
            .map(move |number| (number, &all[&number]))
    }
}

/// One view of a pair, ready to have its pixels turned into rays.
pub(crate) struct Side<'a> {
    id: IndexT,
    view: &'a View,
    pub camera: &'a av_camera::Intrinsic,
    pub pose_id: IndexT,
}

impl<'a> Side<'a> {
    pub fn new(sfm: &'a SfmData, id: IndexT) -> Result<Self, Error> {
        let incomplete = Error::IncompleteView(id);
        let side = sfm.views.get(&id).and_then(|view| {
            Some(Side {
                id,
                view,
                camera: sfm.intrinsics.get(&view.intrinsic?)?,
                pose_id: view.pose?,
            })
        });
        side.ok_or(incomplete)
    }

    pub fn position(&self, track: &StoredTrack) -> Option<Vector2<f64>> {
        track.observation(self.id).map(|o| o.coords.into())
    }

    pub fn ray(&self, track: &StoredTrack) -> Option<Vector3<f64>> {
        self.position(track).map(|p| self.camera.back_project(p))
    }

    fn longer_side(&self) -> u64 {
        self.view.image.width.max(self.view.image.height)
    }
}

/// A pair to start from.
#[derive(Debug)]
pub struct Choice<'p> {
    pub pair: &'p RelativePose,
    /// The median angle under which the two cameras see the points, in degrees.
    pub angle: f64,
    pub score: f64,
}

/// How suited a pair is to start from, higher being better, and its angle. `None` if it
/// cannot be used.
fn score(
    sfm: &SfmData,
    tracks: &Tracks,
    pair: &RelativePose,
    angles: Angles,
) -> Result<Option<(f64, f64)>, Error> {
    let reference = Side::new(sfm, pair.reference)?;
    let next = Side::new(sfm, pair.next)?;
    let rotation = pair.rotation_matrix();
    let translation = Vector3::from(pair.translation);
    let essential = translation.cross_matrix() * rotation;
    // The next camera's centre, in the reference camera's frame.
    let center = -rotation.transpose() * translation;

    let mut seen = Vec::new();
    let mut used = Vec::new();
    for (_, track) in tracks.common(pair.reference, pair.next) {
        let (Some(x), Some(y)) = (reference.ray(track), next.ray(track)) else {
            continue;
        };
        // A pair without translation has no epipolar plane, and every error is 0.
        let normal = essential * x;
        let normal = normal.try_normalize(0.0).unwrap_or(normal);
        if y.dot(&normal).clamp(-1.0, 1.0).asin().abs() > pair.error_max * ROUNDING {
            continue;
        }
        let Some(point) = triangulate_in_front(&rotation, &translation, &x, &y) else {
            continue;
        };
        let cosine = (-point).normalize().dot(&(center - point).normalize());
        seen.push(cosine.clamp(-1.0, 1.0).acos());
        used.push(track);
    }
    if seen.is_empty() {
        return Ok(None);
    }
    let middle = seen.len() / 2;
    let angle = seen.select_nth_unstable_by(middle, f64::total_cmp).1;
    let degrees = *angle / std::f64::consts::PI * 180.0;
    if degrees > angles.maximum || degrees < angles.hard_minimum {
        return Ok(None);
    }

    let coverage = |side: &Side| {
        let points: Vec<_> = used.iter().filter_map(|t| side.position(t)).collect();
        coverage_score(&points, side.longer_side(), 5)
    };
    let score = coverage(&reference).min(coverage(&next)) * degrees.max(1e-12);
    let score = if degrees < angles.soft_minimum {
        -1.0 / score
    } else {
        score
    };
    Ok(Some((score, degrees)))
}

/// The pair to start from: the one with the highest score, the first of several.
pub fn best_pair<'p>(
    sfm: &SfmData,
    tracks: &Tracks,
    pairs: &'p [RelativePose],
    angles: Angles,
    progress: &Progress,
) -> Result<Option<Choice<'p>>, Error> {
    progress.start().set_total(pairs.len() as u64);
    let scores: Vec<_> = pairs
        .par_iter()
        .map(|pair| {
            let scored = score(sfm, tracks, pair, angles);
            progress.add(1);
            scored
        })
        .collect::<Result<_, _>>()?;
    let mut best: Option<Choice> = None;
    for (pair, scored) in pairs.iter().zip(scores) {
        if let Some((score, angle)) = scored
            && score > best.as_ref().map_or(f64::MIN, |b| b.score)
        {
            best = Some(Choice { pair, angle, score });
        }
    }
    Ok(best)
}

/// Gives the two views of the pair their poses, the reference camera at the origin, and
/// adds a landmark for every track both see in front of them.
pub fn start(sfm: &mut SfmData, tracks: &Tracks, pair: &RelativePose) -> Result<(), Error> {
    let reference = Side::new(sfm, pair.reference)?;
    let next = Side::new(sfm, pair.next)?;
    let rotation = pair.rotation_matrix();
    let translation = Vector3::from(pair.translation);

    let mut landmarks = Vec::new();
    for (number, track) in tracks.common(pair.reference, pair.next) {
        let (Some(x), Some(y)) = (reference.ray(track), next.ray(track)) else {
            continue;
        };
        let Some(position) = triangulate_in_front(&rotation, &translation, &x, &y) else {
            continue;
        };
        let observations = [reference.id, next.id]
            .into_iter()
            .filter_map(|view| {
                let o = track.observation(view)?;
                let observation = Observation {
                    feature: Some(o.feature),
                    position: o.coords.into(),
                    scale: o.scale,
                    ..Observation::default()
                };
                Some((view, observation))
            })
            .collect();
        landmarks.push((
            number as IndexT,
            Landmark {
                describer: track.describer,
                parallax_robust: false,
                locked: false,
                reference_view: None,
                color: [255; 3],
                position,
                observations,
            },
        ));
    }

    let poses = [
        (reference.pose_id, Pose::default()),
        (
            next.pose_id,
            Pose {
                rotation,
                center: -rotation.transpose() * translation,
            },
        ),
    ];
    for (id, pose) in poses {
        let pose = CameraPose {
            pose,
            locked: false,
            rotation_only: false,
            removable: true,
            uncertainty: [0.0; 6],
        };
        sfm.poses.insert(id, pose);
    }
    sfm.landmarks.extend(landmarks);
    Ok(())
}
