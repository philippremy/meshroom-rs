//! Homographies between planes.

use std::ops::AddAssign;

use nalgebra::{Matrix3, SMatrix, SVector, Vector2, Vector3};

type Point = Vector2<f64>;

pub(super) fn apply(matrix: &Matrix3<f64>, point: Point) -> Point {
    let p = matrix * point.push(1.0);
    Vector2::new(p.x / p.z, p.y / p.z)
}

/// The homography that maps four points to four others.
pub(super) fn between(from: &[Point; 4], to: &[Point; 4]) -> Option<Matrix3<f64>> {
    let mut a = SMatrix::<f64, 8, 8>::zeros();
    let mut b = SVector::<f64, 8>::zeros();
    for (k, (p, q)) in from.iter().zip(to).enumerate() {
        for axis in 0..2 {
            let row = 2 * k + axis;
            (a[(row, 3 * axis)], a[(row, 3 * axis + 1)]) = (p.x, p.y);
            a[(row, 3 * axis + 2)] = 1.0;
            a[(row, 6)] = -p.x * q[axis];
            a[(row, 7)] = -p.y * q[axis];
            b[row] = q[axis];
        }
    }
    let h = a.lu().solve(&b)?;
    let matrix = Matrix3::from_row_iterator(h.iter().copied().chain([1.0]));
    matrix.iter().all(|v| v.is_finite()).then_some(matrix)
}

/// Moves points around the origin, at a distance of about 1 along each axis.
fn normalize(points: &[Point]) -> Option<Matrix3<f64>> {
    let count = points.len() as f64;
    let mean = points.iter().sum::<Point>() / count;
    let spread = (points.iter()).map(|p| (p - mean).abs()).sum::<Point>() / count;
    let scale = spread.map(|s| 1.0 / s);
    scale
        .iter()
        .all(|s| s.is_finite())
        .then(|| Matrix3::new_translation(&-mean).append_nonuniform_scaling(&scale))
}

/// The homography that maps points closest to others: the squared distances are least.
pub(super) fn fit(from: &[Point], to: &[Point]) -> Option<Matrix3<f64>> {
    let (before, after) = (normalize(from)?, normalize(to)?);
    let pairs: Vec<(Vector3<f64>, Point)> = (from.iter().zip(to))
        .map(|(&p, &q)| (apply(&before, p).push(1.0), apply(&after, q)))
        .collect();
    let mut sum = SMatrix::<f64, 9, 9>::zeros();
    for (p, q) in &pairs {
        for axis in 0..2 {
            let mut row = SVector::<f64, 9>::zeros();
            row.fixed_rows_mut::<3>(3 * axis).copy_from(p);
            row.fixed_rows_mut::<3>(6).copy_from(&(-p * q[axis]));
            sum += row * row.transpose();
        }
    }
    let eigen = sum.symmetric_eigen();
    let h = eigen
        .eigenvectors
        .column(eigen.eigenvalues.imin())
        .into_owned();
    let mut h: SVector<f64, 9> = h / h[8];

    // From there, Gauss-Newton with the last number kept. The axes were scaled differently.
    let unit = [after[(0, 0)], after[(1, 1)]].map(|s| 1.0 / s);
    for _ in 0..10 {
        let matrix = Matrix3::from_row_iterator(h.iter().copied());
        let mut a = SMatrix::<f64, 8, 8>::zeros();
        let mut b = SVector::<f64, 8>::zeros();
        for (p, q) in &pairs {
            let image = matrix * p;
            for axis in 0..2 {
                let value = image[axis] / image.z;
                let mut row = SVector::<f64, 8>::zeros();
                (row.fixed_rows_mut::<3>(3 * axis)).copy_from(&(p / image.z));
                (row.fixed_rows_mut::<2>(6)).copy_from(&(-p.xy() * (value / image.z)));
                row *= unit[axis];
                a += row * row.transpose();
                b += row * (unit[axis] * (q[axis] - value));
            }
        }
        let step = a.cholesky()?.solve(&b);
        h.fixed_rows_mut::<8>(0).add_assign(&step);
        if step.norm() < 1e-13 {
            break;
        }
    }
    let matrix = Matrix3::from_row_iterator(h.iter().copied());
    let matrix = after.try_inverse()? * matrix * before;
    (matrix.iter().all(|v| v.is_finite())).then_some(matrix)
}
