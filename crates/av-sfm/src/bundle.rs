//! One bundle adjustment of a scene, as upstream's `BundleAdjustmentCeres` poses it to Ceres.
//!
//! Pinhole cameras with no distortion or `radialk3`, and reprojection errors only. What else
//! upstream's adjuster knows is refused: rigs, depths, landmarks held in a view's frame,
//! surveys, constraints and priors.

use std::collections::BTreeMap;

use av_camera::{DistortionKind, InitMode, Intrinsic, Projection, rotation_exp};
use av_core::IndexT;
use av_sfmdata::{Pose, SfmData};
use av_solver::{BlockId, CostFunction, Loss, Manifold, Options, Problem, Summary, Termination};
use nalgebra::{Matrix2x3, Matrix3, Vector2, Vector3};

/// The largest correction to the focal length's prior, as a part of the longer image side.
const FOCAL_RANGE: f64 = 0.2;
/// How far the principal point may be from the centre, as a part of the image size.
const CENTER_RANGE: f64 = 0.05;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("bundle adjustment does not handle {0} yet")]
    Unsupported(&'static str),
    #[error("view {0} observes a landmark but is unknown or has no intrinsic")]
    IncompleteView(IndexT),
}

/// Ceres's `AngleAxisRotatePoint`.
fn rotate(vector: &Vector3<f64>, point: &Vector3<f64>) -> Vector3<f64> {
    let angle = vector.x.hypot(vector.y).hypot(vector.z);
    if angle == 0.0 {
        return point + vector.cross(point);
    }
    let (sin, cos) = angle.sin_cos();
    let axis = vector / angle;
    let along = axis.dot(point) * (1.0 - cos);
    point * cos + axis.cross(point) * sin + axis * along
}

/// Ceres's `RotationMatrixToAngleAxis`, by way of the quaternion.
fn rotation_vector(r: &Matrix3<f64>) -> Vector3<f64> {
    // w, x, y, z
    let mut q = [0.0; 4];
    let trace = r[(0, 0)] + r[(1, 1)] + r[(2, 2)];
    if trace >= 0.0 {
        let t = (trace + 1.0).sqrt();
        q[0] = 0.5 * t;
        let t = 0.5 / t;
        q[1] = (r[(2, 1)] - r[(1, 2)]) * t;
        q[2] = (r[(0, 2)] - r[(2, 0)]) * t;
        q[3] = (r[(1, 0)] - r[(0, 1)]) * t;
    } else {
        let mut i = 0;
        if r[(1, 1)] > r[(0, 0)] {
            i = 1;
        }
        if r[(2, 2)] > r[(i, i)] {
            i = 2;
        }
        let j = (i + 1) % 3;
        let k = (j + 1) % 3;
        let t = (r[(i, i)] - r[(j, j)] - r[(k, k)] + 1.0).sqrt();
        q[i + 1] = 0.5 * t;
        let t = 0.5 / t;
        q[0] = (r[(k, j)] - r[(j, k)]) * t;
        q[j + 1] = (r[(j, i)] + r[(i, j)]) * t;
        q[k + 1] = (r[(k, i)] + r[(i, k)]) * t;
    }
    let sine = q[1].hypot(q[2]).hypot(q[3]);
    let scale = if sine != 0.0 {
        let sign = 1.0f64.copysign(q[0]);
        2.0 * (sign * sine).atan2(sign * q[0]) / sine
    } else {
        2.0
    };
    Vector3::new(q[1], q[2], q[3]) * scale
}

/// The left Jacobian of the rotation group at a rotation vector, and its inverse.
fn left_jacobian(a: &Vector3<f64>) -> Matrix3<f64> {
    let squared = a.norm_squared();
    let angle = squared.sqrt();
    let (first, second) = if angle < 1e-4 {
        (0.5 - squared / 24.0, 1.0 / 6.0 - squared / 120.0)
    } else {
        let half = (0.5 * angle).sin();
        (
            2.0 * half * half / squared,
            (angle - angle.sin()) / (squared * angle),
        )
    };
    let cross = a.cross_matrix();
    Matrix3::identity() + cross * first + cross * cross * second
}

