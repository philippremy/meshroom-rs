//! The depths that semi-global matching tries: upstream's `SgmDepthList`.
//!
//! Each other view gives the depths along the reference camera's principal ray that are a pixel
//! apart in its image. The list steps through the range with, at every depth, the finest step
//! of any view.

use std::ops::Range;

use av_mvs::geometry::line_in_image;
use av_mvs::{Camera, Cameras, Region, ViewAngles};
use av_numeric::angle_or_zero;
use av_sfmdata::{Observation, SfmData};
use nalgebra::{Vector2, Vector3};

#[derive(Debug, Clone, Copy)]
pub struct DepthListSettings {
    /// The downscale of semi-global matching.
    pub scale: u32,
    /// A fixed multiple of the views' step, or `None` for the step itself.
    pub step_z: Option<u32>,
    pub max_depths: usize,
    /// Keep to the range of the scene's points, widened by this part of it on either side.
    pub sfm_range_margin: Option<f64>,
    pub angles: ViewAngles,
    /// Take only the points seen in this part of the reference image, and look along the ray
    /// through its middle. `None` takes all, and the principal ray.
    pub region: Option<Region>,
}

impl Default for DepthListSettings {
    fn default() -> Self {
        Self {
            scale: 2,
            step_z: None,
            max_depths: 1500,
            sfm_range_margin: Some(0.2),
            angles: ViewAngles::default(),
            region: None,
        }
    }
}

/// The depths of one reference view.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthList {
    /// In ascending order.
    pub depths: Vec<f32>,
    /// For each other view used: its camera and the depths it is compared at.
    pub views: Vec<(usize, Range<u32>)>,
}

/// How far the far end of the range reaches past the scene's points, when a view's image does
/// not give depths of its own.
const FALLBACK_REACH: f32 = 1.5;
/// The part of the points' distances left below the far end of their range.
const RANGE_PERCENTILE: f64 = 0.999;

/// Distances of points from the plane of the reference camera.
struct ViewPlane {
    center: Vector3<f64>,
    normal: Vector3<f64>,
}

impl ViewPlane {
    fn of(camera: &Camera) -> Self {
        Self {
            center: camera.center,
            normal: camera.forward(),
        }
    }

    /// Positive in front of the camera.
    fn distance(&self, point: Vector3<f64>) -> f64 {
        (point.dot(&self.normal) - self.center.dot(&self.normal))
            / self.normal.dot(&self.normal).sqrt()
    }
}

/// Whether the point that a camera saw at `observation` counts: those outside the region, if
/// one is given, do not.
fn counts(observation: &Observation, region: Option<Region>, downscale: u32) -> bool {
    region.is_none_or(|r| r.contains(observation.position.x, observation.position.y, downscale))
}

/// What the scene's points say about the depths of one view.
struct Observed {
    count: usize,
    near: f32,
    far: f32,
    middle: f32,
}

fn observed(sfm: &SfmData, camera: &Camera, region: Option<Region>, downscale: u32) -> Observed {
    let plane = ViewPlane::of(camera);
    let mut distances = Vec::new();
    let mut sum = Vector3::zeros();
    for landmark in sfm.landmarks.values() {
        let own = landmark.observations.get(&camera.view);
        if own.is_some_and(|o| counts(o, region, downscale)) {
            distances.push(plane.distance(landmark.position).abs() as f32);
            sum += landmark.position;
        }
    }
    let count = distances.len();
    if count == 0 {
        return Observed {
            count,
            near: 0.0,
            far: 0.0,
            middle: 0.0,
        };
    }
    distances.sort_by(f32::total_cmp);
    // The nearest and farthest thousandth are taken for outliers, as Boost's tail quantile
    // counts them.
    let outliers = ((count as f64 * (1.0 - RANGE_PERCENTILE)).ceil() as usize).clamp(1, count);
    let middle = sum / f64::from(count as f32);
    Observed {
        count,
        near: distances[outliers - 1],
        far: distances[count - outliers],
        middle: plane.distance(middle).abs() as f32,
    }
}

