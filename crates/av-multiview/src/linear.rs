//! The decompositions the solvers need.

use nalgebra::{DMatrix, SMatrix, SVector};

/// The `N` right singular vectors of a matrix with nine columns, for the largest singular
/// value first. A matrix with fewer than nine rows is padded with zeros, so that its null
/// space is included.
pub(crate) fn right_singular_vectors(a: DMatrix<f64>) -> Option<SMatrix<f64, 9, 9>> {
    debug_assert_eq!(a.ncols(), 9);
    let a = if a.nrows() < 9 {
        let mut padded = DMatrix::zeros(9, 9);
        padded.view_mut((0, 0), a.shape()).copy_from(&a);
        padded
    } else {
        a
    };
    let svd = a.try_svd(false, true, f64::EPSILON, 500)?;
    let v_t = svd.v_t?;
    Some(SMatrix::<f64, 9, 9>::from_fn(|i, j| v_t[(j, i)]))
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
            let svd = shifted.try_svd(false, true, f64::EPSILON, 500)?;
            let v_t = svd.v_t?;
            Some((value.re, v_t.row(9).transpose()))
        })
        .collect()
}
