//! Homographies from point correspondences.

use nalgebra::{DMatrix, Matrix3, Vector2};

use crate::linear::right_singular_vectors;

/// The homography through four correspondences, or the least squares one of more.
pub fn four_points(x: &[Vector2<f64>], y: &[Vector2<f64>], models: &mut Vec<Matrix3<f64>>) {
    let rows = if x.len() == 4 { 16 } else { 2 * x.len() };
    let mut system = DMatrix::zeros(rows, 9);
    for (i, (p, q)) in x.iter().zip(y).enumerate() {
        let first = [p.x, p.y, 1.0, 0.0, 0.0, 0.0, -q.x * p.x, -q.x * p.y, -q.x];
        let second = [0.0, 0.0, 0.0, p.x, p.y, 1.0, -q.y * p.x, -q.y * p.y, -q.y];
        for j in 0..9 {
            system[(2 * i, j)] = first[j];
            system[(2 * i + 1, j)] = second[j];
        }
    }
    if let Some(v) = right_singular_vectors(system) {
        models.push(Matrix3::from_fn(|i, j| v[(3 * i + j, 8)]));
    }
}
