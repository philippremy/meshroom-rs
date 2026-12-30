//! The points of tracks, from the views that have a camera.

use std::collections::BTreeMap;

use av_camera::Intrinsic;
use av_core::IndexT;
use av_matching::tracks::{StoredTrack, StoredTracks};
use av_mesh::RayMesh;
use av_multiview::point_from_rays;
use av_numeric::random::Mt19937;
use av_robust::{Kernel, LeastSquaresKernel, lo_ransac};
use av_sfmdata::{Landmark, Observation, Pose, SfmData};
use av_system::progress::Progress;
use nalgebra::{Matrix3x4, Vector2, Vector3, Vector4};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// A point needs this many observations.
    pub min_observations: usize,
    /// The largest error of an inlier, in pixels.
    pub max_error: f64,
    /// The same for a point that only two views see.
    pub max_pair_error: f64,
    /// Seen under a smaller angle than this, in degrees, a point is not taken.
    pub min_angle: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            min_observations: 2,
            max_error: 8.0,
            max_pair_error: 8.0,
            min_angle: 3.0,
        }
    }
}

/// A view that has a camera.
pub struct Camera<'a> {
    pub intrinsic: &'a Intrinsic,
    pub pose: Pose,
}

/// The views that have a camera.
pub fn cameras(sfm: &SfmData) -> BTreeMap<IndexT, Camera<'_>> {
    sfm.views
        .iter()
        .filter_map(|(&id, view)| {
            let (intrinsic, pose) = sfm.camera(view)?;
            Some((id, Camera { intrinsic, pose }))
        })
        .collect()
}

/// The angle between two directions, in degrees, kept just off 0 and 180 as upstream does.
pub fn angle_between(a: &Vector3<f64>, b: &Vector3<f64>) -> f64 {
    let cosine = a.dot(b) / (a.norm() * b.norm());
    cosine.clamp(-1.0 + 1e-8, 1.0 - 1e-8).acos().to_degrees()
}

/// One track's observations in views that have a camera.
struct TrackKernel<'a> {
    cameras: Vec<&'a Camera<'a>>,
    matrices: Vec<Matrix3x4<f64>>,
    rays: Vec<Vector3<f64>>,
    /// Where ideal cameras would have seen the point, in pixels.
    undistorted: Vec<Vector2<f64>>,
}

impl Kernel for TrackKernel<'_> {
    /// Homogeneous.
    type Model = Vector4<f64>;

    fn min_samples(&self) -> usize {
        2
    }

    fn max_models(&self) -> usize {
        1
    }

    fn len(&self) -> usize {
        self.rays.len()
    }

    fn fit(&self, sample: &[usize], models: &mut Vec<Self::Model>) {
        self.fit_least_squares(sample, None, models);
    }

    /// The distance in pixels.
    fn error(&self, index: usize, model: &Self::Model) -> f64 {
        let point = if model.w.abs() > 1e-16 {
            model / model.w
        } else {
            *model
        };
        let seen = self.matrices[index] * point;
        let projected = self.cameras[index].intrinsic.project_ideal(seen);
        let error = (self.undistorted[index] - projected).norm();
        if error.is_nan() { f64::INFINITY } else { error }
    }

    fn unnormalize(&self, _model: &mut Self::Model) {}
}

impl LeastSquaresKernel for TrackKernel<'_> {
    fn min_samples_least_squares(&self) -> usize {
        2
    }

    fn fit_least_squares(
        &self,
        indices: &[usize],
        weights: Option<&[f64]>,
        models: &mut Vec<Self::Model>,
    ) {
        models.extend(point_from_rays(
            &self.rays,
            &self.matrices,
            indices,
            weights,
        ));
    }
}

