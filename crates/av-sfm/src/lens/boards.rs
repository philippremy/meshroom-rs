//! The model that makes the squares of boards square, each board somewhere in space.

use av_camera::{Undistortion, left_jacobian, rotation_exp, rotation_log};
use av_solver::{CostFunction, Loss, Problem, solve};
use nalgebra::{Matrix2, Matrix2x3, Matrix3, Rotation3, SMatrix, Vector2, Vector3};

use super::{Error, Point, SQUEEZE, Statistics, Subset, TURN, Wish, check, options, with_scaling};
use crate::checkerboard::Checkerboards;

/// How far, in pixels, the axis of a view may well be from the middle of the image. One flat board
/// shows too little to tell this from its tilt, and then the axis stays where it is.
const LIKELY_OFFSET: f64 = 20.0;

/// A corner in the image and on the board, which is about one unit wide with its middle at 0.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pair {
    pub(super) image: Point,
    pub(super) board: Vector2<f64>,
}

pub(super) type Points = Vec<Pair>;

/// The boards of an image, each by itself.
pub(super) fn of(view: &Checkerboards) -> Vec<Points> {
    (view.boards.iter())
        .map(|board| {
            let middle = Vector2::new(board.columns() as f64, board.rows() as f64) * 0.5;
            let size = board.columns().max(board.rows()) as f64;
            (board.corners())
                .map(|(row, column, corner)| {
                    let corner = &view.corners[corner as usize];
                    Pair {
                        image: Point {
                            position: corner.position,
                            weight: corner.scale,
                        },
                        board: (Vector2::new(column as f64, row as f64) - middle) / size,
                    }
                })
                .collect()
        })
        .filter(|points: &Points| points.len() >= 4)
        .collect()
}

/// The rotation vector and position of a board, the focal length in pixels and how far the axis
/// is from the middle of the image.
const VIEW: usize = 9;
type Place = [f64; VIEW];

/// Where a point of the board is in the image, relative to its middle, and how that changes with
/// the board's place. `ratio` is that of the image's pixels.
fn project(
    place: &[f64],
    ratio: f64,
    board: Vector2<f64>,
) -> (Vector2<f64>, SMatrix<f64, 2, VIEW>) {
    let turn = Vector3::new(place[0], place[1], place[2]);
    let focal = place[6];
    let turned = rotation_exp(&turn) * Vector3::new(board.x, board.y, 0.0);
    let p = turned + Vector3::new(place[3], place[4], place[5]);
    let plane = Vector2::new(p.x / p.z, ratio * p.y / p.z);
    let by_point = Matrix2x3::new(
        focal / p.z,
        0.0,
        -focal * plane.x / p.z,
        0.0,
        ratio * focal / p.z,
        -focal * plane.y / p.z,
    );
    let mut by_place = SMatrix::<f64, 2, VIEW>::zeros();
    by_place
        .fixed_view_mut::<2, 3>(0, 0)
        .copy_from(&(by_point * -turned.cross_matrix() * left_jacobian(&turn)));
    by_place.fixed_view_mut::<2, 3>(0, 3).copy_from(&by_point);
    by_place.fixed_view_mut::<2, 1>(0, 6).copy_from(&plane);
    by_place
        .fixed_view_mut::<2, 2>(0, 7)
        .copy_from(&Matrix2::identity());
    (plane * focal + Vector2::new(place[7], place[8]), by_place)
}

/// Takes the squeeze out of a distance, so that it is in pixels as the lens sees them: a small
/// squeeze would make all distances small, and fit anything. Returns how the result changes with
/// the distance, with the turn and with the squeeze too.
fn unsqueeze(
    model: &Undistortion,
    distance: Vector2<f64>,
) -> (Vector2<f64>, Matrix2<f64>, Vector2<f64>, Vector2<f64>) {
    let (_, ratio) = frame(model);
    let (sin, cos) = model.params[TURN].sin_cos();
    let along = Vector2::new(cos, -sin);
    let across = Vector2::new(sin, cos);
    let inverse = 1.0 / model.params[SQUEEZE];
    let pixels = Matrix2::new(1.0, 0.0, 0.0, ratio);
    let square = Matrix2::new(1.0, 0.0, 0.0, 1.0 / ratio);
    let d = square * distance;
    let (part, rest) = (along.dot(&d), across.dot(&d));
    let by_distance =
        pixels * (Matrix2::identity() + along * along.transpose() * (inverse - 1.0)) * square;
    let by_turn = pixels * (across * part + along * rest) * (1.0 - inverse);
    let by_squeeze = pixels * along * (-part * inverse * inverse);
    (by_distance * distance, by_distance, by_turn, by_squeeze)
}

