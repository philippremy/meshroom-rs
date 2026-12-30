//! The decompositions the solvers need.

use av_numeric::svd::svd;
use nalgebra::{DMatrix, SMatrix, SVector};

/// The right singular vectors of a matrix with nine columns, for the largest singular value
/// first. Its null space is included, whatever the number of rows.
pub(crate) fn right_singular_vectors(a: DMatrix<f64>) -> Option<SMatrix<f64, 9, 9>> {
    debug_assert_eq!(a.ncols(), 9);
    let v = svd(&a)?.v;
    Some(SMatrix::<f64, 9, 9>::from_fn(|i, j| v[(i, j)]))
}

/// The real eigenvalues of a matrix, each with its eigenvector.
pub(crate) fn real_eigenvectors(m: &SMatrix<f64, 10, 10>) -> Vec<(f64, SVector<f64, 10>)> {
    let Some(schur) = m.try_schur(f64::EPSILON, 1000) else {
        return Vec::new();
    };
    schur
        .complex_eigenvalues()
        .iter()
        .filter(|value| value.im == 0.0 && value.re.is_finite())
        .filter_map(|value| {
            // The null vector of M - value I.
            let shifted = m - SMatrix::<f64, 10, 10>::identity() * value.re;
            Some((value.re, svd(&shifted)?.v.column(9).into_owned()))
        })
        .collect()
}