fn inverse_left_jacobian(a: &Vector3<f64>) -> Matrix3<f64> {
    let squared = a.norm_squared();
    let angle = squared.sqrt();
    let second = if angle < 1e-4 {
        1.0 / 12.0 + squared / 720.0
    } else {
        let half = 0.5 * angle;
        (1.0 - half / half.tan()) / squared
    };
    let cross = a.cross_matrix();
    Matrix3::identity() - cross * 0.5 + cross * cross * second
}

/// A pose as `[rotation vector, centre]`, moved in the camera's frame: the rotation by
/// `exp(w) R`, the centre by `R' v`.
struct PoseFrame;

impl Manifold for PoseFrame {
    fn tangent_size(&self) -> usize {
        6
    }

    fn plus(&self, x: &[f64], delta: &[f64], moved: &mut [f64]) {
        let rotation = rotation_exp(&Vector3::new(x[0], x[1], x[2]));
        let turn = rotation_exp(&Vector3::new(delta[0], delta[1], delta[2]));
        moved[..3].copy_from_slice(rotation_vector(&(turn * rotation)).as_slice());
        let center = Vector3::new(x[3], x[4], x[5])
            + rotation.transpose() * Vector3::new(delta[3], delta[4], delta[5]);
        moved[3..6].copy_from_slice(center.as_slice());
    }

    fn plus_jacobian(&self, x: &[f64], jacobian: &mut [f64]) {
        let a = Vector3::new(x[0], x[1], x[2]);
        let turn = inverse_left_jacobian(&a);
        let shift = rotation_exp(&a).transpose();
        jacobian.fill(0.0);
        for i in 0..3 {
            for j in 0..3 {
                jacobian[i * 6 + j] = turn[(i, j)];
                jacobian[(i + 3) * 6 + j + 3] = shift[(i, j)];
            }
        }
    }
}

/// `[fx, fy, cx, cy]` with what is locked taken out of the step.
struct FocalAndCenter {
    /// `fx / fy`, held while the ratio is locked.
    ratio: f64,
    focal_locked: bool,
    ratio_locked: bool,
    center_locked: bool,
}

impl Manifold for FocalAndCenter {
    fn tangent_size(&self) -> usize {
        let focal = match (self.focal_locked, self.ratio_locked) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => 2,
        };
        focal + if self.center_locked { 0 } else { 2 }
    }

    fn plus(&self, x: &[f64], delta: &[f64], moved: &mut [f64]) {
        moved.copy_from_slice(x);
        let mut delta = delta.iter();
        let mut next = || delta.next().copied().unwrap_or_default();
        if !self.focal_locked {
            if self.ratio_locked {
                let d = next();
                moved[0] = (x[1] + d) * self.ratio;
                moved[1] = x[1] + d;
            } else {
                moved[0] += next();
                moved[1] += next();
            }
        }
        if !self.center_locked {
            moved[2] += next();
            moved[3] += next();
        }
    }

    fn plus_jacobian(&self, _x: &[f64], jacobian: &mut [f64]) {
        let width = self.tangent_size();
        jacobian.fill(0.0);
        let mut column = 0;
        if !self.focal_locked {
            if self.ratio_locked {
                // Upstream has these two the other way round.
                jacobian[0] = self.ratio;
                jacobian[width] = 1.0;
                column += 1;
            } else {
                jacobian[0] = 1.0;
                jacobian[width + 1] = 1.0;
                column += 2;
            }
        }
        if !self.center_locked {
            jacobian[2 * width + column] = 1.0;
            jacobian[3 * width + column + 1] = 1.0;
        }
    }
}

/// The reprojection error of one observation, in feature scales. Its parameter blocks are the
/// intrinsics, the distortion, the pose and the point.
struct Reprojection {
    observed: Vector2<f64>,
    scale: f64,
    half_size: Vector2<f64>,
    distorted: bool,
}

