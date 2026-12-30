//! The relative pose of two cameras, from the rays along which each sees common points.

use av_numeric::svd::svd;
use nalgebra::{Matrix3, Matrix4, Vector3};

/// The rotation that takes the rays `x` closest to the rays `y`, from three or more.
pub fn rotation(x: &[Vector3<f64>], y: &[Vector3<f64>]) -> Option<Matrix3<f64>> {
    let mut m = Matrix3::zeros();
    for (x, y) in x.iter().zip(y) {
        m += y * x.transpose();
    }
    let found = svd(&m)?;
    let (u, v_t) = (found.u(), found.v.transpose());
    // Not a reflection: flip along the smallest singular value.
    let sign = 1.0 / (u * v_t).determinant();
    Some(u * Matrix3::from_diagonal(&Vector3::new(1.0, 1.0, sign)) * v_t)
}

/// A camera at the origin and a second with `x2 = rotation x1 + translation`.
#[derive(Clone, Debug)]
pub struct Motion {
    pub rotation: Matrix3<f64>,
    pub translation: Vector3<f64>,
    /// The correspondences in front of both cameras.
    pub inliers: Vec<usize>,
}

/// Of the four motions an essential matrix allows, the one with most of the chosen
/// correspondences in front of both cameras. `None` if fewer than ten are.
pub fn motion_from_essential(
    essential: &Matrix3<f64>,
    x: &[Vector3<f64>],
    y: &[Vector3<f64>],
    chosen: &[usize],
) -> Option<Motion> {
    let found = svd(essential)?;
    let (mut u, mut v_t) = (found.u(), found.v.transpose());
    if u.determinant() < 0.0 {
        u.column_mut(2).neg_mut();
    }
    if v_t.determinant() < 0.0 {
        v_t.row_mut(2).neg_mut();
    }
    let w = Matrix3::new(0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0);
    let t: Vector3<f64> = u.column(2).into_owned();

    let mut best: Option<Motion> = None;
    for rotation in [u * w * v_t, u * w.transpose() * v_t] {
        for translation in [t, -t] {
            let inliers: Vec<usize> = chosen
                .iter()
                .copied()
                .filter(|&k| triangulate_in_front(&rotation, &translation, &x[k], &y[k]).is_some())
                .collect();
            if inliers.len() > best.as_ref().map_or(0, |b| b.inliers.len()) {
                best = Some(Motion {
                    rotation,
                    translation,
                    inliers,
                });
            }
        }
    }
    best.filter(|b| b.inliers.len() >= 10)
}

/// The point the two rays meet in, if it lies along both of them.
pub fn triangulate_in_front(
    r: &Matrix3<f64>,
    t: &Vector3<f64>,
    x: &Vector3<f64>,
    y: &Vector3<f64>,
) -> Option<Vector3<f64>> {
    let point = triangulate(r, t, x, y)?;
    let ahead = point.normalize().dot(x) > 0.0 && (r * point + t).normalize().dot(y) > 0.0;
    ahead.then_some(point)
}

/// The point seen along `x` from the first camera and along `y` from the second, by the
/// direct linear transform.
pub fn triangulate(
    r: &Matrix3<f64>,
    t: &Vector3<f64>,
    x: &Vector3<f64>,
    y: &Vector3<f64>,
) -> Option<Vector3<f64>> {
    let mut design = Matrix4::zeros();
    let cameras = [
        (*x, Vector3::zeros()),
        (r.transpose() * y, -r.transpose() * t),
    ];
    for (k, (v, c)) in cameras.into_iter().enumerate() {
        // Two rows of v × (X - c) = 0.
        let rows = [[v.z, 0.0, -v.x], [-v.y, v.x, 0.0]];
        for (row, a) in rows.into_iter().enumerate() {
            let row = 2 * k + row;
            for column in 0..3 {
                design[(row, column)] = a[column];
            }
            design[(row, 3)] = -(a[0] * c.x + a[1] * c.y + a[2] * c.z);
        }
    }
    let h = svd(&design)?.v.column(3).into_owned();
    Some(Vector3::new(h[0], h[1], h[2]) / h[3])
}

#[cfg(test)]
mod tests {
    use nalgebra::Rotation3;

    use super::*;

    type Scene = (
        Matrix3<f64>,
        Vector3<f64>,
        Vec<Vector3<f64>>,
        Vec<Vector3<f64>>,
    );

    fn scene() -> Scene {
        let r = Rotation3::from_euler_angles(0.1, -0.3, 0.05).into_inner();
        let t = Vector3::new(1.0, 0.2, -0.1).normalize();
        let points: Vec<Vector3<f64>> = (0..20)
            .map(|k| {
                let k = f64::from(k);
                Vector3::new(
                    (k * 0.7).sin() * 2.0,
                    (k * 1.3).cos(),
                    5.0 + (k * 0.4).sin(),
                )
            })
            .collect();
        let x = points.iter().map(|p| p.normalize()).collect();
        let y = points.iter().map(|p| (r * p + t).normalize()).collect();
        (r, t, x, y)
    }

    #[test]
    fn five_rays_give_the_essential_matrix_and_it_the_motion() {
        let (r, t, x, y) = scene();
        let mut models = Vec::new();
        crate::five_points_rays(&x[..5], &y[..5], &mut models);
        assert!(!models.is_empty());
        for e in &models {
            for (x, y) in x[..5].iter().zip(&y[..5]) {
                assert!((e * x).dot(y).abs() < 1e-8 * e.norm());
            }
        }
        let chosen: Vec<usize> = (0..x.len()).collect();
        let found = models
            .iter()
            .filter_map(|e| motion_from_essential(e, &x, &y, &chosen))
            .any(|m| {
                (m.rotation - r).norm() < 1e-8
                    && (m.translation - t).norm() < 1e-8
                    && m.inliers.len() == x.len()
            });
        assert!(found);
    }

    #[test]
    fn rotation_of_rays() {
        let (r, _, x, _) = scene();
        let y: Vec<_> = x.iter().map(|x| r * x).collect();
        for count in [3, 20] {
            assert!((rotation(&x[..count], &y[..count]).unwrap() - r).norm() < 1e-10);
        }
    }
}
