//! One bundle adjustment of a scene, as upstream's `BundleAdjustmentCeres` poses it to Ceres.
//!
//! All camera models, reprojection errors, and for panoramas the matches between views that
//! only turn (`constraints_2d`) and the priors on their rotations; for videos, a smooth path of
//! the camera; surveyed points; and landmarks held on a mesh. What else upstream's adjuster
//! knows is refused: rigs, landmarks held in a view's frame without a mesh, and constraints of
//! points.

use std::collections::BTreeMap;

use av_camera::{
    InitMode, Intrinsic, Projector, inverse_left_jacobian, left_jacobian, rotation_exp,
    rotation_vector,
};
use av_core::IndexT;
use av_mesh::{Hit, RayMesh};
use av_sfmdata::{Pose, SfmData, SurveyPoint, View};
use av_solver::{
    BlockId, CostFunction, Loss, Manifold, Options, Problem, Robust, Summary, Termination,
};
use nalgebra::{Matrix2, Matrix2x3, Matrix3, Vector2, Vector3};
use rayon::prelude::*;

use crate::smoothness::{self, Smoothness, Weights};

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

/// A pose as `[rotation vector, centre]`, moved in the camera's frame: the rotation by
/// `exp(w) R`, the centre by `R' v`. What is locked is taken out of the step.
struct PoseFrame {
    rotation_locked: bool,
    center_locked: bool,
}

impl Manifold for PoseFrame {
    fn tangent_size(&self) -> usize {
        3 * (usize::from(!self.rotation_locked) + usize::from(!self.center_locked))
    }

    fn plus(&self, x: &[f64], delta: &[f64], moved: &mut [f64]) {
        let rotation = rotation_exp(&Vector3::new(x[0], x[1], x[2]));
        moved.copy_from_slice(x);
        let mut steps = delta.as_chunks::<3>().0.iter().map(|&d| Vector3::from(d));
        if !self.rotation_locked
            && let Some(turn) = steps.next()
        {
            let turned = rotation_exp(&turn) * rotation;
            moved[..3].copy_from_slice(rotation_vector(&turned).as_slice());
        }
        if !self.center_locked
            && let Some(shift) = steps.next()
        {
            let center = Vector3::new(x[3], x[4], x[5]) + rotation.transpose() * shift;
            moved[3..6].copy_from_slice(center.as_slice());
        }
    }