impl Reprojection {
    fn new(intrinsic: &Intrinsic, observed: Vector2<f64>, scale: f64) -> Self {
        Self {
            observed,
            scale: if scale > 1e-12 { scale } else { 1.0 },
            half_size: Vector2::new(f64::from(intrinsic.width), f64::from(intrinsic.height)) * 0.5,
            distorted: intrinsic.distortion.is_some(),
        }
    }
}

impl CostFunction for Reprojection {
    fn residual_size(&self) -> usize {
        2
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let [intrinsics, distortion, pose, point] =
            [parameters[0], parameters[1], parameters[2], parameters[3]];
        let turn = Vector3::new(pose[0], pose[1], pose[2]);
        let offset = Vector3::new(point[0] - pose[3], point[1] - pose[4], point[2] - pose[5]);
        let x = rotate(&turn, &offset);
        let inverse = 1.0 / x.z;
        let p = Vector2::new(x.x * inverse, x.y * inverse);
        let r2 = p.norm_squared();
        let k = if self.distorted {
            [distortion[0], distortion[1], distortion[2]]
        } else {
            [0.0; 3]
        };
        let factor = 1.0 + k[0] * r2 + k[1] * r2 * r2 + k[2] * r2 * r2 * r2;
        let d = p * factor;
        let focal = Vector2::new(intrinsics[0], intrinsics[1]);
        let principal = Vector2::new(intrinsics[2], intrinsics[3]) + self.half_size;
        let weight = 1.0 / self.scale;
        let residual = (d.component_mul(&focal) + principal - self.observed) * weight;
        residuals[0] = residual.x;
        residuals[1] = residual.y;

        let Some(jacobians) = jacobians else {
            return;
        };
        let by_intrinsics = &mut *jacobians[0];
        by_intrinsics[0] = d.x * weight;
        by_intrinsics[2] = weight;
        by_intrinsics[5] = d.y * weight;
        by_intrinsics[7] = weight;

        // Below this radius upstream takes the distortion to be the identity.
        let central = r2 < 1e-21;
        if self.distorted && !central {
            let by_distortion = &mut *jacobians[1];
            let mut power = r2;
            for column in 0..3 {
                by_distortion[column] = focal.x * p.x * power * weight;
                by_distortion[3 + column] = focal.y * p.y * power * weight;
                power *= r2;
            }
        }

        let slope = 2.0 * k[0] + 4.0 * k[1] * r2 + 6.0 * k[2] * r2 * r2;
        let by_p = if central {
            nalgebra::Matrix2::identity()
        } else {
            nalgebra::Matrix2::new(
                factor + p.x * slope * p.x,
                p.x * slope * p.y,
                p.y * slope * p.x,
                factor + p.y * slope * p.y,
            )
        };
        let p_by_x = Matrix2x3::new(
            inverse,
            0.0,
            -x.x * inverse * inverse,
            0.0,
            inverse,
            -x.y * inverse * inverse,
        );
        let scaling = nalgebra::Matrix2::new(focal.x * weight, 0.0, 0.0, focal.y * weight);
        let by_x = scaling * by_p * p_by_x;

        let exact = turn.x == 0.0 && turn.y == 0.0 && turn.z == 0.0;
        let (rotation, by_turn) = if exact {
            // The first order formula `rotate` uses there.
            (
                Matrix3::identity() + turn.cross_matrix(),
                -offset.cross_matrix(),
            )
        } else {
            (
                rotation_exp(&turn),
                -x.cross_matrix() * left_jacobian(&turn),
            )
        };
        let by_point = by_x * rotation;
        let by_rotation = by_x * by_turn;
        let [.., by_pose, by_offset] = jacobians else {
            return;
        };
        for i in 0..2 {
            for j in 0..3 {
                by_pose[i * 6 + j] = by_rotation[(i, j)];
                by_pose[i * 6 + 3 + j] = -by_point[(i, j)];
                by_offset[i * 3 + j] = by_point[(i, j)];
            }
        }
    }
}