enum Cost {
    /// How far a corner is from where the board has it, in pixels without the distortion and
    /// before the squeeze: by the board's place, the offset of the distortion's centre and the
    /// model's parameters.
    Corner {
        pair: Pair,
        weight: f64,
        /// See `unstretch`.
        stretch: Matrix2<f64>,
        model: Undistortion,
    },
    /// That the axis is close to the middle of the image: by the board's place.
    Axis,
}

/// The middle of the image, and the ratio of its pixels.
fn frame(model: &Undistortion) -> (Vector2<f64>, f64) {
    let (width, height) = model.size();
    let ratio = if model.is_desqueezed() {
        1.0
    } else {
        model.pixel_aspect_ratio()
    };
    (
        Vector2::new(f64::from(width), f64::from(height)) * 0.5,
        ratio,
    )
}

impl CostFunction for Cost {
    fn residual_size(&self) -> usize {
        2
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let place = parameters[0];
        let Self::Corner {
            pair,
            weight,
            stretch,
            model,
        } = self
        else {
            residuals[0] = place[7] / LIKELY_OFFSET;
            residuals[1] = place[8] / LIKELY_OFFSET;
            if let Some(jacobians) = jacobians {
                jacobians[0][7] = 1.0 / LIKELY_OFFSET;
                jacobians[0][VIEW + 8] = 1.0 / LIKELY_OFFSET;
            }
            return;
        };
        let mut model = model.clone();
        model.offset = Vector2::new(parameters[1][0], parameters[1][1]);
        model.params.copy_from_slice(parameters[2]);
        let (middle, ratio) = frame(&model);
        let (projected, by_place) = project(place, ratio, pair.board);
        let distance = |p: Vector2<f64>| stretch * (p - middle - projected);
        let Some(jacobians) = jacobians else {
            let r = unsqueeze(&model, distance(model.undistort(pair.image.position))).0;
            residuals.copy_from_slice((r * *weight).as_slice());
            return;
        };
        let Some(there) = model.undistort_with_derivatives(pair.image.position) else {
            residuals.fill(f64::NAN);
            return;
        };
        let (r, by_distance, by_turn, by_squeeze) = unsqueeze(&model, distance(there.position));
        residuals.copy_from_slice((r * *weight).as_slice());
        let by_position = by_distance * stretch * *weight;
        // Row by row.
        let by_place = (by_position * -by_place).transpose();
        jacobians[0].copy_from_slice(by_place.as_slice());
        let by_offset = (by_position * there.by_offset).transpose();
        jacobians[1].copy_from_slice(by_offset.as_slice());
        let mut by_parameters = by_position * there.by_parameters;
        for (k, by) in [(TURN, by_turn), (SQUEEZE, by_squeeze)] {
            let mut column = by_parameters.column_mut(k);
            column += by * *weight;
        }
        let by_parameters = by_parameters.transpose();
        jacobians[2].copy_from_slice(by_parameters.as_slice());
    }
}

/// A place to start from: the board parallel to the image, turned and moved to fit its corners.
fn first_place(model: &Undistortion, points: &Points) -> Place {
    let (middle, ratio) = frame(model);
    let count = points.len() as f64;
    let on_board: Vec<Vector2<f64>> = points.iter().map(|pair| pair.board).collect();
    let in_image: Vec<Vector2<f64>> = (points.iter())
        .map(|pair| {
            let p = model.undistort(pair.image.position) - middle;
            Vector2::new(p.x, p.y / ratio)
        })
        .collect();
    let board_mean = on_board.iter().sum::<Vector2<f64>>() / count;
    let image_mean = in_image.iter().sum::<Vector2<f64>>() / count;
    let mixed: Matrix2<f64> = (on_board.iter().zip(&in_image))
        .map(|(b, p)| (p - image_mean) * (b - board_mean).transpose())
        .sum();
    // A board seen from behind has its rows the other way.
    let side = if mixed.determinant() < 0.0 { -1.0 } else { 1.0 };
    let angle = (mixed.m21 - side * mixed.m12).atan2(mixed.m11 + side * mixed.m22);
    let mut turn = Rotation3::from_axis_angle(&Vector3::z_axis(), angle).into_inner();
    if side < 0.0 {
        turn *= Matrix3::from_diagonal(&Vector3::new(1.0, -1.0, -1.0));
    }
    let spread = |points: &[Vector2<f64>], mean: Vector2<f64>| {
        let squares: f64 = points.iter().map(|p| (p - mean).norm_squared()).sum();
        squares.sqrt()
    };
    let focal = spread(&in_image, image_mean) / spread(&on_board, board_mean);
    let moved = image_mean / focal - (turn * Vector3::new(board_mean.x, board_mean.y, 0.0)).xy();
    let turn = rotation_log(&turn);
    [
        turn.x, turn.y, turn.z, moved.x, moved.y, 1.0, focal, 0.0, 0.0,
    ]
}

