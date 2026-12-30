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
#[path = "../tests/unit/nview.rs"]
mod tests;