/// Whether the adjuster knows how this camera projects.
pub fn supports(intrinsic: &Intrinsic) -> Result<(), Error> {
    if intrinsic.projection != Projection::Pinhole {
        return Err(Error::Unsupported("cameras other than pinhole"));
    }
    if intrinsic.undistortion.is_some() {
        return Err(Error::Unsupported("undistortion models"));
    }
    match &intrinsic.distortion {
        Some(distortion) if distortion.kind != DistortionKind::RadialK3 => {
            Err(Error::Unsupported("distortion models other than radialk3"))
        }
        _ => Ok(()),
    }
}

/// The intrinsics block of a camera and its distortion block, which holds a zero if it has
/// no distortion.
fn camera_values(intrinsic: &Intrinsic) -> ([f64; 4], Vec<f64>) {
    let scale_and_offset = [
        intrinsic.scale.x,
        intrinsic.scale.y,
        intrinsic.offset.x,
        intrinsic.offset.y,
    ];
    let distortion = intrinsic
        .distortion
        .as_ref()
        .map_or_else(|| vec![0.0], |d| d.params.clone());
    (scale_and_offset, distortion)
}

fn pose_values(pose: &Pose) -> [f64; 6] {
    let turn = rotation_vector(&pose.rotation);
    let c = &pose.center;
    [turn.x, turn.y, turn.z, c.x, c.y, c.z]
}

fn pose_from(values: &[f64]) -> Pose {
    Pose {
        rotation: rotation_exp(&Vector3::new(values[0], values[1], values[2])),
        center: Vector3::new(values[3], values[4], values[5]),
    }
}

/// What an adjustment does with a part of the scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Refined,
    /// Takes part as it is.
    Constant,
    /// Left out, with its observations.
    Ignored,
}

/// The parts of a scene an adjustment is not simply to refine. What is locked is held
/// whatever is said here.
#[derive(Clone, Debug, Default)]
pub struct States {
    pub poses: BTreeMap<IndexT, State>,
    pub intrinsics: BTreeMap<IndexT, State>,
    pub landmarks: BTreeMap<IndexT, State>,
}

fn state(states: &BTreeMap<IndexT, State>, id: IndexT) -> State {
    states.get(&id).copied().unwrap_or_default()
}

/// A block of the problem and whether it may move.
#[derive(Clone, Copy)]
struct Part {
    block: BlockId,
    refined: bool,
}

struct Bundle {
    problem: Problem<Reprojection>,
    poses: BTreeMap<IndexT, Part>,
    /// Intrinsics and distortion.
    intrinsics: BTreeMap<IndexT, (Part, Part)>,
    landmarks: BTreeMap<IndexT, Part>,
}