/// The nearest and farthest of the points that two views share.
fn shared_range(
    sfm: &SfmData,
    rc: &Camera,
    tc: &Camera,
    region: Option<Region>,
    downscale: u32,
) -> Option<(f64, f64)> {
    let plane = ViewPlane::of(rc);
    sfm.landmarks
        .values()
        .filter(|l| {
            l.observations.contains_key(&tc.view)
                && l.observations
                    .get(&rc.view)
                    .is_some_and(|o| counts(o, region, downscale))
        })
        .map(|l| plane.distance(l.position).abs())
        .fold(None, |range, d| {
            let (near, far) = range.unwrap_or((d, d));
            Some((near.min(d), far.max(d)))
        })
}

/// The depths at which a ray of the reference camera passes from one pixel of the other
/// view to the next. `None` if the two views share no points.
fn epipolar_depths(
    sfm: &SfmData,
    rc: &Camera,
    tc: &Camera,
    middle: Option<f32>,
    settings: &DepthListSettings,
    downscale: u32,
) -> Option<Vec<f32>> {
    let plane = ViewPlane::of(rc);
    // The principal ray, or that through the middle of the region.
    let principal = match settings.region {
        Some(r) => Vector2::new(
            f64::from(r.left) + f64::from(r.width()) * 0.5,
            f64::from(r.top) + f64::from(r.height()) * 0.5,
        ),
        None => Vector2::new(f64::from(rc.width) * 0.5, f64::from(rc.height) * 0.5),
    };
    let at_depth = |depth: f64| tc.project(rc.ray(principal) * depth + rc.center);
    let middle_pixel = at_depth(f64::from(middle.unwrap_or(-1.0)));
    let (near, far) = shared_range(sfm, rc, tc, settings.region, downscale)?;
    let (from, to) = line_in_image(
        at_depth(near),
        at_depth(far),
        f64::from(tc.width),
        f64::from(tc.height),
    );

    let length = (to - from).norm() as i32;
    let steps = length / settings.scale as i32;
    let step = (to - from).normalize() * f64::from(settings.scale.max(1));
    let depth_of = |pixel: Vector2<f64>| {
        rc.triangulate(principal, tc, pixel)
            .map(|p| plane.distance(p) as f32)
    };

    // Which way along the line the depth grows.
    let (Some(depth), Some(next)) = (depth_of(middle_pixel), depth_of(middle_pixel + step)) else {
        return Some(Vec::new());
    };
    let forward = depth <= next;

    let ray = rc.ray(principal);
    let mut depths = Vec::new();
    let mut previous = -1.0f32;
    for i in 0..steps.max(0) {
        let pixel = if forward {
            from + step * f64::from(i)
        } else {
            to - step * f64::from(i)
        };
        if !tc.contains(pixel) {
            continue;
        }
        let angle = angle_or_zero(&ray, &tc.ray(pixel)) as f32;
        if angle < settings.angles.min || angle > settings.angles.max {
            continue;
        }
        let Some(depth) = depth_of(pixel) else {
            continue;
        };
        if depth > 0.0 && depth > previous {
            depths.push(depth);
            previous = depth + f32::EPSILON;
        }
    }
    Some(depths)
}

/// Depths a few reference pixels apart, for a view whose image gives too few.
fn pixel_size_depths(rc: &Camera, scale: u32, near: f32, middle: f32, far: f32) -> Vec<f32> {
    const STEP: u32 = 6;
    const HALF: usize = 1024;
    let normal = rc.forward();
    let pixels = f64::from(scale * STEP);
    // The distance from a point at `depth` to the ray a few pixels beside its own.
    let size = |depth: f32| -> f32 {
        let point = rc.center + normal * f64::from(depth);
        let pixel = rc.project(point) + Vector2::new(pixels, 0.0);
        let ray = rc.ray(pixel).normalize();
        ray.cross(&(rc.center - point)).norm() as f32
    };

    let mut top = middle;
    let mut above = 0;
    while top < far && above < HALF {
        top += size(top);
        above += 1;
    }
    let mut bottom = middle;
    let mut below = 0;
    while bottom > near && below < HALF * 2 - above {
        bottom -= size(bottom);
        below += 1;
    }

    let mut depths = Vec::new();
    let mut depth = bottom;
    while depth < top && depths.len() < 2 * HALF {
        depths.push(depth);
        let step = size(depth);
        if step <= 0.0 {
            break;
        }
        depth += step;
    }
    depths
}