    fn plus_jacobian(&self, x: &[f64], jacobian: &mut [f64]) {
        let a = Vector3::new(x[0], x[1], x[2]);
        let width = self.tangent_size();
        jacobian.fill(0.0);
        let mut put = |row: usize, column: usize, m: Matrix3<f64>| {
            for i in 0..3 {
                for j in 0..3 {
                    jacobian[(row + i) * width + column + j] = m[(i, j)];
                }
            }
        };
        if !self.rotation_locked {
            put(0, 0, inverse_left_jacobian(&a));
        }
        if !self.center_locked {
            put(3, width - 3, rotation_exp(&a).transpose());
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
    projector: Projector,
    /// Where a camera without its `Undistortion` would have seen the point.
    observed: Vector2<f64>,
    /// From an error there to one in the image, in feature scales.
    weight: Matrix2<f64>,
}

impl Reprojection {
    fn new(intrinsic: &Intrinsic, observed: Vector2<f64>, scale: f64) -> Self {
        // Below this the undistortion folds back at the observation, and its inverse would
        // make the error arbitrarily large: it is left in undistorted pixels.
        const MIN_DETERMINANT: f64 = 1e-3;
        let scale = if scale > 1e-12 { scale } else { 1.0 };
        let mut weight = Matrix2::identity();
        let mut target = observed;
        if let Some(undistortion) = &intrinsic.undistortion {
            target = undistortion.undistort(observed);
            let derivative = undistortion.undistort_derivative(observed);
            if derivative.iter().all(|v| v.is_finite())
                && derivative.determinant() > MIN_DETERMINANT
                && let Some(inverse) = derivative.try_inverse()
            {
                weight = inverse;
            }
        }
        Self {
            projector: Projector::new(intrinsic),
            observed: target,
            weight: weight / scale,
        }
    }

    fn store(&self, pixel: Vector2<f64>, residuals: &mut [f64]) {
        residuals.copy_from_slice((self.weight * (pixel - self.observed)).as_slice());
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
        let scale = Vector2::new(intrinsics[0], intrinsics[1]);
        let principal = Vector2::new(intrinsics[2], intrinsics[3]);
        let turn = Vector3::new(pose[0], pose[1], pose[2]);
        let offset = Vector3::new(point[0] - pose[3], point[1] - pose[4], point[2] - pose[5]);
        let x = rotate(&turn, &offset);

        let Some([by_intrinsics, by_distortion, by_pose, by_position]) = jacobians else {
            let pixel = self.projector.project(scale, principal, distortion, x);
            self.store(pixel, residuals);
            return;
        };
        let seen = self
            .projector
            .differentiate(scale, principal, distortion, x);
        self.store(seen.pixel, residuals);
        let by_scale = self.weight * seen.by_scale;
        for i in 0..2 {
            for j in 0..2 {
                by_intrinsics[i * 4 + j] = by_scale[(i, j)];
                by_intrinsics[i * 4 + 2 + j] = self.weight[(i, j)];
            }
        }
        // Zero for a camera without distortion, whose block is a placeholder.
        let width = distortion.len();
        for (j, column) in seen.by_distortion.iter().take(width).enumerate() {
            let column = self.weight * column;
            by_distortion[j] = column.x;
            by_distortion[width + j] = column.y;
        }

        let by_x = self.weight * seen.by_point;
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
        for i in 0..2 {
            for j in 0..3 {
                by_pose[i * 6 + j] = by_rotation[(i, j)];
                by_pose[i * 6 + 3 + j] = -by_point[(i, j)];
                by_position[i * 3 + j] = by_point[(i, j)];
            }
        }
    }
}

/// The rotation of a pose's block.
fn turn_of(pose: &[f64]) -> Vector3<f64> {
    Vector3::new(pose[0], pose[1], pose[2])
}

/// The error, in feature scales, of where the second of two views that see the same from one
/// place sees what the first does. Its parameter blocks are the intrinsics and distortion of
/// the first, those of the second if it is another camera, and the poses, of which only the
/// rotations count: one if both views have the same.
struct Match {
    first: Projector,
    /// Where a camera without its `Undistortion` would have seen it.
    observed: Vector2<f64>,
    second: Reprojection,
    same_camera: bool,
    same_pose: bool,
}

impl CostFunction for Match {
    fn residual_size(&self) -> usize {
        2
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        // The second camera's blocks, and those of the poses.
        let camera = if self.same_camera { 0 } else { 2 };
        let poses = [camera + 2, camera + if self.same_pose { 2 } else { 3 }];
        let split = |own: &[f64]| (Vector2::new(own[0], own[1]), Vector2::new(own[2], own[3]));
        let (scale, offset) = split(parameters[0]);
        let (other_scale, other_offset) = split(parameters[camera]);
        let distortions = [parameters[1], parameters[camera + 1]];
        let turns = poses.map(|p| turn_of(parameters[p]));
        let to_world = rotation_exp(&turns[0]).transpose();
        let to_second = rotation_exp(&turns[1]);
        let project = &self.second.projector;

        let Some(jacobians) = jacobians else {
            let ray = self
                .first
                .lift(scale, offset, distortions[0], self.observed);
            let x = to_second * (to_world * ray);
            let pixel = project.project(other_scale, other_offset, distortions[1], x);
            self.second.store(pixel, residuals);
            return;
        };
        let lifted = self
            .first
            .differentiate_lift(scale, offset, distortions[0], self.observed);
        let in_world = to_world * lifted.ray;
        let x = to_second * in_world;
        let seen = project.differentiate(other_scale, other_offset, distortions[1], x);
        self.second.store(seen.pixel, residuals);

        let weight = &self.second.weight;
        let by_x = weight * seen.by_point;
        let by_ray = by_x * to_second * to_world;
        let mut add = |block: usize, column: usize, by: Vector2<f64>| {
            let width = parameters[block].len();
            jacobians[block][column] += by.x;
            jacobians[block][width + column] += by.y;
        };
        for i in 0..2 {
            add(0, i, by_ray * lifted.by_scale[i]);
            add(0, 2 + i, by_ray * lifted.by_offset[i]);
            add(camera, i, weight * seen.by_scale.column(i));
            add(camera, 2 + i, weight.column(i).into_owned());
        }
        // A camera without distortion has a placeholder, by which it is zero.
        for (i, by) in lifted.by_distortion.iter().enumerate() {
            if i < distortions[0].len() {
                add(1, i, by_ray * by);
            }
        }
        for (i, by) in seen.by_distortion.iter().enumerate() {
            if i < distortions[1].len() {
                add(camera + 1, i, weight * by);
            }
        }
        // Views that share a pose do not turn against each other.
        if !self.same_pose {
            let by_first = by_x * to_second * in_world.cross_matrix() * left_jacobian(&-turns[0]);
            let by_second = -by_x * x.cross_matrix() * left_jacobian(&turns[1]);
            for i in 0..3 {
                add(poses[0], i, by_first.column(i).into_owned());
                add(poses[1], i, by_second.column(i).into_owned());
            }
        }
    }
}

/// How far the rotation between two views, `[rotation vector, ...]` each, is from a given one:
/// the rotation vector of `R2 R1' M'`, times a weight.
pub(crate) struct RelativeRotation {
    pub second_from_first: Matrix3<f64>,
    pub weight: f64,
}

impl CostFunction for RelativeRotation {
    fn residual_size(&self) -> usize {
        3
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let turns = [turn_of(parameters[0]), turn_of(parameters[1])];
        let between = rotation_exp(&turns[1]) * rotation_exp(&turns[0]).transpose();
        let error = rotation_vector(&(between * self.second_from_first.transpose()));
        residuals.copy_from_slice((error * self.weight).as_slice());
        let Some(jacobians) = jacobians else {
            return;
        };
        let by_turn = inverse_left_jacobian(&error) * self.weight;
        let by = [
            -by_turn * between * left_jacobian(&turns[0]),
            by_turn * left_jacobian(&turns[1]),
        ];
        for (block, by) in by.iter().enumerate() {
            let width = parameters[block].len();
            for i in 0..3 {
                for j in 0..3 {
                    jacobians[block][i * width + j] = by[(i, j)];
                }
            }
        }
    }
}

/// How far a point is from its measured distance along the camera's axis.
struct Depth {
    measured: f64,
}

impl Depth {
    /// In the scene's units: 10 cm if those are meters, as upstream takes them to be.
    const DEVIATION: f64 = 0.1;
}

impl CostFunction for Depth {
    fn residual_size(&self) -> usize {
        1
    }

    /// By the pose, `[rotation vector, center]`, and the point.
    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let turn = turn_of(parameters[0]);
        let center = Vector3::new(parameters[0][3], parameters[0][4], parameters[0][5]);
        let point = Vector3::new(parameters[1][0], parameters[1][1], parameters[1][2]);
        let rotation = rotation_exp(&turn);
        let seen = rotation * (point - center);
        residuals[0] = (seen.z - self.measured) / Self::DEVIATION;
        let Some(jacobians) = jacobians else {
            return;
        };
        let by_turn = -seen.cross_matrix() * left_jacobian(&turn);
        for i in 0..3 {
            let by_point = rotation[(2, i)] / Self::DEVIATION;
            jacobians[0][i] = by_turn[(2, i)] / Self::DEVIATION;
            jacobians[0][3 + i] = -by_point;
            jacobians[1][i] = by_point;
        }
    }
}

/// A plane through a point of a mesh.
#[derive(Clone, Copy)]
struct Plane {
    point: Vector3<f64>,
    normal: Vector3<f64>,
}

/// Where a ray meets the mesh or, where it leaves it at an edge or a hole, the plane, so that one
/// such point does not spoil the whole step.
fn meet(
    mesh: &RayMesh,
    plane: &Plane,
    origin: &Vector3<f64>,
    direction: &Vector3<f64>,
) -> Option<Hit> {
    mesh.hit(origin, direction).or_else(|| {
        let slope = plane.normal.dot(direction);
        let along = plane.normal.dot(&(plane.point - origin)) / slope;
        (slope.abs() >= 1e-12 && along > 0.0).then(|| Hit {
            point: origin + direction * along,
            normal: plane.normal,
        })
    })
}

/// The reprojection error of a landmark that is where a ray from its reference view meets a
/// mesh. Its parameter blocks are the intrinsics, the distortion, the pose, that of the reference
/// view if it is another one, and the ray, as the point at depth 1 of the reference camera.
struct OnMesh<'a> {
    reprojection: Reprojection,
    mesh: &'a RayMesh,
    plane: Plane,
    same_pose: bool,
}

/// The direction in the world of a ray given in a camera's frame at depth 1.
fn ray_direction(pose: &[f64], ray: &[f64]) -> Vector3<f64> {
    rotation_exp(&turn_of(pose)).transpose() * Vector3::new(ray[0], ray[1], 1.0).normalize()
}