/// The problem of the scene, with everything free that is neither locked nor held by
/// `states`.
fn build(data: &SfmData, options: &BundleOptions, states: &States) -> Result<Bundle, Error> {
    if !data.survey_points.is_empty() {
        return Err(Error::Unsupported("surveyed points"));
    }
    if !data.constraints_2d.is_empty() || !data.constraint_points.is_empty() {
        return Err(Error::Unsupported("constraints"));
    }
    if !data.rotation_priors.is_empty() {
        return Err(Error::Unsupported("rotation priors"));
    }
    let mut problem = Problem::default();

    let mut poses = BTreeMap::new();
    for (&id, camera) in &data.poses {
        let state = state(&states.poses, id);
        if state == State::Ignored {
            continue;
        }
        let block = problem.add_block(&pose_values(&camera.pose));
        let refined = !camera.locked && state == State::Refined;
        if refined {
            problem.set_manifold(block, Box::new(PoseFrame));
        } else {
            problem.set_constant(block);
        }
        poses.insert(id, Part { block, refined });
    }

    let mut usage: BTreeMap<IndexT, usize> = BTreeMap::new();
    for view in data.views.values() {
        if let (Some(intrinsic), Some(pose)) = (view.intrinsic, view.pose)
            && data.poses.contains_key(&pose)
        {
            *usage.entry(intrinsic).or_default() += 1;
        }
    }

    let mut blocks = Vec::new();
    for (&id, intrinsic) in &data.intrinsics {
        let Some(&views) = usage.get(&id) else {
            continue;
        };
        let state = state(&states.intrinsics, id);
        if state == State::Ignored {
            continue;
        }
        supports(intrinsic)?;
        let block = problem.add_block(&camera_values(intrinsic).0);
        let refined = !intrinsic.locked && state == State::Refined;
        if refined {
            let (width, height) = (f64::from(intrinsic.width), f64::from(intrinsic.height));
            let mut ratio = 1.0;
            let mut ratio_locked = true;
            if !intrinsic.scale_locked {
                let prior = intrinsic.initial_scale;
                if prior.x > 0.0 && prior.y > 0.0 {
                    let range = FOCAL_RANGE * width.max(height);
                    let low = (prior.y - range).max(0.0);
                    let high = (prior.y + range).max(0.0);
                    let x = |y: f64| (y * prior.x / prior.y).max(0.0);
                    problem.set_bounds(block, 0, x(low), x(high));
                    problem.set_bounds(block, 1, low, high);
                } else {
                    problem.set_bounds(block, 0, 0.0, f64::INFINITY);
                    problem.set_bounds(block, 1, 0.0, f64::INFINITY);
                }
                ratio = intrinsic.scale.x / intrinsic.scale.y;
                ratio_locked = intrinsic.ratio_locked;
            }
            let center_locked = intrinsic.offset_locked
                || options.min_views_for_center == 0
                || views < options.min_views_for_center;
            if !center_locked {
                problem.set_bounds(block, 2, -CENTER_RANGE * width, CENTER_RANGE * width);
                problem.set_bounds(block, 3, -CENTER_RANGE * height, CENTER_RANGE * height);
            }
            problem.set_manifold(
                block,
                Box::new(FocalAndCenter {
                    ratio,
                    focal_locked: intrinsic.scale_locked,
                    ratio_locked,
                    center_locked,
                }),
            );
        } else {
            problem.set_constant(block);
        }
        blocks.push((id, Part { block, refined }));
    }

    let mut intrinsics = BTreeMap::new();
    for (id, own) in blocks {
        let intrinsic = &data.intrinsics[&id];
        let block = problem.add_block(&camera_values(intrinsic).1);
        // A locked camera's distortion is held too.
        let refined = own.refined
            && intrinsic.distortion.as_ref().is_some_and(|distortion| {
                !distortion.locked
                    && intrinsic.distortion_initialization_mode != InitMode::Calibrated
            });
        if !refined {
            problem.set_constant(block);
        }
        intrinsics.insert(id, (own, Part { block, refined }));
    }

    let loss = Loss {
        huber: Some(options.huber),
        weight: 1.0,
    };
    let mut landmarks = BTreeMap::new();
    for (&id, landmark) in &data.landmarks {
        let state = state(&states.landmarks, id);
        if state == State::Ignored {
            continue;
        }
        if landmark.reference_view.is_some() {
            return Err(Error::Unsupported("landmarks held in a view's frame"));
        }
        let x = &landmark.position;
        let point = problem.add_block(&[x.x, x.y, x.z]);
        problem.set_eliminated(point);
        let refined = options.refine_structure && !landmark.locked && state == State::Refined;
        if !refined {
            problem.set_constant(point);
        }
        for (&view_id, observation) in &landmark.observations {
            if observation.depth > 0.0 {
                return Err(Error::Unsupported("depths"));
            }
            let incomplete = || Error::IncompleteView(view_id);
            let view = data.views.get(&view_id).ok_or_else(incomplete)?;
            if !view.is_pose_independent() {
                return Err(Error::Unsupported("rigs"));
            }
            // An observation of a view whose pose is unknown or left out plays no part, as
            // upstream has it.
            let Some(pose) = view.pose.and_then(|id| poses.get(&id)) else {
                continue;
            };
            let intrinsic_id = view.intrinsic.ok_or_else(incomplete)?;
            let &(own, distortion) = intrinsics.get(&intrinsic_id).ok_or_else(incomplete)?;
            let cost = Reprojection::new(
                &data.intrinsics[&intrinsic_id],
                observation.position,
                observation.scale,
            );
            let blocks = [own.block, distortion.block, pose.block, point];
            problem.add_residual(cost, loss, &blocks);
        }
        landmarks.insert(
            id,
            Part {
                block: point,
                refined,
            },
        );
    }

    Ok(Bundle {
        problem,
        poses,
        intrinsics,
        landmarks,
    })
}

