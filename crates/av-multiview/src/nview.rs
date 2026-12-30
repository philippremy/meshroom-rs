//! A point from its rays in several cameras.

use av_numeric::svd::svd;
use nalgebra::{DMatrix, Matrix3x4, Vector3, Vector4};

/// The homogeneous point that lies along the rays `picked`, by the direct linear transform.
/// Ray `i` is a direction in the frame of camera `i`, `[R | t]` from the world. `weights`
/// holds one for each ray picked.
pub fn point_from_rays(
    rays: &[Vector3<f64>],
    cameras: &[Matrix3x4<f64>],
    picked: &[usize],
    weights: Option<&[f64]>,
) -> Option<Vector4<f64>> {
    let mut design = DMatrix::zeros(3 * picked.len(), 4);
    for (row, &i) in picked.iter().enumerate() {
        // ray × (R X + t) = 0.
        let mut rows = rays[i].cross_matrix() * cameras[i];
        if let Some(weights) = weights {
            rows *= weights[row];
        }
        design.fixed_view_mut::<3, 4>(3 * row, 0).copy_from(&rows);
    }
    let v = svd(&design)?.v;
    Some(Vector4::new(v[(0, 3)], v[(1, 3)], v[(2, 3)], v[(3, 3)]))
}

#[cfg(test)]
mod tests {
    use nalgebra::Rotation3;

    use super::*;

    #[test]
    fn exact_rays_meet_in_their_point() {
        let point = Vector3::new(0.3, -0.2, 5.0);
        let mut rays = Vec::new();
        let mut cameras = Vec::new();
        for k in 0..4 {
            let k = f64::from(k);
            let r = Rotation3::from_euler_angles(0.02 * k, -0.1 * k, 0.01).into_inner();
            let t = Vector3::new(0.4 * k, -0.1 * k, 0.05 * k);
            rays.push((r * point + t).normalize());
            cameras.push(Matrix3x4::from_columns(&[
                r.column(0).into_owned(),
                r.column(1).into_owned(),
                r.column(2).into_owned(),
                t,
            ]));
        }
        let weights = [1.0, 2.0, 0.5, 3.0];
        for weights in [None, Some(&weights[..])] {
            let h = point_from_rays(&rays, &cameras, &[0, 1, 2, 3], weights).unwrap();
            assert!((h.xyz() / h.w - point).norm() < 1e-9);
        }
    }
}
