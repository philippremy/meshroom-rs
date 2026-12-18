//! Projection matrices.
//!
//! Upstream has this in its `numeric` module; it is here to keep `av-core` free of linear
//! algebra.

use nalgebra::{Matrix3, Matrix3x4, Vector3};

/// The parts of a projection matrix `P = K [R | t]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Decomposition {
    /// Upper triangular, with a positive diagonal and 1 in the last place.
    pub calibration: Matrix3<f64>,
    /// World to camera.
    pub rotation: Matrix3<f64>,
    pub translation: Vector3<f64>,
}

/// The cosine and sine of the rotation that removes `sine` against `cosine`.
fn givens(cosine: f64, sine: f64) -> (f64, f64) {
    let length = cosine.hypot(sine);
    (cosine / length, sine / length)
}

/// Splits a projection matrix, of any non-zero scale, by RQ decomposition with three rotations
/// (Hartley and Zisserman, A4.1.1). `None` if it has no invertible calibration matrix.
///
/// The steps are upstream's `KRt_from_P`, in its order, so that the results agree.
#[rustfmt::skip]
pub fn decompose(projection: &Matrix3x4<f64>) -> Option<Decomposition> {
    let mut k: Matrix3<f64> = projection.fixed_columns::<3>(0).into_owned();
    let mut r = Matrix3::identity();

    if k[(2, 1)] != 0.0 {
        let (c, s) = givens(-k[(2, 2)], k[(2, 1)]);
        let q = Matrix3::new(1.0, 0.0, 0.0,
                             0.0, c, -s,
                             0.0, s, c);
        k *= q;
        r = q.transpose() * r;
    }
    if k[(2, 0)] != 0.0 {
        let (c, s) = givens(k[(2, 2)], k[(2, 0)]);
        let q = Matrix3::new(c, 0.0, s,
                             0.0, 1.0, 0.0,
                             -s, 0.0, c);
        k *= q;
        r = q.transpose() * r;
    }
    if k[(1, 0)] != 0.0 {
        let (c, s) = givens(-k[(1, 1)], k[(1, 0)]);
        let q = Matrix3::new(c, -s, 0.0,
                             s, c, 0.0,
                             0.0, 0.0, 1.0);
        k *= q;
        r = q.transpose() * r;
    }

    if k[(2, 2)] < 0.0 {
        k = -k;
        r = -r;
    }
    for axis in [1, 0] {
        if k[(axis, axis)] < 0.0 {
            let mut flip = Matrix3::identity();
            flip[(axis, axis)] = -1.0;
            k *= flip;
            r = flip * r;
        }
    }

    let mut translation = k.lu().solve(&projection.column(3).into_owned())?;
    if r.determinant() < 0.0 {
        r = -r;
        translation = -translation;
    }
    let calibration = k / k[(2, 2)];
    calibration.iter().all(|v| v.is_finite()).then_some(Decomposition {
        calibration,
        rotation: r,
        translation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nalgebra::Rotation3;

    #[test]
    fn a_projection_splits_into_what_made_it() {
        let calibration = Matrix3::new(2000.0, 3.0, 1000.0, 0.0, 2100.0, 700.0, 0.0, 0.0, 1.0);
        let rotation = Rotation3::from_euler_angles(0.3, -1.1, 2.5).into_inner();
        let translation = Vector3::new(1.0, -2.0, 3.0);
        let mut pose = Matrix3x4::zeros();
        pose.fixed_columns_mut::<3>(0).copy_from(&rotation);
        pose.set_column(3, &translation);

        // The matrix is only defined up to scale.
        for scale in [1.0, 2.5, -0.5] {
            let found = decompose(&(calibration * pose * scale)).unwrap();
            assert!((found.calibration - calibration).abs().max() < 1e-9);
            assert!((found.rotation - rotation).abs().max() < 1e-12);
            assert!((found.translation - translation).abs().max() < 1e-9);
        }
    }

    #[test]
    fn a_singular_projection_has_no_parts() {
        assert_eq!(decompose(&Matrix3x4::zeros()), None);
    }
}