/// The point of one track, with the observations that agree on it.
fn triangulate_track(
    options: &Options,
    track: &StoredTrack,
    seen: &[(IndexT, &Camera, &av_matching::tracks::Observation)],
    generator: &mut Mt19937,
) -> Option<Landmark> {
    let pixel = |o: &av_matching::tracks::Observation| Vector2::from(o.coords);
    let kernel = TrackKernel {
        cameras: seen.iter().map(|&(_, camera, _)| camera).collect(),
        matrices: seen
            .iter()
            .map(|(_, camera, _)| {
                let r = camera.pose.rotation;
                let t = -r * camera.pose.center;
                Matrix3x4::from_columns(&[
                    r.column(0).into_owned(),
                    r.column(1).into_owned(),
                    r.column(2).into_owned(),
                    t,
                ])
            })
            .collect(),
        rays: seen
            .iter()
            .map(|(_, camera, o)| camera.intrinsic.back_project(pixel(o)))
            .collect(),
        undistorted: seen
            .iter()
            .map(|(_, camera, o)| camera.intrinsic.undistorted_pixel(pixel(o)))
            .collect(),
    };
    let max_error = if seen.len() == 2 {
        options.max_pair_error
    } else {
        options.max_error
    };
    let (model, inliers) = lo_ransac(&kernel, max_error, generator);
    let model = model?;
    if inliers.len() < options.min_observations {
        return None;
    }
    let observations = inliers
        .iter()
        .map(|&i| {
            let (view, _, o) = seen[i];
            let observation = Observation {
                feature: Some(o.feature),
                position: pixel(o),
                scale: o.scale,
                ..Observation::default()
            };
            (view, observation)
        })
        .collect();
    Some(Landmark {
        describer: track.describer,
        parallax_robust: false,
        locked: false,
        reference_view: None,
        color: [255; 3],
        position: model.xyz() / model.w,
        observations,
    })
}

/// Whether the point lies ahead of every camera that observes it.
fn is_ahead(landmark: &Landmark, cameras: &BTreeMap<IndexT, Camera>) -> bool {
    landmark.observations.iter().all(|(view, o)| {
        let camera = &cameras[view];
        let direction = camera.intrinsic.back_project(o.position);
        direction.dot(&camera.pose.to_camera(landmark.position).normalize()) >= 0.0
    })
}

/// Whether the point lies ahead of every camera that observes it, and two of them see it
/// under a large enough angle.
fn is_sound(options: &Options, landmark: &Landmark, cameras: &BTreeMap<IndexT, Camera>) -> bool {
    let position = &landmark.position;
    if !is_ahead(landmark, cameras) {
        return false;
    }
    let rays: Vec<Vector3<f64>> = landmark
        .observations
        .keys()
        .map(|view| position - cameras[view].pose.center)
        .collect();
    rays.iter().enumerate().any(|(i, a)| {
        rays[i..]
            .iter()
            .any(|b| angle_between(a, b) >= options.min_angle)
    })
}

/// What became of the tracks that have enough views with a camera.
pub struct Triangulated {
    pub number: usize,
    /// `None` if no sound point came of the track.
    pub landmark: Option<Landmark>,
}

/// Triangulates each of the tracks `numbers` that enough cameras see. The result does not
/// depend on the number of threads: each track has its own random numbers, from `generator`
/// and its number.
pub fn triangulate_tracks(
    options: &Options,
    cameras: &BTreeMap<IndexT, Camera>,
    tracks: &StoredTracks,
    numbers: &[usize],
    generator: &mut Mt19937,
    progress: &Progress,
) -> Vec<Triangulated> {
    progress.start().set_total(numbers.len() as u64);
    let base = generator.next_u32();
    numbers
        .par_iter()
        .filter_map(|&number| {
            progress.add(1);
            let track = tracks.get(&number)?;
            let seen: Vec<_> = track
                .observations
                .iter()
                .filter_map(|(view, o)| Some((*view, cameras.get(view)?, o)))
                .collect();
            if seen.len() < options.min_observations {
                return None;
            }
            let mut own = Mt19937::from_seed_sequence(&[base, number as u32]);
            let landmark = triangulate_track(options, track, &seen, &mut own)
                .filter(|landmark| is_sound(options, landmark, cameras));
            Some(Triangulated { number, landmark })
        })
        .collect()
}

/// Where on the mesh a view sees a pixel.
pub(crate) fn point_on(
    mesh: &RayMesh,
    camera: &Camera,
    pixel: Vector2<f64>,
) -> Option<Vector3<f64>> {
    let ray = point_at(camera.intrinsic, pixel, 1.0);
    let direction = (camera.pose.rotation.transpose() * ray).normalize();
    Some(mesh.hit(&camera.pose.center, &direction)?.point)
}

