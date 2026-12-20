//! Which views to compare a view's image with.

use std::collections::BTreeMap;

use av_sfmdata::{Observation, SfmData, View};
use nalgebra::Vector3;

use crate::Cameras;

/// The angles in degrees between the rays of two views to a shared point for the two to count
/// as a pair.
#[derive(Debug, Clone, Copy)]
pub struct ViewAngles {
    pub min: f32,
    pub max: f32,
}

impl Default for ViewAngles {
    fn default() -> Self {
        Self {
            min: 2.0,
            max: 70.0,
        }
    }
}

/// The direction, in the world, along which a view sees one of its observations.
fn ray(sfm: &SfmData, view: &View, observation: &Observation) -> Option<Vector3<f64>> {
    let (intrinsic, pose) = sfm.camera(view)?;
    let ray = intrinsic.back_project(observation.position);
    Some((pose.rotation.transpose() * ray).normalize())
}

fn angle(a: &Vector3<f64>, b: &Vector3<f64>) -> f64 {
    let cosine = a.dot(b) / (a.norm() * b.norm());
    cosine
        .clamp(-1.0 + 1.0e-8, 1.0 - 1.0e-8)
        .acos()
        .to_degrees()
}

/// Calls `pair` with the index of another camera and the angle between the rays, for every
/// landmark that the camera `of` shares with it and that `keep` accepts.
fn shared_points(
    cameras: &Cameras,
    sfm: &SfmData,
    of: usize,
    keep: impl Fn(&Observation) -> bool,
    mut pair: impl FnMut(usize, f64),
) {
    let id = cameras.cameras[of].view;
    let view = &sfm.views[&id];
    for landmark in sfm.landmarks.values() {
        let Some(own) = landmark.observations.get(&id) else {
            continue;
        };
        if !keep(own) {
            continue;
        }
        let Some(own_ray) = ray(sfm, view, own) else {
            continue;
        };
        for (&other_id, other) in &landmark.observations {
            if other_id == id {
                continue;
            }
            let Some(index) = cameras.of_view(other_id) else {
                continue;
            };
            if let Some(other_ray) = ray(sfm, &sfm.views[&other_id], other) {
                pair(index, angle(&own_ray, &other_ray));
            }
        }
    }
}

/// The `count` best scored, best first; equal scores in the order of the cameras.
fn best(scores: BTreeMap<usize, f32>, count: usize) -> Vec<(usize, f32)> {
    let mut scores: Vec<_> = scores.into_iter().collect();
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    scores.truncate(count);
    scores
}

/// Up to `count` cameras that share the most points with camera `of` at a usable angle, and at
/// least 21 of them.
pub fn nearest_cameras(
    cameras: &Cameras,
    sfm: &SfmData,
    of: usize,
    angles: ViewAngles,
    count: usize,
) -> Vec<usize> {
    let mut scores = BTreeMap::new();
    shared_points(
        cameras,
        sfm,
        of,
        |_| true,
        |other, angle| {
            if angle >= f64::from(angles.min) && angle <= f64::from(angles.max) {
                *scores.entry(other).or_insert(0.0) += 1.0;
            }
        },
    );
    best(scores, count)
        .into_iter()
        .filter(|&(_, shared)| shared > 20.0)
        .map(|(camera, _)| camera)
        .collect()
}

/// Up to `count` of the `candidates`, ordered by the points they share with camera `of` inside
/// its image, each weighted by its angle: most between 10 and 50 degrees, none below 1 or above
/// 150.
pub fn nearest_cameras_in_image(
    cameras: &Cameras,
    sfm: &SfmData,
    of: usize,
    candidates: &[usize],
    count: usize,
) -> Vec<usize> {
    let camera = &cameras.cameras[of];
    // Observations are in pixels of the full image.
    let width = f64::from(camera.width * cameras.downscale);
    let height = f64::from(camera.height * cameras.downscale);
    let mut scores: BTreeMap<usize, f32> = candidates.iter().map(|&c| (c, 0.0)).collect();
    shared_points(
        cameras,
        sfm,
        of,
        |own| {
            let p = own.position;
            p.x >= 0.0 && p.x < width && p.y >= 0.0 && p.y < height
        },
        |other, angle| {
            if let Some(score) = scores.get_mut(&other) {
                *score += weight(angle);
            }
        },
    );
    scores.retain(|_, score| *score > 0.0);
    best(scores, count).into_iter().map(|(c, _)| c).collect()
}

/// Rises from 1 to 10 degrees, is one up to 50, and falls to zero at 150. Upstream passes the
/// angle as a whole number of degrees.
fn weight(angle: f64) -> f32 {
    let x = angle as i32;
    match x {
        2..=10 => (x - 1) as f32 / 9.0,
        11..=50 => 1.0,
        51..=150 => 1.0 - (x - 50) as f32 / 100.0,
        _ => 0.0,
    }
}