/// The index of the value of a sorted list nearest to `value`, or `None` if all are smaller.
fn nearest(sorted: &[f32], value: f32) -> Option<usize> {
    let after = sorted.partition_point(|&v| v < value);
    if after == sorted.len() {
        None
    } else if after > 0 && value - sorted[after - 1] < sorted[after] - value {
        Some(after - 1)
    } else {
        Some(after)
    }
}

/// From `first` up to `last`, each step the finest that any view has at that depth.
fn steps(first: f32, last: f32, scale: f32, views: &[Vec<f32>]) -> Vec<f32> {
    let mut depths = Vec::new();
    let mut depth = first;
    while depth < last {
        depths.push(depth);
        let mut step = last - first;
        for view in views {
            if let Some(i) = nearest(view, depth)
                && i + 1 < view.len()
            {
                step = step.min((view[i] - view[i + 1]).abs());
            }
        }
        let next = depth + step * scale;
        if next <= depth {
            break;
        }
        depth = next;
    }
    depths
}

/// The depths to try for camera `rc` against the cameras `tcs`. `None` if the scene's points do
/// not tell where to look.
pub fn depth_list(
    cameras: &Cameras,
    sfm: &SfmData,
    rc: usize,
    tcs: &[usize],
    settings: &DepthListSettings,
) -> Option<DepthList> {
    let camera = &cameras.cameras[rc];
    let observed = observed(sfm, camera, settings.region, cameras.downscale);
    if observed.count < 2 {
        return None;
    }
    // With very few points their middle is not to be relied on.
    let middle = (observed.count >= 10).then_some(observed.middle);

    let per_view: Vec<Vec<f32>> = tcs
        .iter()
        .map(|&tc| {
            let depths = epipolar_depths(
                sfm,
                camera,
                &cameras.cameras[tc],
                middle,
                settings,
                cameras.downscale,
            )
            .unwrap_or_default();
            if depths.len() < 10 {
                pixel_size_depths(
                    camera,
                    settings.scale,
                    observed.near,
                    observed.middle,
                    observed.far * FALLBACK_REACH,
                )
            } else {
                depths
            }
        })
        .collect();

    let all = per_view.iter().flatten();
    let mut first = all.clone().copied().fold(f32::INFINITY, f32::min);
    let mut last = all.copied().fold(f32::NEG_INFINITY, f32::max);
    if first > last {
        return None;
    }
    if let Some(margin) = settings.sfm_range_margin
        && observed.count > 10
    {
        let margin = (margin * f64::from(observed.far - observed.near)) as f32;
        let low = (observed.near - margin).max(0.0);
        let high = observed.far + margin;
        // Only if the two ranges have something in common.
        if last >= low && first <= high {
            first = first.max(low);
            last = last.min(high);
        }
    }

    let mut depths = steps(first, last, settings.step_z.unwrap_or(1) as f32, &per_view);
    if settings.max_depths > 0 && depths.len() > settings.max_depths {
        let scale = depths.len() as f32 / settings.max_depths as f32;
        depths = steps(first, last, scale, &per_view);
        depths.truncate(settings.max_depths);
    }
    if depths.is_empty() {
        return None;
    }

    let views = tcs
        .iter()
        .zip(&per_view)
        .filter_map(|(&tc, view)| {
            let (near, far) = (*view.first()?, *view.last()?);
            let begin = nearest(&depths, near).unwrap_or(0);
            let end = nearest(&depths, far).unwrap_or(depths.len() - 1);
            Some((tc, begin as u32..end as u32 + 1))
        })
        .collect();
    Some(DepthList { depths, views })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_finest_step_of_any_view_is_taken() {
        let coarse = vec![1.0, 2.0, 3.0, 4.0];
        let fine = vec![2.0, 2.25, 2.5];
        let depths = steps(1.0, 3.6, 1.0, &[coarse, fine]);
        // Below its range a view counts with its first step; past it, not at all.
        assert_eq!(depths, [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.5]);
    }

    #[test]
    fn the_nearest_value_of_a_sorted_list() {
        let list = [1.0, 2.0, 4.0];
        assert_eq!(nearest(&list, 0.0), Some(0));
        assert_eq!(nearest(&list, 2.9), Some(1));
        assert_eq!(nearest(&list, 3.0), Some(2));
        assert_eq!(nearest(&list, 4.5), None);
    }
}