fn center_of(pose: &[f64]) -> Vector3<f64> {
    Vector3::new(pose[3], pose[4], pose[5])
}

impl CostFunction for OnMesh<'_> {
    fn residual_size(&self) -> usize {
        2
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let reference = if self.same_pose { 2 } else { 3 };
        let ray_block = reference + 1;
        let (pose, ray) = (parameters[reference], parameters[ray_block]);
        let (origin, direction) = (center_of(pose), ray_direction(pose, ray));
        let Some(hit) = meet(self.mesh, &self.plane, &origin, &direction) else {
            // The solver takes this for a step it must not make.
            residuals.fill(f64::NAN);
            return;
        };
        let seen = [
            parameters[0],
            parameters[1],
            parameters[2],
            hit.point.as_slice(),
        ];
        let Some(jacobians) = jacobians else {
            self.reprojection.evaluate(&seen, residuals, None);
            return;
        };
        let mut by_point = [0.0; 6];
        {
            let [by_intrinsics, by_distortion, by_pose, ..] = &mut *jacobians else {
                return;
            };
            let blocks = &mut [
                &mut **by_intrinsics,
                &mut **by_distortion,
                &mut **by_pose,
                &mut by_point[..],
            ];
            self.reprojection.evaluate(&seen, residuals, Some(blocks));
        }
        let by_point = Matrix2x3::from_row_slice(&by_point);

        // Near the point the mesh is taken for a plane: moving the ray's origin or its end moves
        // the point along the plane only.
        let slope = hit.normal.dot(&direction);
        let along = (hit.point - origin).dot(&direction);
        let on_plane = Matrix3::identity() - direction * hit.normal.transpose() / slope;
        let by_origin = by_point * on_plane;
        let by_direction = by_origin * along;
        let turn = turn_of(pose);
        let by_turn = by_direction * direction.cross_matrix() * left_jacobian(&-turn);
        let to_world = rotation_exp(&turn).transpose();
        let end = Vector3::new(ray[0], ray[1], 1.0);
        let unit = end.normalize();
        let by_end =
            by_direction * to_world * (Matrix3::identity() - unit * unit.transpose()) / end.norm();
        for i in 0..2 {
            for j in 0..3 {
                jacobians[reference][i * 6 + j] += by_turn[(i, j)];
                jacobians[reference][i * 6 + 3 + j] += by_origin[(i, j)];
            }
            for j in 0..2 {
                jacobians[ray_block][i * 2 + j] = by_end[(i, j)];
            }
        }
    }
}

/// How much farther from where it was marked in an image a surveyed point is than it was in the
/// survey, and a tenth. Its parameter blocks are the intrinsics, the distortion and the pose.
struct Survey {
    reprojection: Reprojection,
    position: Vector3<f64>,
    allowed: Vector2<f64>,
}

impl Survey {
    fn new(intrinsic: &Intrinsic, point: &SurveyPoint) -> Self {
        Self {
            reprojection: Reprojection::new(intrinsic, point.observed, 1.0),
            position: point.position,
            allowed: point.residual.abs() * 1.1,
        }
    }
}

impl CostFunction for Survey {
    fn residual_size(&self) -> usize {
        2
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let position = self.position.as_slice();
        let seen = [parameters[0], parameters[1], parameters[2], position];
        // Keeps the root from having no derivative at 0.
        let size = |error: f64| (error * error + 1e-10).sqrt();
        let beyond = |i: usize, error: f64| (size(error) - self.allowed[i]).max(0.0);
        let Some(jacobians) = jacobians else {
            self.reprojection.evaluate(&seen, residuals, None);
            for (i, r) in residuals.iter_mut().enumerate() {
                *r = beyond(i, *r);
            }
            return;
        };
        {
            let mut by_position = [0.0; 6];
            let mut blocks: Vec<&mut [f64]> = jacobians.iter_mut().map(|j| &mut **j).collect();
            blocks.push(&mut by_position);
            self.reprojection
                .evaluate(&seen, residuals, Some(&mut blocks));
        }
        for (i, r) in residuals.iter_mut().enumerate() {
            let error = *r;
            *r = beyond(i, error);
            let by = if *r > 0.0 { error / size(error) } else { 0.0 };
            for block in jacobians.iter_mut() {
                let width = block.len() / 2;
                block[i * width..(i + 1) * width]
                    .iter_mut()
                    .for_each(|v| *v *= by);
            }
        }
    }
}

enum Cost<'a> {
    Reprojection(Reprojection),
    OnMesh(Box<OnMesh<'a>>),
    Survey(Box<Survey>),
    Depth(Depth),
    Match(Box<Match>),
    Rotation(Box<RelativeRotation>),
    Smoothness(Box<Smoothness>),
}

impl CostFunction for Cost<'_> {
    fn residual_size(&self) -> usize {
        match self {
            Self::Reprojection(cost) => cost.residual_size(),
            Self::OnMesh(cost) => cost.residual_size(),
            Self::Survey(cost) => cost.residual_size(),
            Self::Depth(cost) => cost.residual_size(),
            Self::Match(cost) => cost.residual_size(),
            Self::Rotation(cost) => cost.residual_size(),
            Self::Smoothness(cost) => cost.residual_size(),
        }
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        match self {
            Self::Reprojection(cost) => cost.evaluate(parameters, residuals, jacobians),
            Self::OnMesh(cost) => cost.evaluate(parameters, residuals, jacobians),
            Self::Survey(cost) => cost.evaluate(parameters, residuals, jacobians),
            Self::Depth(cost) => cost.evaluate(parameters, residuals, jacobians),
            Self::Match(cost) => cost.evaluate(parameters, residuals, jacobians),
            Self::Rotation(cost) => cost.evaluate(parameters, residuals, jacobians),
            Self::Smoothness(cost) => cost.evaluate(parameters, residuals, jacobians),
        }
    }
}

