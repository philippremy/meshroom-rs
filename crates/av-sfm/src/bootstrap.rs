//! The start of a reconstruction: a pair of images, and the points both see.

use std::collections::BTreeMap;

use av_core::IndexT;
use av_matching::tracks::{self, StoredTrack, StoredTracks};
use av_mesh::RayMesh;
use av_multiview::triangulate_in_front;
use av_numeric::random::Mt19937;
use av_sfmdata::{CameraPose, Landmark, Observation, Pose, SfmData, View};
use av_system::progress::Progress;
use nalgebra::{Vector2, Vector3};
use rayon::prelude::*;

use crate::bundle::BundleOptions;
use crate::coverage_score;
use crate::relative_pose::RelativePose;
use crate::resection::{self, Correspondences, Resection, resect};
use crate::triangulation::{Camera, point_at, point_on};

/// A pair's `errorMax` is the error of one of its points, which is an inlier. Computed again
/// it can come out a little larger.
const ROUNDING: f64 = 1.0 + 1e-9;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("view {0} of a pair is not a view of the scene with a camera and a pose id")]
    IncompleteView(IndexT),
    #[error(transparent)]
    Bundle(#[from] crate::bundle::Error),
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

/// What a view sees of a track, without its depth.
fn observation(track: &StoredTrack, view: IndexT) -> Option<Observation> {
    let o = track.observation(view)?;
    Some(Observation {
        feature: Some(o.feature),
        position: o.coords.into(),
        scale: o.scale,
        ..Observation::default()
    })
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
            .filter_map(|view| Some((view, observation(track, view)?)))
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

    let pose = Pose {
        rotation,
        center: -rotation.transpose() * translation,
    };
    place(sfm, [reference.pose_id, next.pose_id], pose);
    sfm.landmarks.extend(landmarks);
    Ok(())
}

/// Puts the first camera at the origin and the second at `pose`.
fn place(sfm: &mut SfmData, [first, second]: [IndexT; 2], pose: Pose) {
    for (id, pose) in [(first, Pose::default()), (second, pose)] {
        sfm.poses.insert(id, placed(pose));
    }
}

fn placed(pose: Pose) -> CameraPose {
    CameraPose {
        pose,
        locked: false,
        rotation_only: false,
        removable: true,
        uncertainty: [0.0; 6],
    }
}

/// Starts from views whose poses are known in the frame of a mesh: a landmark for every track they
/// see on it.
pub fn start_on(mesh: &RayMesh, sfm: &mut SfmData, tracks: &Tracks, views: &[IndexT]) {
    let mut landmarks = BTreeMap::new();
    for &id in views {
        let Some((intrinsic, pose)) = sfm.views.get(&id).and_then(|view| sfm.camera(view)) else {
            continue;
        };
        let camera = Camera { intrinsic, pose };
        let numbers = tracks.per_view.get(&id).map_or(&[][..], Vec::as_slice);
        let found: Vec<_> = numbers
            .par_iter()
            .filter_map(|&number| {
                let track = &tracks.all[&number];
                let seen = observation(track, id)?;
                let landmark = Landmark {
                    describer: track.describer,
                    // Its depth does not come from the angle it is seen under.
                    parallax_robust: true,
                    locked: false,
                    reference_view: Some(id),
                    color: [255; 3],
                    position: point_on(mesh, &camera, seen.position)?,
                    observations: BTreeMap::from([(id, seen)]),
                };
                Some((number as IndexT, landmark))
            })
            .collect();
        landmarks.extend(found);
    }
    sfm.landmarks = landmarks;
}

/// Places the view of the pair that has no pose by the landmarks of [`start_on`] it sees, of which
/// those that fit are kept. False if it cannot be placed.
pub fn add_second(
    sfm: &mut SfmData,
    tracks: &Tracks,
    pair: &RelativePose,
    seed: u32,
) -> Result<bool, Error> {
    let first = Side::new(sfm, pair.reference)?;
    let side = if sfm.poses.contains_key(&first.pose_id) {
        Side::new(sfm, pair.next)?
    } else {
        first
    };
    let mut seen = Correspondences::default();
    for (&number, landmark) in &sfm.landmarks {
        if let Some(position) = side.position(&tracks.all[&(number as usize)]) {
            seen.points.push(landmark.position);
            seen.observed.push(position);
            seen.kinds.push(landmark.describer);
        }
    }
    if seen.points.len() < 3 {
        return Ok(false);
    }
    let found = resect(
        &resection::Options::default(),
        &BundleOptions::default(),
        side.camera,
        &seen,
        &mut Mt19937::new(seed),
    )?;
    let Some(found) = found else {
        return Ok(false);
    };
    let kept: BTreeMap<_, _> = (sfm.landmarks.iter())
        .filter_map(|(&number, landmark)| {
            let own = observation(&tracks.all[&(number as usize)], side.id)?;
            let projected = side.camera.project(found.pose.to_camera(landmark.position));
            let mut landmark = landmark.clone();
            let fits = (projected - own.position).norm() <= found.error_max;
            landmark.observations.insert(side.id, own);
            fits.then_some((number, landmark))
        })
        .collect();
    let pose_id = side.pose_id;
    sfm.landmarks = kept;
    sfm.poses.insert(pose_id, placed(found.pose));
    Ok(true)
}

/// Two views to start from by the depths of the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DepthPair {
    pub reference: IndexT,
    pub next: IndexT,
    /// How many points of the first fit the second.
    pub inliers: usize,
}