/// The observations of a track that a point agrees with.
fn agreeing(
    options: &Options,
    position: Vector3<f64>,
    seen: &[(IndexT, &Camera, &av_matching::tracks::Observation)],
) -> BTreeMap<IndexT, Observation> {
    seen.iter()
        .filter(|(_, camera, o)| {
            let projected = camera.intrinsic.project(camera.pose.to_camera(position));
            (projected - Vector2::from(o.coords)).norm() / o.scale <= options.max_error
        })
        .map(|(view, _, o)| {
            let observation = Observation {
                feature: Some(o.feature),
                position: o.coords.into(),
                scale: o.scale,
                depth: o.depth,
            };
            (*view, observation)
        })
        .collect()
}

/// The points of the tracks `numbers` on a mesh: of the points where the track's views see it
/// there, that which most of them agree on. One view is enough.
pub fn place_tracks_on(
    mesh: &RayMesh,
    options: &Options,
    cameras: &BTreeMap<IndexT, Camera>,
    tracks: &StoredTracks,
    numbers: &[usize],
) -> Vec<(usize, Landmark)> {
    numbers
        .par_iter()
        .filter_map(|&number| {
            let track = tracks.get(&number)?;
            let seen: Vec<_> = track
                .observations
                .iter()
                .filter_map(|(view, o)| Some((*view, cameras.get(view)?, o)))
                .collect();
            let mut best: Option<Landmark> = None;
            for (view, camera, o) in &seen {
                let Some(position) = point_on(mesh, camera, o.coords.into()) else {
                    continue;
                };
                let observations = agreeing(options, position, &seen);
                if observations.len() > best.as_ref().map_or(0, |b| b.observations.len()) {
                    best = Some(Landmark {
                        describer: track.describer,
                        parallax_robust: true,
                        locked: false,
                        reference_view: Some(*view),
                        color: [255; 3],
                        position,
                        observations,
                    });
                }
            }
            let landmark = best?;
            is_ahead(&landmark, cameras).then_some((number, landmark))
        })
        .collect()
}

/// The point of one track at one of its measured depths: that which most of its views agree on.
fn place_track(
    options: &Options,
    track: &StoredTrack,
    seen: &[(IndexT, &Camera, &av_matching::tracks::Observation)],
) -> Option<Landmark> {
    let mut best: Option<Landmark> = None;
    for (_, camera, o) in seen.iter().filter(|(_, _, o)| o.depth > 0.0) {
        let point = point_at(camera.intrinsic, o.coords.into(), o.depth);
        let position = camera.pose.rotation.transpose() * point + camera.pose.center;
        let observations = agreeing(options, position, seen);
        if observations.len() > best.as_ref().map_or(1, |b| b.observations.len()) {
            best = Some(Landmark {
                describer: track.describer,
                // Its depth does not come from the angle it is seen under.
                parallax_robust: true,
                locked: false,
                reference_view: None,
                color: [255; 3],
                position,
                observations,
            });
        }
    }
    best.filter(|landmark| landmark.observations.len() >= options.min_observations)
}

/// Where a pixel's point is in the camera's frame, at a distance along the camera's axis.
pub(crate) fn point_at(intrinsic: &Intrinsic, pixel: Vector2<f64>, depth: f64) -> Vector3<f64> {
    let on_plane = intrinsic.remove_distortion(intrinsic.image_to_camera(pixel));
    on_plane.push(1.0) * depth
}

/// The points of the tracks `numbers` at their measured depths, where they have one that at
/// least another view agrees with.
pub fn place_tracks(
    options: &Options,
    cameras: &BTreeMap<IndexT, Camera>,
    tracks: &StoredTracks,
    numbers: &[usize],
) -> Vec<(usize, Landmark)> {
    numbers
        .par_iter()
        .filter_map(|&number| {
            let track = tracks.get(&number)?;
            let seen: Vec<_> = track
                .observations
                .iter()
                .filter_map(|(view, o)| Some((*view, cameras.get(view)?, o)))
                .collect();
            let landmark = place_track(options, track, &seen)?;
            is_ahead(&landmark, cameras).then_some((number, landmark))
        })
        .collect()
}