/// The residual of one observation of a point given in the camera's frame, and its derivatives
/// by the intrinsics, the distortion (a zero column for a camera without) and the point, row
/// after row. For `baseline/compare_derivatives.py`.
pub fn observation_derivatives(
    intrinsic: &Intrinsic,
    observed: Vector2<f64>,
    scale: f64,
    point: Vector3<f64>,
) -> (Vector2<f64>, [Vec<f64>; 3]) {
    let cost = Reprojection::new(intrinsic, observed, scale);
    let (own, distortion) = camera_values(intrinsic);
    let mut residual = [0.0; 2];
    let mut found = [
        vec![0.0; 8],
        vec![0.0; 2 * distortion.len()],
        vec![0.0; 12],
        vec![0.0; 6],
    ];
    let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
    cost.evaluate(
        &[&own, &distortion, &[0.0; 6], point.as_slice()],
        &mut residual,
        Some(&mut jacobians),
    );
    let [by_own, by_distortion, _, by_point] = found;
    (Vector2::from(residual), [by_own, by_distortion, by_point])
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

/// A landmark held on a mesh: the pose of its reference view, and the plane at the landmark.
struct Held {
    reference: IndexT,
    plane: Plane,
}

struct Bundle<'a> {
    problem: Problem<Cost<'a>>,
    poses: BTreeMap<IndexT, Part>,
    /// Intrinsics and distortion.
    intrinsics: BTreeMap<IndexT, (Part, Part)>,
    landmarks: BTreeMap<IndexT, Part>,
    held: BTreeMap<IndexT, Held>,
}

/// The landmarks held on the mesh that are not left out.
fn held_on(
    data: &SfmData,
    states: &States,
    mesh: &RayMesh,
) -> Result<BTreeMap<IndexT, Held>, Error> {
    let landmarks: Vec<_> = (data.landmarks.iter())
        .filter(|&(&id, _)| state(&states.landmarks, id) != State::Ignored)
        .filter_map(|(&id, landmark)| Some((id, landmark, landmark.reference_view?)))
        .collect();
    landmarks
        .into_par_iter()
        .map(|(id, landmark, view)| {
            let reference = data.views.get(&view).and_then(|v| v.pose);
            let (reference, camera) = reference
                .and_then(|pose| Some((pose, data.poses.get(&pose)?)))
                .ok_or(Error::IncompleteView(view))?;
            let center = &camera.pose.center;
            let direction = (landmark.position - center).normalize();
            let plane = match mesh.hit(center, &direction) {
                Some(Hit { point, normal }) => Plane { point, normal },
                // It is not on the mesh any more: the plane faces the camera.
                None => Plane {
                    point: landmark.position,
                    normal: -direction,
                },
            };
            Ok((id, Held { reference, plane }))
        })
        .collect()
}