/// Points with the numbers of their tracks.
type TrackPoints = Vec<(usize, Vector3<f64>)>;

/// Finds where the second view was from what it sees of the points that the first view has at
/// their measured depths, in the first camera's frame. Also the tracks of those points.
fn locate(
    reference: &Side,
    next: &Side,
    tracks: &Tracks,
    iterations: usize,
    seed: u32,
) -> Result<Option<(Resection, TrackPoints)>, Error> {
    let mut seen = Correspondences::default();
    let mut points = Vec::new();
    for (number, track) in tracks.common(reference.id, next.id) {
        let (Some(own), Some(other)) = (track.observation(reference.id), next.position(track))
        else {
            continue;
        };
        if own.depth > 0.0 {
            let point = point_at(reference.camera, own.coords.into(), own.depth);
            seen.points.push(point);
            seen.observed.push(other);
            seen.kinds.push(track.describer);
            points.push((number, point));
        }
    }
    if points.len() < 3 {
        return Ok(None);
    }
    let options = resection::Options {
        iterations,
        ..resection::Options::default()
    };
    // Each pair has its own random numbers, so the result does not depend on the threads.
    let mut generator = Mt19937::from_seed_sequence(&[seed, reference.id, next.id]);
    let found = resect(
        &options,
        &BundleOptions::default(),
        next.camera,
        &seen,
        &mut generator,
    )?;
    Ok(found.map(|found| (found, points)))
}

/// The pair to start from by depths: the view whose points fit the views it is paired with
/// best, and of those the one that most fit.
pub fn best_depth_pair(
    sfm: &SfmData,
    tracks: &Tracks,
    pairs: &[RelativePose],
    seed: u32,
    progress: &Progress,
) -> Result<Option<DepthPair>, Error> {
    // Each pair in both directions.
    let mut both: Vec<(IndexT, IndexT)> = (pairs.iter())
        .flat_map(|p| [(p.reference, p.next), (p.next, p.reference)])
        .collect();
    both.sort_unstable();
    both.dedup();
    progress.start().set_total(both.len() as u64);
    let found: Vec<DepthPair> = both
        .par_iter()
        .map(|&(reference, next)| {
            let sides = (Side::new(sfm, reference)?, Side::new(sfm, next)?);
            let located = locate(&sides.0, &sides.1, tracks, 1024, seed)?;
            progress.add(1);
            Ok(DepthPair {
                reference,
                next,
                inliers: located.map_or(0, |(r, _)| r.inliers),
            })
        })
        .collect::<Result<_, Error>>()?;
    let mut best: Option<(usize, DepthPair)> = None;
    for of_view in found.chunk_by(|a, b| a.reference == b.reference) {
        let total = of_view.iter().map(|p| p.inliers).sum();
        // The first of several.
        let pair = of_view.iter().rev().max_by_key(|p| p.inliers);
        if let Some(&pair) = pair
            && total > best.map_or(0, |(most, _)| most)
        {
            best = Some((total, pair));
        }
    }
    Ok(best.map(|(_, pair)| pair))
}

/// Gives the two views their poses, the first camera at the origin, and adds a landmark for
/// every depth of the first that fits the second. False if the second cannot be placed.
pub fn start_from_depths(
    sfm: &mut SfmData,
    tracks: &Tracks,
    pair: DepthPair,
    seed: u32,
) -> Result<bool, Error> {
    let reference = Side::new(sfm, pair.reference)?;
    let next = Side::new(sfm, pair.next)?;
    let Some((found, points)) = locate(&reference, &next, tracks, 50_000, seed)? else {
        return Ok(false);
    };
    let landmarks: Vec<_> = (points.into_iter())
        .filter_map(|(number, position)| {
            let track = &tracks.all[&number];
            let seen = next.camera.project(found.pose.to_camera(position));
            let error = (seen - next.position(track)?).norm();
            if error.is_nan() || error > found.error_max {
                return None;
            }
            let observations = [reference.id, next.id]
                .into_iter()
                .filter_map(|view| Some((view, observation(track, view)?)))
                .collect();
            let landmark = Landmark {
                describer: track.describer,
                // Its depth does not come from the angle it is seen under.
                parallax_robust: true,
                locked: false,
                reference_view: None,
                color: [255; 3],
                position,
                observations,
            };
            Some((number as IndexT, landmark))
        })
        .collect();
    let poses = [reference.pose_id, next.pose_id];
    place(sfm, poses, found.pose);
    sfm.landmarks.extend(landmarks);
    Ok(true)
}