/// What the residuals of a corner are multiplied by, but for its own weight: the step to a
/// rectilinear image undone, where the model has one.
fn unstretch(model: &Undistortion, p: Vector2<f64>) -> Matrix2<f64> {
    let inverse = (model.residual_scaling(p))
        .filter(|_| p.x.is_finite())
        .and_then(|scaling| scaling.try_inverse());
    let Some(inverse) = inverse else {
        return Matrix2::identity();
    };
    let (_, ratio) = frame(model);
    Matrix2::new(1.0, 0.0, 0.0, ratio) * inverse * Matrix2::new(1.0, 0.0, 0.0, 1.0 / ratio)
}

/// Improves the parameters `free` of the model, and the centre unless it is locked.
pub(super) fn fit(
    model: &mut Undistortion,
    boards: &[Points],
    free: &[usize],
    lock_center: bool,
) -> Result<Statistics, Error> {
    let mut places: Vec<Place> = boards.iter().map(|b| first_place(model, b)).collect();
    let stretches = |model: &Undistortion| -> Vec<Matrix2<f64>> {
        (boards.iter().flatten())
            .map(|pair| unstretch(model, model.undistort(pair.image.position)))
            .collect()
    };
    with_scaling(
        model,
        stretches,
        |before, after| (after - before).norm() / before.norm(),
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
            problem.add_residual(Wish::Upright, Loss::SQUARED, &[params]);
            let mut stretches = stretches.iter();
            let mut blocks = Vec::new();
            for (points, place) in boards.iter().zip(&places) {
                let place = problem.add_block(place);
                problem.set_eliminated(place);
                blocks.push(place);
                problem.add_residual(Wish::Fit(Cost::Axis), Loss::SQUARED, &[place]);
                for (pair, stretch) in points.iter().zip(&mut stretches) {
                    // The outer corners count more.
                    let cost = Cost::Corner {
                        pair: *pair,
                        weight: pair.image.weight * (1.0 + pair.board.norm()),
                        stretch: *stretch,
                        model: model.clone(),
                    };
                    problem.add_residual(Wish::Fit(cost), Loss::SQUARED, &[place, offset, params]);
                }
            }
            check(&solve(&mut problem, &options()))?;
            model.offset = Vector2::from_column_slice(problem.values(offset));
            model.params = problem.values(params).to_vec();
            for (place, block) in places.iter_mut().zip(blocks) {
                place.copy_from_slice(problem.values(block));
            }
            Ok(())
        },
    )?;

    let (middle, ratio) = frame(model);
    let errors = (boards.iter().zip(&places)).flat_map(|(points, place)| {
        let model = &*model;
        points.iter().map(move |pair| {
            let p = model.undistort(pair.image.position);
            let error = p - middle - project(place, ratio, pair.board).0;
            let error = unsqueeze(model, unstretch(model, p) * error).0;
            let error = error.norm() * pair.image.weight;
            if error.is_finite() {
                error
            } else {
                f64::INFINITY
            }
        })
    });
    Ok(Statistics::of(errors.collect()))
}

/// What the solver sees of one corner.
#[cfg(test)]
pub(super) fn example(model: Undistortion) -> impl CostFunction {
    Cost::Corner {
        pair: Pair {
            image: Point {
                position: Vector2::new(1300.0, 200.0),
                weight: 1.0,
            },
            board: Vector2::new(0.3, -0.2),
        },
        weight: 1.3,
        stretch: Matrix2::new(0.9, 0.1, 0.05, 0.8),
        model,
    }
}