/// What upstream's `sfmExpanding` sets.
#[derive(Clone, Copy, Debug)]
pub struct BundleOptions {
    pub max_iterations: usize,
    pub huber: f64,
    /// The principal point is refined for a camera with at least this many views; 0: never.
    pub min_views_for_center: usize,
    /// Whether the points move.
    pub refine_structure: bool,
}

impl Default for BundleOptions {
    fn default() -> Self {
        Self {
            max_iterations: 50,
            huber: 16.0,
            min_views_for_center: 3,
            refine_structure: true,
        }
    }
}

impl BundleOptions {
    fn solver(&self) -> Options {
        Options {
            max_iterations: self.max_iterations,
            // Upstream raises Ceres's 5.
            max_invalid_steps: 10,
            ..Options::default()
        }
    }
}

/// The residuals and Jacobian of the scene's adjustment, where it starts.
pub fn linearize(
    data: &SfmData,
    options: &BundleOptions,
) -> Result<av_solver::Linearization, Error> {
    Ok(build(data, options, &States::default())?
        .problem
        .linearize())
}

/// Refines the poses, intrinsics and points of the scene. The scene is left as it was if the
/// solver fails.
pub fn adjust(
    data: &mut SfmData,
    options: &BundleOptions,
    states: &States,
) -> Result<Summary, Error> {
    let mut bundle = build(data, options, states)?;
    let summary = av_solver::solve(&mut bundle.problem, &options.solver());
    if summary.termination == Termination::Failure {
        return Ok(summary);
    }

    // What was held is not written back: going through the parameters would round it.
    let problem = &bundle.problem;
    for (id, part) in bundle.poses.iter().filter(|(_, part)| part.refined) {
        if let Some(camera) = data.poses.get_mut(id) {
            camera.pose = pose_from(problem.values(part.block));
        }
    }
    for (id, (own, distortion)) in &bundle.intrinsics {
        let Some(intrinsic) = data.intrinsics.get_mut(id) else {
            continue;
        };
        if own.refined {
            let v = problem.values(own.block);
            intrinsic.scale = Vector2::new(v[0], v[1]);
            intrinsic.offset = Vector2::new(v[2], v[3]);
        }
        if let Some(values) = &mut intrinsic.distortion
            && distortion.refined
        {
            values.params = problem.values(distortion.block).to_vec();
        }
    }
    for (id, part) in bundle.landmarks.iter().filter(|(_, part)| part.refined) {
        if let Some(landmark) = data.landmarks.get_mut(id) {
            let v = problem.values(part.block);
            landmark.position = Vector3::new(v[0], v[1], v[2]);
        }
    }
    Ok(summary)
}

