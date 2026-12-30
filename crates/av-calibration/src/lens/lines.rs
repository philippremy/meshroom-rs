//! The model that makes the lines of boards straight.

use std::collections::BTreeMap;

use av_camera::Undistortion;
use av_solver::{CostFunction, Loss, Problem, solve};
use nalgebra::{Matrix2, RowVector2, Vector2};

use super::{
    Error, Point, Statistics, Subset, TURN, Wish, check, is_anamorphic, options, with_scaling,
};
use crate::checkerboard::Checkerboards;

/// The fewest corners of a line.
const SHORTEST: usize = 5;

/// Corners that are on a straight line of the scene.
pub(super) type Line = Vec<Point>;

/// The rows, columns and diagonals of all boards of an image.
pub(super) fn of(view: &Checkerboards) -> Vec<Line> {
    let mut lines = Vec::new();
    for board in &view.boards {
        let mut found: BTreeMap<(u8, isize), Line> = BTreeMap::new();
        for (row, column, corner) in board.corners() {
            let corner = &view.corners[corner as usize];
            let point = Point {
                position: corner.position,
                weight: corner.scale,
            };
            let (row, column) = (row as isize, column as isize);
            for key in [(0, row), (1, column), (2, row - column), (3, row + column)] {
                found.entry(key).or_default().push(point);
            }
        }
        lines.extend(found.into_values().filter(|line| line.len() >= SHORTEST));
    }
    lines
}

/// The distance of a corner from its line, by the line's angle and distance, the offset of the
/// distortion's centre and the model's parameters.
struct Straight {
    point: Point,
    /// Its size and pixels.
    model: Undistortion,
}

/// The direction across a line, for undistorted pixels made square.
fn normal(model: &Undistortion, angle: f64) -> RowVector2<f64> {
    RowVector2::new(angle.cos(), angle.sin() / model.pixel_aspect_ratio())
}

impl CostFunction for Straight {
    fn residual_size(&self) -> usize {
        1
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let &[line, offset, params] = parameters else {
            return;
        };
        let mut model = self.model.clone();
        model.offset = Vector2::new(offset[0], offset[1]);
        model.params.copy_from_slice(params);
        let across = normal(&model, line[0]);
        let weight = self.point.weight;
        let Some(jacobians) = jacobians else {
            let p = model.undistort(self.point.position);
            residuals[0] = weight * (across.dot(&p.transpose()) - line[1]);
            return;
        };
        let Some(there) = model.undistort_with_derivatives(self.point.position) else {
            residuals[0] = f64::NAN;
            return;
        };
        let p = there.position;
        residuals[0] = weight * (across.dot(&p.transpose()) - line[1]);
        let turned = normal(&model, line[0] + std::f64::consts::FRAC_PI_2);
        jacobians[0][0] = weight * turned.dot(&p.transpose());
        jacobians[0][1] = -weight;
        let by_offset = across * there.by_offset * weight;
        jacobians[1].copy_from_slice(by_offset.as_slice());
        let by_parameters = across * there.by_parameters * weight;
        jacobians[2].copy_from_slice(by_parameters.as_slice());
    }
}

/// The angle and distance of the line nearest to its corners.
fn nearest_line(model: &Undistortion, line: &Line) -> [f64; 2] {
    let ratio = model.pixel_aspect_ratio();
    let points: Vec<(Vector2<f64>, f64)> = (line.iter())
        .map(|point| {
            let p = model.undistort(point.position);
            (Vector2::new(p.x, p.y / ratio), point.weight * point.weight)
        })
        .collect();
    let total: f64 = points.iter().map(|(_, w)| w).sum();
    let mean = points.iter().map(|(p, w)| p * *w).sum::<Vector2<f64>>() / total;
    let spread: Matrix2<f64> = (points.iter())
        .map(|(p, w)| (p - mean) * (p - mean).transpose() * *w)
        .sum();
    // Across the direction in which they spread the most.
    let along = 0.5 * (2.0 * spread.m12).atan2(spread.m11 - spread.m22);
    let angle = along + std::f64::consts::FRAC_PI_2;
    [angle, mean.x * angle.cos() + mean.y * angle.sin()]
}

/// How much the step to a rectilinear image magnifies distances from a line at a point.
fn stretch(model: &Undistortion, p: Vector2<f64>, angle: f64) -> f64 {
    let Some(scaling) = model.residual_scaling(p).filter(|_| p.x.is_finite()) else {
        return 1.0;
    };
    let ratio = if model.is_desqueezed() {
        1.0
    } else {
        model.pixel_aspect_ratio()
    };
    let across = normal(model, angle);
    (scaling * Vector2::new(across.x, across.y * ratio).normalize()).norm()
}

/// Improves the parameters `free` of the model, and the centre unless it is locked.
pub(super) fn fit(
    model: &mut Undistortion,
    lines: &[Line],
    free: &[usize],
    lock_center: bool,
) -> Result<Statistics, Error> {
    let stretches = |model: &Undistortion| -> Vec<f64> {
        (lines.iter())
            .flat_map(|line| {
                let [angle, _] = nearest_line(model, line);
                (line.iter())
                    .map(move |point| stretch(model, model.undistort(point.position), angle))
            })
            .collect()
    };
    with_scaling(
        model,
        stretches,
        |before, after| (after - before).abs() / before,
        |model, stretches| {
            let mut problem = Problem::default();
            let offset = problem.add_block(model.offset.as_slice());
            if lock_center {
                problem.set_constant(offset);
            }
            let params = problem.add_block(&model.params);
            problem.set_manifold(
                params,
                Box::new(Subset {
                    size: model.params.len(),
                    free: free.to_vec(),
                }),
            );
            if free.contains(&TURN) && is_anamorphic(model.kind) {
                problem.add_residual(Wish::Upright, Loss::SQUARED, &[params]);
            }
            let mut stretches = stretches.iter();
            for line in lines {
                let place = problem.add_block(&nearest_line(model, line));
                problem.set_eliminated(place);
                for (point, stretch) in line.iter().zip(&mut stretches) {
                    let cost = Straight {
                        point: Point {
                            weight: point.weight / stretch,
                            ..*point
                        },
                        model: model.clone(),
                    };
                    problem.add_residual(Wish::Fit(cost), Loss::SQUARED, &[place, offset, params]);
                }
            }
            check(&solve(&mut problem, &options()))?;
            model.offset = Vector2::from_column_slice(problem.values(offset));
            model.params = problem.values(params).to_vec();
            Ok(())
        },
    )?;

    let errors = lines.iter().flat_map(|line| {
        let model = &*model;
        let [angle, distance] = nearest_line(model, line);
        line.iter().map(move |point| {
            let p = model.undistort(point.position);
            let error = normal(model, angle).dot(&p.transpose()) - distance;
            let error = (error * point.weight / stretch(model, p, angle)).abs();
            if error.is_finite() {
                error
            } else {
                f64::INFINITY
            }
        })
    });
    Ok(Statistics::of(errors.collect()))
}
