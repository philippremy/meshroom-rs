//! Small matrices, as upstream computes with them.

use nalgebra::Matrix3;

/// The inverse by cofactors, as upstream computes it; `None` for a singular matrix.
pub fn inverse(m: &Matrix3<f64>) -> Option<Matrix3<f64>> {
    let [m11, m12, m13] = [m[(0, 0)], m[(0, 1)], m[(0, 2)]];
    let [m21, m22, m23] = [m[(1, 0)], m[(1, 1)], m[(1, 2)]];
    let [m31, m32, m33] = [m[(2, 0)], m[(2, 1)], m[(2, 2)]];
    let determinant =
        m11 * m22 * m33 - m11 * m23 * m32 - m12 * m21 * m33 + m12 * m23 * m31 + m13 * m21 * m32
            - m13 * m22 * m31;
    if determinant.abs() < f64::from(0.000_000_01f32) || determinant.is_nan() {
        return None;
    }
    let d = determinant;
    Some(Matrix3::new(
        (m33 * m22 - m32 * m23) / d,
        -(m33 * m12 - m32 * m13) / d,
        (m23 * m12 - m22 * m13) / d,
        -(m33 * m21 - m31 * m23) / d,
        (m33 * m11 - m31 * m13) / d,
        -(m23 * m11 - m21 * m13) / d,
        (m32 * m21 - m31 * m22) / d,
        -(m32 * m11 - m31 * m12) / d,
        (m22 * m11 - m21 * m12) / d,
    ))
}