/// Moves a camera so that the points project closest to where it saw them, with the points
/// and the camera's intrinsics held. `None` if the solver fails.
pub fn refine_pose(
    intrinsic: &Intrinsic,
    pose: &Pose,
    points: &[Vector3<f64>],
    observed: &[Vector2<f64>],
    options: &BundleOptions,
) -> Result<Option<Pose>, Error> {
    supports(intrinsic)?;
    let mut problem = Problem::default();
    let (scale_and_offset, distortion) = camera_values(intrinsic);
    let own = problem.add_block(&scale_and_offset);
    let distortion = problem.add_block(&distortion);
    problem.set_constant(own);
    problem.set_constant(distortion);
    let moved = problem.add_block(&pose_values(pose));
    problem.set_manifold(moved, Box::new(PoseFrame));
    let loss = Loss {
        huber: Some(options.huber),
        weight: 1.0,
    };
    for (x, &seen) in points.iter().zip(observed) {
        let point = problem.add_block(&[x.x, x.y, x.z]);
        problem.set_constant(point);
        let cost = Reprojection::new(intrinsic, seen, 1.0);
        problem.add_residual(cost, loss, &[own, distortion, moved, point]);
    }
    let summary = av_solver::solve(&mut problem, &options.solver());
    let usable = summary.termination != Termination::Failure;
    Ok(usable.then(|| pose_from(problem.values(moved))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The derivative of `f` at `x` by central differences, a row for each of its values.
    fn numeric(x: &[f64], rows: usize, f: impl Fn(&[f64], &mut [f64])) -> Vec<f64> {
        let mut out = vec![0.0; rows * x.len()];
        for k in 0..x.len() {
            let h = 1e-6 * x[k].abs().max(1.0);
            let (mut low, mut high) = (x.to_vec(), x.to_vec());
            low[k] -= h;
            high[k] += h;
            let (mut a, mut b) = (vec![0.0; rows], vec![0.0; rows]);
            f(&low, &mut a);
            f(&high, &mut b);
            for r in 0..rows {
                out[r * x.len() + k] = (b[r] - a[r]) / (2.0 * h);
            }
        }
        out
    }

    fn close(a: &[f64], b: &[f64]) {
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            assert!((a - b).abs() < 1e-5 * a.abs().max(1.0), "{i}: {a} and {b}");
        }
    }

    #[test]
    fn the_reprojection_derivatives_are_those_of_its_residual() {
        let cost = Reprojection {
            observed: Vector2::new(2000.0, 1500.0),
            scale: 3.0,
            half_size: Vector2::new(2016.0, 1512.0),
            distorted: true,
        };
        let parameters: [&[f64]; 4] = [
            &[3300.0, 3310.0, -12.0, 4.0],
            &[0.08, -0.27, 0.32],
            &[0.3, -0.7, 0.2, 0.1, -0.4, 0.3],
            &[0.6, -0.2, 2.5],
        ];
        let mut found: Vec<Vec<f64>> = parameters.iter().map(|p| vec![0.0; 2 * p.len()]).collect();
        let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
        cost.evaluate(&parameters, &mut [0.0; 2], Some(&mut jacobians));
        for block in 0..4 {
            let expected = numeric(parameters[block], 2, |x, out| {
                let mut moved = parameters;
                moved[block] = x;
                cost.evaluate(&moved, out, None);
            });
            close(&expected, &found[block]);
        }
    }

    #[test]
    fn a_pose_step_has_the_derivative_it_says() {
        for turn in [[0.0, 0.0, 0.0], [0.4, -1.3, 2.1]] {
            let x = [turn[0], turn[1], turn[2], 1.0, -2.0, 0.5];
            let mut found = [0.0; 36];
            PoseFrame.plus_jacobian(&x, &mut found);
            let expected = numeric(&[0.0; 6], 6, |delta, out| PoseFrame.plus(&x, delta, out));
            close(&expected, &found);
        }
    }

    #[test]
    fn a_rotation_and_its_vector_agree() {
        // The last two are past a right angle, where the trace is negative.
        for turn in [
            [0.0, 0.0, 0.0],
            [0.1, 0.2, -0.3],
            [3.0, 0.1, 0.2],
            [0.1, -2.9, 0.4],
        ] {
            let vector = Vector3::from_column_slice(&turn);
            let found = rotation_vector(&rotation_exp(&vector));
            assert!((found - vector).norm() < 1e-12, "{turn:?}: {found}");
        }
    }
}
