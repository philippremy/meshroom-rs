//! Rotations and their rotation vectors.

use nalgebra::{Matrix3, Vector3};

/// The rotation of a rotation vector, by Rodrigues' formula.
pub fn rotation_exp(vector: &Vector3<f64>) -> Matrix3<f64> {
    let squared = vector.norm_squared();
    let angle = squared.sqrt();
    // sin(t) / t and (1 - cos(t)) / t², by their series where the angle is small.
    let (a, b) = if angle < 1e-4 {
        (1.0 - squared / 6.0, 0.5 - squared / 24.0)
    } else {
        let half = (0.5 * angle).sin();
        (angle.sin() / angle, 2.0 * half * half / squared)
    };
    let cross = vector.cross_matrix();
    Matrix3::identity() + cross * a + cross * cross * b
}

/// The rotation vector of a rotation matrix: its axis, times its angle. Accurate near 0 and
/// near a half turn.
pub fn rotation_log(r: &Matrix3<f64>) -> Vector3<f64> {
    let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
    let p = Vector3::new(
        r[(2, 1)] - r[(1, 2)],
        r[(0, 2)] - r[(2, 0)],
        r[(1, 0)] - r[(0, 1)],
    );
    let trace = r.trace();
    let cos = ((trace - 1.0) / 2.0).clamp(-1.0, 1.0);
    let sin_squared = (3.0 - trace) * (1.0 + trace);
    if cos > 0.0 && sin_squared < 1e-12 {
        return p * 0.5;
    }
    let angle = cos.acos();
    if 1.0 + cos >= 1e-6 {
        return p * (angle / (2.0 * angle.sin()));
    }
    // Near a half turn: the axis from the symmetric part, its signs from the largest entry.
    let s = r + r.transpose() + Matrix3::identity() * (1.0 - trace);
    let signs = if s[(0, 0)] >= s[(1, 1)] && s[(0, 0)] >= s[(2, 2)] {
        let lead = sign(p.x);
        Vector3::new(lead, lead * sign(s[(1, 0)]), lead * sign(s[(2, 0)]))
    } else if s[(1, 1)] >= s[(0, 0)] && s[(1, 1)] >= s[(2, 2)] {
        let lead = sign(p.y);
        Vector3::new(lead * sign(s[(0, 1)]), lead, lead * sign(s[(2, 1)]))
    } else {
        let lead = sign(p.z);
        Vector3::new(lead * sign(s[(0, 2)]), lead * sign(s[(1, 2)]), lead)
    };
    let diagonal = s.diagonal() / (3.0 - trace);
    Vector3::from_fn(|i, _| {
        if diagonal[i] > 0.0 {
            signs[i] * angle * diagonal[i].sqrt()
        } else {
            0.0
        }
    })
}

/// Ceres's `RotationMatrixToAngleAxis`, by way of the quaternion.
pub fn rotation_vector(r: &Matrix3<f64>) -> Vector3<f64> {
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
pub fn left_jacobian(a: &Vector3<f64>) -> Matrix3<f64> {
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

pub fn inverse_left_jacobian(a: &Vector3<f64>) -> Matrix3<f64> {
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

#[cfg(test)]
mod tests {
    use nalgebra::Rotation3;

    use super::*;

    #[test]
    fn inverts_the_exponential() {
        let axis = Vector3::new(1.0, -2.0, 0.5).normalize();
        for angle in [0.0, 1e-9, 0.3, 2.0, std::f64::consts::PI - 1e-5] {
            let r = Rotation3::from_scaled_axis(axis * angle).into_inner();
            assert!(
                (rotation_exp(&(axis * angle)) - r).norm() < 1e-12,
                "{angle}"
            );
            assert!((rotation_log(&r) - axis * angle).norm() < 1e-7, "{angle}");
        }
    }
}
