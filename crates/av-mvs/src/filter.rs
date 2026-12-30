//! Filtering depth maps against each other: upstream's `Fuser::filterGroups` and
//! `Fuser::filterDepthMaps`.
//!
//! A depth that is right is seen at the same place by the views around: a point of another
//! view's depth map, projected into this one, lands next to a pixel whose depth it matches. The
//! number of views that do so, per pixel, decides which depths stay.

use std::sync::atomic::{AtomicU8, Ordering};

use nalgebra::{Vector2, Vector3};
use rayon::prelude::*;

use crate::Camera;
use crate::geometry::line_in_image;

/// Upstream's options of the same names.
#[derive(Debug, Clone, Copy)]
pub struct FilterSettings {
    /// How far in depth two views' points may be to agree, in pixels.
    pub tolerance: f32,
    /// How many pixels around the one a point lands on count; with a weak similarity
    /// (`ball_weak`).
    pub ball: u32,
    pub ball_weak: u32,
    /// Fewest views that agree for a depth to stay; for a depth of weak similarity.
    pub min_consistent: i32,
    pub min_consistent_weak: i32,
}

/// The depths of a view and what they were found with. A depth that is not above zero is none;
/// a similarity of `1` or more is weak.
pub struct ViewMaps<'a> {
    pub camera: &'a Camera,
    pub width: usize,
    pub height: usize,
    pub depth: &'a [f32],
    pub similarity: &'a [f32],
}

/// The size of a pixel at `point`, seen from the camera, `distance` pixels apart.
pub fn pixel_size(camera: &Camera, point: Vector3<f64>, distance: f64) -> f64 {
    if distance == 0.0 {
        return 0.0;
    }
    let mut pixel = camera.project(point);
    pixel.x += distance;
    let direction = camera.ray(pixel).normalize();
    direction.cross(&(camera.center - point)).norm()
}

/// The size of a pixel at `point`: the distance in space between where the ray of the pixel of
/// `rc` meets the one `distance` pixels farther along the epipolar line in `tc`.
fn pixel_size_between(rc: &Camera, tc: &Camera, point: Vector3<f64>, distance: f64) -> f64 {
    if distance == 0.0 {
        return 0.0;
    }
    let rc_pixel = rc.project(point);

    // The direction of the epipolar line in the other image, towards the one the ray goes to.
    let ray = rc.ray(rc_pixel).normalize();
    let apart = f64::from((rc.center - tc.center).norm() as f32);
    let near = tc.project(ray * apart + rc.center);
    let far = tc.project(ray * apart * 500.0 + rc.center);
    let (from, to) = line_in_image(near, far, f64::from(tc.width), f64::from(tc.height));
    let step = (to - from).normalize() * distance;

    let moved: Vector2<f64> = tc.project(point) + step * distance;
    match rc.triangulate(rc_pixel, tc, moved) {
        Some(met) => (point - met).norm(),
        // As seen by the reference alone.
        None => pixel_size(rc, point, distance),
    }
}

/// Upstream's `getCamPixelSizePlaneSweepAlpha` for a scale and step of one.
fn pixel_size_of_pair(rc: &Camera, tc: &Camera, point: Vector3<f64>) -> f64 {
    (pixel_size_between(rc, tc, point, 1.0) + pixel_size(rc, point, 1.0)) * 0.5
}

/// For each pixel of `rc`, with how many of `others` it agrees: how many of them have a point
/// that lands within the tolerance of its depth.
///
/// Upstream does not clear its counts between two views, so that once a view agrees, all
/// the following are counted too. Here each view counts for itself.
pub fn consistent_views(rc: &ViewMaps, others: &[ViewMaps], settings: &FilterSettings) -> Vec<u8> {
    let (width, height) = (rc.width, rc.height);
    let mut counts = vec![0u8; width * height];
    let hits: Vec<AtomicU8> = (0..width * height).map(|_| AtomicU8::new(0)).collect();
    for tc in others {
        tc.depth
            .par_chunks(tc.width.max(1))
            .enumerate()
            .for_each(|(y, row)| {
                for (x, &depth) in row.iter().enumerate() {
                    if depth > 0.0 {
                        let point = tc.camera.center
                            + tc.camera.ray(Vector2::new(x as f64, y as f64)).normalize()
                                * f64::from(depth);
                        mark_nearby(rc, tc.camera, point, settings, &hits);
                    }
                }
            });
        for (count, hit) in counts.iter_mut().zip(&hits) {
            *count += hit.swap(0, Ordering::Relaxed);
        }
    }
    counts
}

/// Marks the pixels around where `point` lands in `rc` whose depth is that of the point.
fn mark_nearby(
    rc: &ViewMaps,
    tc: &Camera,
    point: Vector3<f64>,
    settings: &FilterSettings,
    hits: &[AtomicU8],
) {
    let pixel = rc.camera.project(point);
    if !rc.camera.contains(pixel) {
        return;
    }
    let (cx, cy) = (
        (pixel.x + 0.5).floor() as i64,
        (pixel.y + 0.5).floor() as i64,
    );
    let depth = (rc.camera.center - point).norm() as f32;
    let (width, height) = (rc.width as i64, rc.height as i64);
    let ball = if rc.similarity[(cy * width + cx) as usize] >= 1.0 {
        settings.ball_weak
    } else {
        settings.ball
    } as i64;
    let size = (f64::from(settings.tolerance) * pixel_size_of_pair(rc.camera, tc, point)) as f32;
    for y in (cy - ball).max(0)..=(cy + ball).min(height - 1) {
        for x in (cx - ball).max(0)..=(cx + ball).min(width - 1) {
            let at = (y * width + x) as usize;
            if (depth - rc.depth[at]).abs() < size {
                hits[at].store(1, Ordering::Relaxed);
            }
        }
    }
}

/// Removes the depths too few views agree with, and makes the weak ones strong that enough do.
/// A depth of `-2` or less is masked and stays.
pub fn filter(
    depth: &mut [f32],
    similarity: &mut [f32],
    consistent: &[u8],
    settings: &FilterSettings,
) {
    for ((depth, similarity), &count) in depth.iter_mut().zip(similarity).zip(consistent) {
        if *depth <= -2.0 {
            continue;
        }
        let count = i32::from(count);
        // Seen by enough views, a weakly supported point becomes a strongly supported one.
        if count >= settings.min_consistent_weak - 1 && *similarity >= 1.0 {
            *similarity -= 2.0;
        }
        // A weakly supported point needs at least two views.
        if count <= 1 && *similarity >= 1.0 {
            *depth = -1.0;
            *similarity = 1.0;
        }
        if count < settings.min_consistent - 1 && *similarity < 1.0 {
            *depth = -1.0;
            *similarity = 1.0;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/filter.rs"]
mod tests;
