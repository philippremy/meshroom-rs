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