/// The problem of the scene, with everything free that is neither locked nor held by
/// `states`.
fn build<'a>(
    data: &SfmData,
    options: &BundleOptions,
    states: &States,
    mesh: Option<&'a RayMesh>,
) -> Result<Bundle<'a>, Error> {
    if !data.constraint_points.is_empty() {
        return Err(Error::Unsupported("constraints of points"));
    }
    let mut problem = Problem::default();

    let mut poses = BTreeMap::new();
    for (&id, camera) in &data.poses {
        let state = state(&states.poses, id);
        if state == State::Ignored {
            continue;
        }
        let block = problem.add_block(&pose_values(&camera.pose));
        let refined = !camera.locked
            && state == State::Refined
            && (options.refine_rotation || options.refine_center);
        if refined {
            let frame = PoseFrame {
                rotation_locked: !options.refine_rotation,
                center_locked: !options.refine_center,
            };
            problem.set_manifold(block, Box::new(frame));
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
        let block = problem.add_block(&camera_values(intrinsic).0);
        let refined = !intrinsic.locked && state == State::Refined && options.refines_intrinsics();
        if refined {
            let (width, height) = (f64::from(intrinsic.width), f64::from(intrinsic.height));
            let mut ratio = 1.0;
            let mut ratio_locked = true;
            let focal_locked = intrinsic.scale_locked || !options.refine_focal;
            if !focal_locked {
                let prior = intrinsic.initial_scale;
                if options.focal_prior && prior.x > 0.0 && prior.y > 0.0 {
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
                    focal_locked,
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
            && options.refine_distortion
            && intrinsic.distortion.as_ref().is_some_and(|distortion| {
                !distortion.locked
                    && intrinsic.distortion_initialization_mode != InitMode::Calibrated
            });
        if !refined {
            problem.set_constant(block);
        }
        intrinsics.insert(id, (own, Part { block, refined }));
    }

    let loss = Loss::new(Robust::Huber(options.huber));
    let held = match mesh {
        Some(mesh) => held_on(data, states, mesh)?,
        None => BTreeMap::new(),
    };
    let mut landmarks = BTreeMap::new();
    for (&id, landmark) in &data.landmarks {
        let state = state(&states.landmarks, id);
        if state == State::Ignored {
            continue;
        }
        let on_mesh = held.get(&id).zip(mesh);
        if on_mesh.is_none() && landmark.reference_view.is_some() {
            return Err(Error::Unsupported("landmarks held in a view's frame"));
        }
        let x = &landmark.position;
        let point = match on_mesh {
            Some((held, _)) => {
                let ray = data.poses[&held.reference].pose.to_camera(*x);
                problem.add_block(&[ray.x / ray.z, ray.y / ray.z])
            }
            None => problem.add_block(&[x.x, x.y, x.z]),
        };
        problem.set_eliminated(point);
        let refined = options.refine_structure && !landmark.locked && state == State::Refined;
        if !refined {
            problem.set_constant(point);
        }
        for (&view_id, observation) in &landmark.observations {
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
            if let Some((held, mesh)) = on_mesh {
                let reference = poses
                    .get(&held.reference)
                    .ok_or(Error::Unsupported("a landmark whose reference is left out"))?;
                let cost = OnMesh {
                    reprojection: cost,
                    mesh,
                    plane: held.plane,
                    same_pose: reference.block == pose.block,
                };
                let mut blocks = vec![own.block, distortion.block, pose.block];
                if !cost.same_pose {
                    blocks.push(reference.block);
                }
                blocks.push(point);
                problem.add_residual(Cost::OnMesh(Box::new(cost)), loss, &blocks);
                // The mesh says how far it is. (Upstream adds the depth too, for a point that
                // this is not.)
                continue;
            }
            let blocks = [own.block, distortion.block, pose.block, point];
            problem.add_residual(Cost::Reprojection(cost), loss, &blocks);
            if observation.depth > 0.0 {
                let cost = Depth {
                    measured: observation.depth,
                };
                problem.add_residual(Cost::Depth(cost), Loss::SQUARED, &[pose.block, point]);
            }
        }
        landmarks.insert(
            id,
            Part {
                block: point,
                refined,
            },
        );
    }

    let view_of = |id: IndexT| {
        let view = data.views.get(&id).ok_or(Error::IncompleteView(id))?;
        if view.is_pose_independent() {
            Ok(view)
        } else {
            Err(Error::Unsupported("rigs"))
        }
    };
    let pose_of = |view: &View| view.pose.and_then(|id| poses.get(&id)).map(|p| p.block);
    for constraint in &data.constraints_2d {
        let views = [
            view_of(constraint.first_view)?,
            view_of(constraint.second_view)?,
        ];
        let (Some(first), Some(second)) = (pose_of(views[0]), pose_of(views[1])) else {
            continue;
        };
        let camera = |view: &View| {
            let id = view.intrinsic.ok_or(Error::IncompleteView(view.id))?;
            let (own, distortion) = intrinsics.get(&id).ok_or(Error::IncompleteView(view.id))?;
            Ok::<_, Error>((&data.intrinsics[&id], [own.block, distortion.block]))
        };
        let (from, from_blocks) = camera(views[0])?;
        let (to, to_blocks) = camera(views[1])?;
        let cost = Match {
            first: Projector::new(from),
            observed: match &from.undistortion {
                Some(undistortion) => undistortion.undistort(constraint.first.position),
                None => constraint.first.position,
            },
            second: Reprojection::new(to, constraint.second.position, constraint.second.scale),
            same_camera: from_blocks == to_blocks,
            same_pose: first == second,
        };
        let mut blocks = from_blocks.to_vec();
        if !cost.same_camera {
            blocks.extend(to_blocks);
        }
        blocks.push(first);
        if !cost.same_pose {
            blocks.push(second);
        }
        problem.add_residual(Cost::Match(Box::new(cost)), loss, &blocks);
    }
    for (view, points) in &data.survey_points {
        let Some(view) = data.views.get(view) else {
            continue;
        };
        let intrinsic = view
            .intrinsic
            .and_then(|id| data.intrinsics.get_key_value(&id));
        let (Some(pose), Some((id, intrinsic))) = (pose_of(view), intrinsic) else {
            continue;
        };
        let Some((own, distortion)) = intrinsics.get(id) else {
            continue;
        };
        for point in points {
            let cost = Survey::new(intrinsic, point);
            let blocks = [own.block, distortion.block, pose];
            problem.add_residual(Cost::Survey(Box::new(cost)), Loss::SQUARED, &blocks);
        }
    }
    for prior in &data.rotation_priors {
        let ends = [
            pose_of(view_of(prior.first)?),
            pose_of(view_of(prior.second)?),
        ];
        // Between views that share a pose there is nothing to hold.
        let [Some(first), Some(second)] = ends else {
            continue;
        };
        if first != second {
            let cost = RelativeRotation {
                second_from_first: prior.second_from_first,
                // In degrees.
                weight: 180.0 / std::f64::consts::PI,
            };
            let blocks = [first, second];
            problem.add_residual(Cost::Rotation(Box::new(cost)), Loss::SQUARED, &blocks);
        }
    }

    if let Some(weights) = &options.smoothness {
        add_smoothness(data, weights, &poses, &mut problem);
    }

    Ok(Bundle {
        problem,
        poses,
        intrinsics,
        landmarks,
        held,
    })
}

/// Adds what holds the camera of each video to a smooth path, from its first frame with a pose
/// to its last.
fn add_smoothness(
    data: &SfmData,
    weights: &Weights,
    poses: &BTreeMap<IndexT, Part>,
    problem: &mut Problem<Cost<'_>>,
) {
    for sequence in smoothness::sequences(data) {
        let found: Vec<Option<IndexT>> = (sequence.views.iter())
            .map(|id| {
                let view = &data.views[id];
                view.pose
                    .filter(|pose| view.is_pose_independent() && poses.contains_key(pose))
            })
            .collect();
        let first = found.iter().position(Option::is_some);
        let last = found.iter().rposition(Option::is_some);
        let (Some(first), Some(last)) = (first, last) else {
            continue;
        };
        let path: Option<Vec<IndexT>> = found[first..=last].iter().copied().collect();
        let distinct = path.filter(|path| path.windows(2).all(|w| w[0] != w[1]));
        let Some(path) = distinct else {
            tracing::warn!("frames of a video have no pose of their own: its path is not smoothed");
            continue;
        };
        let (mut positions, orientations) = weights.scaled(sequence.focal);
        // A camera that only turns has no path.
        let center = |id: &IndexT| data.poses[id].pose.center;
        if path.windows(2).all(|w| center(&w[0]) == center(&w[1])) {
            positions = [0.0; 3];
        }
        let blocks: Vec<BlockId> = path.iter().map(|id| poses[id].block).collect();
        let mut add = |blocks: &[BlockId]| {
            let cost = Smoothness {
                positions,
                orientations,
                count: blocks.len(),
            };
            problem.add_residual(Cost::Smoothness(Box::new(cost)), Loss::SQUARED, blocks);
        };
        // The first frames have fewer before them.
        if blocks.len() >= 4 {
            add(&blocks[..2]);
            add(&blocks[..3]);
            blocks.windows(4).for_each(add);
        }
    }
}

/// What to refine, and how. The defaults are what upstream's `sfmExpanding` sets.
#[derive(Clone, Copy, Debug)]
pub struct BundleOptions {
    pub max_iterations: usize,
    pub huber: f64,
    pub refine_rotation: bool,
    pub refine_center: bool,
    pub refine_focal: bool,
    pub refine_distortion: bool,
    /// Whether the focal length keeps near its initial value, where that is known.
    pub focal_prior: bool,
    /// The principal point is refined for a camera with at least this many views; 0: never.
    pub min_views_for_center: usize,
    /// Whether the points move.
    pub refine_structure: bool,
    /// How much a smooth path of a video's camera counts, if at all.
    pub smoothness: Option<Weights>,
}

impl Default for BundleOptions {
    fn default() -> Self {
        Self {
            max_iterations: 50,
            huber: 16.0,
            refine_rotation: true,
            refine_center: true,
            refine_focal: true,
            refine_distortion: true,
            focal_prior: true,
            min_views_for_center: 3,
            refine_structure: true,
            smoothness: None,
        }
    }
}

impl BundleOptions {
    fn refines_intrinsics(&self) -> bool {
        self.refine_focal || self.refine_distortion || self.min_views_for_center > 0
    }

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
    Ok(build(data, options, &States::default(), None)?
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
    adjust_on(None, data, options, states)
}

/// As [`adjust`], with the landmarks that have a reference view held on the mesh: they are where
/// the ray from that view meets it, so that only the ray is refined.
pub fn adjust_on(
    mesh: Option<&RayMesh>,
    data: &mut SfmData,
    options: &BundleOptions,
    states: &States,
) -> Result<Summary, Error> {
    let mut bundle = build(data, options, states, mesh)?;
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
    if let Some(mesh) = mesh {
        let found: Vec<_> = (bundle.held.par_iter())
            .filter_map(|(id, held)| {
                let (ray, pose) = (bundle.landmarks[id], bundle.poses[&held.reference]);
                if !ray.refined && !pose.refined {
                    return None;
                }
                let pose = problem.values(pose.block);
                let direction = ray_direction(pose, problem.values(ray.block));
                let hit = meet(mesh, &held.plane, &center_of(pose), &direction)?;
                Some((*id, hit.point))
            })
            .collect();
        for (id, position) in found {
            if let Some(landmark) = data.landmarks.get_mut(&id) {
                landmark.position = position;
            }
        }
    }
    let free = |id: &IndexT| !bundle.held.contains_key(id);
    let refined = |(id, part): &(&IndexT, &Part)| part.refined && free(id);
    for (id, part) in bundle.landmarks.iter().filter(refined) {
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
    let mut problem = Problem::default();
    let (scale_and_offset, distortion) = camera_values(intrinsic);
    let own = problem.add_block(&scale_and_offset);
    let distortion = problem.add_block(&distortion);
    problem.set_constant(own);
    problem.set_constant(distortion);
    let moved = problem.add_block(&pose_values(pose));
    let frame = PoseFrame {
        rotation_locked: false,
        center_locked: false,
    };
    problem.set_manifold(moved, Box::new(frame));
    let loss = Loss::new(Robust::Huber(options.huber));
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
pub(crate) mod tests {
    use av_camera::{CameraModel, DistortionKind, UndistortionKind};
    use av_features::DescriberType;
    use av_mesh::Mesh;
    use av_sfmdata::{CameraPose, ImageInfo, Landmark, Observation, View};

    use super::*;

    /// The derivative of `f` at `x` by central differences, a row for each of its values.
    fn numeric(x: &[f64], rows: usize, f: impl Fn(&[f64], &mut [f64])) -> Vec<f64> {
        numeric_by(1e-6, x, rows, f)
    }

    fn numeric_by(step: f64, x: &[f64], rows: usize, f: impl Fn(&[f64], &mut [f64])) -> Vec<f64> {
        let mut out = vec![0.0; rows * x.len()];
        for k in 0..x.len() {
            let h = step * x[k].abs().max(1.0);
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

    #[test]
    fn a_depth_has_the_derivatives_of_its_residual() {
        let cost = Depth { measured: 4.0 };
        let (pose, point) = ([0.3, -0.2, 0.5, 0.4, -0.1, 0.2], [0.5, 0.7, 5.0]);
        let (mut by_pose, mut by_point) = ([0.0; 6], [0.0; 3]);
        let mut residual = [0.0];
        cost.evaluate(
            &[&pose, &point],
            &mut residual,
            Some(&mut [&mut by_pose, &mut by_point]),
        );
        let seen = pose_from(&pose).to_camera(Vector3::from(point));
        assert!((residual[0] - 10.0 * (seen.z - 4.0)).abs() < 1e-12);
        let expected = numeric(&pose, 1, |x, out| cost.evaluate(&[x, &point], out, None));
        close(&by_pose, &expected, "pose");
        let expected = numeric(&point, 1, |x, out| cost.evaluate(&[&pose, x], out, None));
        close(&by_point, &expected, "point");
    }

    fn close(a: &[f64], b: &[f64], what: &str) {
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            assert!(
                (a - b).abs() < 1e-5 * a.abs().max(1.0),
                "{what}, {i}: {a} and {b}"
            );
        }
    }

    /// A camera of every model with every distortion and undistortion it can have.
    pub(crate) fn cameras() -> Vec<Intrinsic> {
        use CameraModel::{Equidistant, Equirectangular, Pinhole};
        use DistortionKind::{Brown, Fisheye, Fisheye1, RadialK1, RadialK3, RadialK3Pt};
        use UndistortionKind::{Anamorphic4, Anamorphic4Fisheye, ClassicLd, Radial4};
        let distortions = [
            (None, vec![]),
            (Some(RadialK1), vec![-0.1]),
            (Some(RadialK3), vec![-0.1, 0.02, -0.003]),
            (Some(RadialK3Pt), vec![-0.1, 0.02, -0.003]),
            (Some(Brown), vec![-0.1, 0.02, -0.003, 0.001, -0.002]),
            (Some(Fisheye), vec![0.02, -0.01, 0.003, -0.001]),
            (Some(Fisheye1), vec![0.8]),
        ];
        let undistortions = [
            (None, vec![]),
            (Some(UndistortionKind::RadialK3), vec![-0.1, 0.02, -0.003]),
            (
                Some(Anamorphic4),
                vec![
                    0.03, -0.02, 0.01, 0.015, -0.008, 0.006, 0.004, -0.003, 0.002, 0.001, 0.2,
                    1.02, 0.98,
                ],
            ),
            (Some(ClassicLd), vec![0.05, 1.1, 0.01, -0.02, 0.004]),
            (
                Some(Radial4),
                vec![0.05, 0.004, -0.003, -0.01, 0.002, 0.001, 0.3, 0.02],
            ),
            (
                Some(Anamorphic4Fisheye),
                vec![
                    0.03, -0.02, 0.01, 0.015, -0.008, 0.006, 0.004, -0.003, 0.002, 0.001, 0.2,
                    1.02, 0.98, 1.5,
                ],
            ),
        ];
        let mut cameras = Vec::new();
        for model in [Pinhole, Equidistant, Equirectangular] {
            for (distortion, params) in &distortions {
                for (undistortion, terms) in &undistortions {
                    let mut camera = Intrinsic::new(model, *distortion, *undistortion, 4000, 3000);
                    if (camera.distortion.is_none() && distortion.is_some())
                        || (camera.undistortion.is_none() && undistortion.is_some())
                    {
                        continue;
                    }
                    let focal = if model == Equirectangular {
                        640.0
                    } else {
                        2300.0
                    };
                    camera.scale = Vector2::new(focal, focal);
                    camera.offset = Vector2::new(-12.0, 4.0);
                    if let Some(d) = &mut camera.distortion {
                        d.params.clone_from(params);
                    }
                    if let Some(u) = &mut camera.undistortion {
                        u.params.clone_from(terms);
                    }
                    cameras.push(camera);
                }
            }
        }
        assert_eq!(cameras.len(), 7 * 6 + 7 + 1);
        cameras
    }

    pub(crate) fn name(camera: &Intrinsic) -> String {
        format!(
            "{:?} {:?} {:?}",
            camera.model(),
            camera.distortion.as_ref().map(|d| d.kind),
            camera.undistortion.as_ref().map(|u| u.kind)
        )
    }

    #[test]
    fn the_reprojection_derivatives_are_those_of_its_residual() {
        for camera in cameras() {
            let cost = Reprojection::new(&camera, Vector2::new(2300.0, 1700.0), 3.0);
            let (own, distortion) = camera_values(&camera);
            let parameters: [&[f64]; 4] = [
                &own,
                &distortion,
                &[0.3, -0.7, 0.2, 0.1, -0.4, 0.3],
                &[0.6, -0.2, 2.5],
            ];
            let mut found: Vec<Vec<f64>> =
                parameters.iter().map(|p| vec![0.0; 2 * p.len()]).collect();
            let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
            cost.evaluate(&parameters, &mut [0.0; 2], Some(&mut jacobians));
            for block in 0..4 {
                let expected = numeric(parameters[block], 2, |x, out| {
                    let mut moved = parameters;
                    moved[block] = x;
                    cost.evaluate(&moved, out, None);
                });
                close(&expected, &found[block], &name(&camera));
            }
        }
    }

    /// A tilted wall in front of the cameras of [`scene`].
    fn wall() -> RayMesh {
        let corners = [[-50.0, -50.0], [50.0, -50.0], [50.0, 50.0], [-50.0, 50.0]];
        RayMesh::new(Mesh {
            points: corners
                .map(|[x, y]| Vector3::new(x, y, 6.0 + 0.2 * x - 0.1 * y))
                .to_vec(),
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        })
    }

    #[test]
    fn the_derivatives_on_a_mesh_are_those_of_its_residual() {
        let empty = RayMesh::new(Mesh {
            points: Vec::new(),
            triangles: Vec::new(),
        });
        // Without a triangle to hit, the plane stands in.
        for (mesh, same_pose) in [(wall(), false), (wall(), true), (empty, false)] {
            for camera in cameras() {
                let cost = OnMesh {
                    reprojection: Reprojection::new(&camera, Vector2::new(2300.0, 1700.0), 3.0),
                    mesh: &mesh,
                    plane: Plane {
                        point: Vector3::new(0.0, 0.0, 5.0),
                        normal: Vector3::new(0.3, 0.1, -1.0).normalize(),
                    },
                    same_pose,
                };
                let (own, distortion) = camera_values(&camera);
                let mut parameters: Vec<&[f64]> = vec![&own, &distortion];
                parameters.push(&[0.1, -0.2, 0.2, 0.1, -0.4, 0.3]);
                if !same_pose {
                    parameters.push(&[-0.1, 0.15, -0.3, -0.5, 0.2, 0.1]);
                }
                parameters.push(&[0.12, -0.07]);
                let mut found: Vec<Vec<f64>> =
                    parameters.iter().map(|p| vec![0.0; 2 * p.len()]).collect();
                let mut jacobians: Vec<&mut [f64]> =
                    found.iter_mut().map(Vec::as_mut_slice).collect();
                cost.evaluate(&parameters, &mut [0.0; 2], Some(&mut jacobians));
                for block in 0..parameters.len() {
                    let expected = numeric(parameters[block], 2, |x, out| {
                        let mut moved = parameters.clone();
                        moved[block] = x;
                        cost.evaluate(&moved, out, None);
                    });
                    let what = format!("{}, block {block}", name(&camera));
                    close(&expected, &found[block], &what);
                }
            }
        }
    }

    #[test]
    fn the_survey_derivatives_are_those_of_its_residual() {
        let camera = &cameras()[12];
        let (own, distortion) = camera_values(camera);
        let pose = [0.1, -0.2, 0.2, 0.1, -0.4, 0.3];
        let parameters: [&[f64]; 3] = [&own, &distortion, &pose];
        let position = Vector3::new(0.6, -0.2, 4.0);
        let seen = camera.project(pose_from(&pose).to_camera(position));
        let point = SurveyPoint {
            position,
            // Farther off than the survey was by x, nearer by y.
            observed: seen + Vector2::new(30.0, -5.0),
            residual: Vector2::new(-10.0, 10.0),
        };
        let cost = Survey::new(camera, &point);
        let mut found: Vec<Vec<f64>> = parameters.iter().map(|p| vec![0.0; 2 * p.len()]).collect();
        let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
        let mut residuals = [0.0; 2];
        cost.evaluate(&parameters, &mut residuals, Some(&mut jacobians));
        assert!((residuals[0] - 19.0).abs() < 1e-6 && residuals[1] == 0.0);
        for block in 0..3 {
            let expected = numeric(parameters[block], 2, |x, out| {
                let mut moved = parameters;
                moved[block] = x;
                cost.evaluate(&moved, out, None);
            });
            close(&expected, &found[block], "survey");
        }
    }

    #[test]
    fn the_match_derivatives_are_those_of_its_residual() {
        let all = cameras();
        for (k, camera) in all.iter().enumerate() {
            let next = &all[(k + 1) % all.len()];
            for (other, same_pose) in [(camera, false), (next, false), (next, true)] {
                let same_camera = std::ptr::eq(camera, other);
                let observed = Vector2::new(2300.0, 1700.0);
                let cost = Match {
                    first: Projector::new(camera),
                    observed: match &camera.undistortion {
                        Some(undistortion) => undistortion.undistort(observed),
                        None => observed,
                    },
                    second: Reprojection::new(other, Vector2::new(2100.0, 1400.0), 3.0),
                    same_camera,
                    same_pose,
                };
                let (own, distortion) = camera_values(camera);
                let (other_own, other_distortion) = camera_values(other);
                let mut parameters: Vec<&[f64]> = vec![&own, &distortion];
                if !same_camera {
                    parameters.extend([&other_own[..], &other_distortion]);
                }
                parameters.push(&[0.3, -0.7, 0.2, 0.1, -0.4, 0.3]);
                if !same_pose {
                    parameters.push(&[0.25, -0.6, 0.3, 5.0, 6.0, 7.0]);
                }
                let mut found: Vec<Vec<f64>> =
                    parameters.iter().map(|p| vec![0.0; 2 * p.len()]).collect();
                let mut jacobians: Vec<&mut [f64]> =
                    found.iter_mut().map(Vec::as_mut_slice).collect();
                cost.evaluate(&parameters, &mut [0.0; 2], Some(&mut jacobians));
                for block in 0..parameters.len() {
                    // Distortions are taken off to some 1e-8 only, so by wide steps.
                    let expected = numeric_by(1e-3, parameters[block], 2, |x, out| {
                        let mut moved = parameters.clone();
                        moved[block] = x;
                        cost.evaluate(&moved, out, None);
                    });
                    let what = format!("{} to {}, block {block}", name(camera), name(other));
                    for (a, b) in expected.iter().zip(&found[block]) {
                        assert!(
                            (a - b).abs() < 5e-3 * a.abs().max(4.0),
                            "{what}: {a} and {b}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_rotation_derivatives_are_those_of_its_residual() {
        let cost = RelativeRotation {
            second_from_first: rotation_exp(&Vector3::new(0.3, 0.2, -0.1)),
            weight: 57.0,
        };
        for parameters in [
            [&[0.3, -0.7, 0.2][..], &[-0.2, 0.4, 1.3]],
            [&[0.3, -0.7, 0.2, 0.0, 0.0, 0.0], &[0.0; 6]],
        ] {
            let mut found: Vec<Vec<f64>> =
                parameters.iter().map(|p| vec![0.0; 3 * p.len()]).collect();
            let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
            cost.evaluate(&parameters, &mut [0.0; 3], Some(&mut jacobians));
            for block in 0..2 {
                let expected = numeric(parameters[block], 3, |x, out| {
                    let mut moved = parameters;
                    moved[block] = x;
                    cost.evaluate(&moved, out, None);
                });
                close(&expected, &found[block], "rotation");
            }
        }
    }

    /// Cameras around points, which a wide camera has on all sides.
    pub(crate) fn scene(camera: &Intrinsic) -> SfmData {
        let wide = camera.model() == CameraModel::Equirectangular;
        let mut data = SfmData::default();
        data.intrinsics.insert(1, camera.clone());
        for i in 0..8u32 {
            let t = f64::from(i);
            let center = if wide {
                Vector3::new((1.7 * t).sin(), 0.4 * (2.3 * t).cos(), (0.9 * t).cos())
            } else {
                Vector3::new(0.5 * t - 1.75, (1.3 * t).sin(), -0.3 * (0.8 * t).cos())
            };
            let turn = Vector3::new(0.05 * t.sin(), -center.x * 0.12, 0.1 * t.cos());
            let pose = Pose {
                rotation: rotation_exp(&turn),
                center,
            };
            data.poses.insert(
                i,
                CameraPose {
                    pose,
                    locked: false,
                    rotation_only: false,
                    removable: true,
                    uncertainty: [0.0; 6],
                },
            );
            data.views.insert(
                i,
                View {
                    id: i,
                    intrinsic: Some(1),
                    pose: Some(i),
                    rig: None,
                    frame: None,
                    image_group: None,
                    resection: None,
                    independent_pose: true,
                    image: ImageInfo::default(),
                    ancestors: Vec::new(),
                },
            );
        }
        for k in 0..150u32 {
            let t = f64::from(k);
            let position = if wide {
                let (a, b) = (2.4 * t, 0.9 * (1.1 * t).sin());
                Vector3::new(a.cos() * b.cos(), b.sin(), a.sin() * b.cos()) * (5.0 + t.sin())
            } else {
                Vector3::new(
                    3.0 * (0.7 * t).sin(),
                    2.0 * (1.9 * t).cos(),
                    7.0 + 1.5 * (0.4 * t).sin(),
                )
            };
            let mut landmark = Landmark {
                describer: DescriberType::Sift,
                parallax_robust: false,
                locked: false,
                reference_view: None,
                color: [0; 3],
                position,
                observations: BTreeMap::new(),
            };
            for i in 0..8u32 {
                let seen = camera.project(data.poses[&i].pose.to_camera(position));
                let inside = seen.x > 50.0 && seen.x < 3950.0 && seen.y > 50.0 && seen.y < 2950.0;
                if inside {
                    let observation = Observation {
                        position: seen,
                        scale: 1.0,
                        ..Observation::default()
                    };
                    landmark.observations.insert(i, observation);
                }
            }
            if landmark.observations.len() > 2 {
                data.landmarks.insert(k, landmark);
            }
        }
        assert!(
            data.landmarks.len() > 100,
            "{}: {}",
            name(camera),
            data.landmarks.len()
        );
        data
    }

    #[test]
    fn a_disturbed_scene_is_put_right_with_every_camera() {
        cameras().into_par_iter().for_each(|camera| {
            let mut data = scene(&camera);
            for (i, pose) in data.poses.iter_mut() {
                let t = f64::from(*i);
                pose.pose.center += Vector3::new(t.sin(), (2.0 * t).cos(), (3.0 * t).sin()) * 0.01;
                pose.pose.rotation *=
                    rotation_exp(&(Vector3::new(t.cos(), t.sin(), -t.cos()) * 0.003));
            }
            for (k, landmark) in data.landmarks.iter_mut() {
                let t = f64::from(*k);
                landmark.position += Vector3::new((5.0 * t).sin(), (3.0 * t).cos(), t.sin()) * 0.01;
            }
            let intrinsic = data.intrinsics.get_mut(&1).unwrap();
            // A 360 degree camera's image size says what its scale is.
            if camera.model() == CameraModel::Equirectangular {
                intrinsic.locked = true;
            } else {
                intrinsic.scale *= 1.01;
                intrinsic.offset += Vector2::new(5.0, -3.0);
            }
            if let Some(d) = &mut intrinsic.distortion {
                d.params.iter_mut().for_each(|k| *k *= 0.9);
            }
            let options = BundleOptions {
                max_iterations: 200,
                ..BundleOptions::default()
            };
            let summary = adjust(&mut data, &options, &States::default()).unwrap();
            let error = (2.0 * summary.final_cost / summary.residuals as f64).sqrt();
            assert!(
                summary.initial_cost > 1e3 && error < 1e-2,
                "{}: from {} to {} pixels",
                name(&camera),
                summary.initial_cost,
                error
            );
        });
    }

    #[test]
    fn a_pose_step_has_the_derivative_it_says() {
        for turn in [[0.0, 0.0, 0.0], [0.4, -1.3, 2.1]] {
            let x = [turn[0], turn[1], turn[2], 1.0, -2.0, 0.5];
            for (rotation_locked, center_locked) in [(false, false), (false, true), (true, false)] {
                let frame = PoseFrame {
                    rotation_locked,
                    center_locked,
                };
                let width = frame.tangent_size();
                let mut found = vec![1.0; 6 * width];
                frame.plus_jacobian(&x, &mut found);
                let expected = numeric(&vec![0.0; width], 6, |delta, out| {
                    frame.plus(&x, delta, out);
                });
                close(&expected, &found, "pose");
            }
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
