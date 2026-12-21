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
pub(crate) fn pixel_size(camera: &Camera, point: Vector3<f64>, distance: f64) -> f64 {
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
mod tests {
    use super::*;

    const SETTINGS: FilterSettings = FilterSettings {
        tolerance: 2.0,
        ball: 0,
        ball_weak: 0,
        min_consistent: 3,
        min_consistent_weak: 4,
    };

    /// A camera at `x` looking along z, 64 pixels square.
    fn camera_at(view: u32, x: f64) -> Camera {
        let projection = nalgebra::Matrix3x4::new(
            100.0,
            0.0,
            32.0,
            -100.0 * x,
            0.0,
            100.0,
            32.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
        );
        Camera::new(view, "".into(), 1, (64, 64), projection).unwrap()
    }

    /// The distance from the camera to the plane z = 5 at each pixel; `scale` spoils it.
    fn plane(camera: &Camera, scale: f32) -> Vec<f32> {
        (0..64 * 64)
            .map(|i| {
                let pixel = Vector2::new((i % 64) as f64, (i / 64) as f64);
                (camera.ray(pixel).norm() * 5.0) as f32 * scale
            })
            .collect()
    }

    #[test]
    fn each_view_counts_for_itself() {
        let cameras = [
            camera_at(0, 0.0),
            camera_at(1, 0.8),
            camera_at(2, -0.8),
            camera_at(3, 0.4),
        ];
        let depths = [
            plane(&cameras[0], 1.0),
            plane(&cameras[1], 1.0),
            plane(&cameras[2], 1.0),
            // This one sees the plane twice as far.
            plane(&cameras[3], 2.0),
        ];
        let similarity = vec![-0.5; 64 * 64];
        let view = |i: usize| ViewMaps {
            camera: &cameras[i],
            width: 64,
            height: 64,
            depth: &depths[i],
            similarity: &similarity,
        };
        let settings = FilterSettings {
            ball: 1,
            ..SETTINGS
        };
        let counts = consistent_views(&view(0), &[view(1), view(3), view(2)], &settings);
        // Where the other views see the plane, two of the three agree, whatever their order.
        let middle = counts[32 * 64 + 32];
        assert_eq!(middle, 2);
        let counts = consistent_views(&view(0), &[view(1), view(3)], &settings);
        assert_eq!(counts[32 * 64 + 32], 1);
    }

    fn run(count: u8, depth: f32, similarity: f32) -> (f32, f32) {
        let (mut d, mut s) = ([depth], [similarity]);
        filter(&mut d, &mut s, &[count], &SETTINGS);
        (d[0], s[0])
    }

    #[test]
    fn a_strong_depth_needs_the_views_asked_for() {
        // Three views in all: this one and two that agree.
        assert_eq!(run(2, 5.0, -0.5), (5.0, -0.5));
        assert_eq!(run(1, 5.0, -0.5), (-1.0, 1.0));
    }

    #[test]
    fn a_weak_depth_with_enough_views_becomes_strong() {
        assert_eq!(run(3, 5.0, 1.0), (5.0, -1.0));
        assert_eq!(run(4, 5.0, 1.5), (5.0, -0.5));
        // With fewer, it stays weak, unless one view only agrees.
        assert_eq!(run(2, 5.0, 1.0), (5.0, 1.0));
        assert_eq!(run(1, 5.0, 1.0), (-1.0, 1.0));
        assert_eq!(run(0, 5.0, 1.0), (-1.0, 1.0));
    }

    #[test]
    fn a_masked_depth_stays() {
        assert_eq!(run(0, -2.0, 1.0), (-2.0, 1.0));
    }
}
