//! The singular value decomposition, by `faer`, on `nalgebra`'s matrices.
//!
//! `nalgebra`'s own is inaccurate for some matrices: in a few of ten thousand, singular vectors
//! are off in the sixth digit or later. Upstream uses Eigen's `JacobiSVD`.

use faer::dyn_stack::{MemBuffer, MemStack};
use faer::linalg::svd::{ComputeSvdVectors, svd as decompose, svd_scratch};
use faer::{MatMut, MatRef, Par};
use nalgebra::allocator::Allocator;
use nalgebra::storage::Storage;
use nalgebra::{DefaultAllocator, Dim, Matrix, OMatrix, OVector};

/// `a = u diag(singular_values) vᵀ`, the largest singular value first.
pub struct Svd<R: Dim, C: Dim>
where
    DefaultAllocator: Allocator<R, C> + Allocator<C, C> + Allocator<C>,
{
    /// One for each column; those beyond the number of rows are zero.
    pub singular_values: OVector<f64, C>,
    /// The right singular vectors, as columns. All are given, also those of a null space.
    pub v: OMatrix<f64, C, C>,
    /// The left singular vectors, as columns; zero beyond the number of rows.
    u: OMatrix<f64, R, C>,
}

/// Decomposes a matrix. `None` if it holds a value that is not finite.
pub fn svd<R: Dim, C: Dim, S: Storage<f64, R, C>>(a: &Matrix<f64, R, C, S>) -> Option<Svd<R, C>>
where
    DefaultAllocator: Allocator<R, C> + Allocator<C, C> + Allocator<C>,
{
    if !a.iter().all(|value| value.is_finite()) {
        return None;
    }
    let (rows, columns) = a.shape_generic();
    let (m, n) = (rows.value(), columns.value());
    let a = OMatrix::from_fn_generic(rows, columns, |i, j| a[(i, j)]);
    let mut u = OMatrix::from_element_generic(rows, columns, 0.0);
    let mut v = OMatrix::from_element_generic(columns, columns, 0.0);
    let mut singular_values = OVector::from_element_generic(columns, nalgebra::Const::<1>, 0.0);
    let rank = m.min(n);

    let need = svd_scratch::<f64>(
        m,
        n,
        ComputeSvdVectors::Thin,
        ComputeSvdVectors::Full,
        Par::Seq,
        Default::default(),
    );
    let mut memory = MemBuffer::new(need);
    let mut values = faer::diag::Diag::<f64>::zeros(rank);
    decompose(
        MatRef::from_column_major_slice(a.as_slice(), m, n),
        values.as_mut(),
        Some(MatMut::from_column_major_slice_mut(
            &mut u.as_mut_slice()[..m * rank],
            m,
            rank,
        )),
        Some(MatMut::from_column_major_slice_mut(v.as_mut_slice(), n, n)),
        Par::Seq,
        MemStack::new(&mut memory),
        Default::default(),
    )
    .ok()?;
    for k in 0..rank {
        singular_values[k] = values[k];
    }
    Some(Svd {
        singular_values,
        v,
        u,
    })
}

impl<R: Dim, C: Dim> Svd<R, C>
where
    DefaultAllocator: Allocator<R, C> + Allocator<C, C> + Allocator<C> + Allocator<R>,
{
    /// The left singular vectors, as orthonormal columns, also where a singular value is
    /// zero. The matrix must have no more columns than rows.
    pub fn u(&self) -> OMatrix<f64, R, C> {
        let (rows, columns) = self.u.shape_generic();
        assert!(columns.value() <= rows.value(), "more columns than rows");
        self.u.clone_owned()
    }

    /// The smallest `x` among those that bring `a x` closest to `b`. Singular values up to
    /// `tolerance` count as zero.
    pub fn solve(&self, b: &OVector<f64, R>, tolerance: f64) -> OVector<f64, C> {
        let (_, columns) = self.u.shape_generic();
        let mut x = OVector::from_element_generic(columns, nalgebra::Const::<1>, 0.0);
        for k in 0..columns.value() {
            let value = self.singular_values[k];
            if value > tolerance {
                x.axpy(self.u.column(k).dot(b) / value, &self.v.column(k), 1.0);
            }
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use nalgebra::{DMatrix, DVector, Matrix3, Vector3};

    use super::*;

    /// Numbers between -1 and 1, the same on every run.
    fn numbers() -> impl FnMut() -> f64 {
        let mut state = 0x12345_u64;
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1_u64 << 53) as f64 * 2.0 - 1.0
        }
    }

    #[test]
    fn every_shape_is_decomposed_to_rounding() {
        let mut number = numbers();
        for (rows, columns) in [(3, 3), (4, 4), (5, 9), (9, 9), (30, 9), (10, 10)] {
            // Many, as nalgebra's fails for some in ten thousand.
            for _ in 0..3000 {
                let a = DMatrix::from_fn(rows, columns, |_, _| number());
                let found = svd(&a).unwrap();
                let values = &found.singular_values;
                assert!(values.as_slice().windows(2).all(|w| w[0] >= w[1]));
                let identity = DMatrix::identity(columns, columns);
                assert!((found.v.transpose() * &found.v - identity).norm() < 1e-13);
                // Each right singular vector is an eigenvector of aᵀa.
                let gram = a.transpose() * &a;
                for k in 0..columns {
                    let residual =
                        &gram * found.v.column(k) - found.v.column(k) * values[k].powi(2);
                    assert!(
                        residual.norm() < 1e-13 * a.norm_squared(),
                        "{rows}x{columns}"
                    );
                }
                if rows >= columns {
                    let product = found.u() * DMatrix::from_diagonal(values) * found.v.transpose();
                    assert!((product - &a).norm() < 1e-13 * a.norm());
                }
            }
        }
    }

    #[test]
    fn a_missing_direction_is_completed() {
        // Rank 2, as an essential matrix.
        let cross = Vector3::new(0.3, -0.5, 0.8).cross_matrix();
        let found = svd(&cross).unwrap();
        let u = found.u();
        assert!((u.transpose() * u - Matrix3::identity()).norm() < 1e-14);
        let product = u * Matrix3::from_diagonal(&found.singular_values) * found.v.transpose();
        assert!((product - cross).norm() < 1e-14);
        assert!(found.singular_values[2] < 1e-15);
        assert!(
            svd(&Matrix3::<f64>::zeros())
                .unwrap()
                .u()
                .determinant()
                .abs()
                > 0.999
        );
        assert!(svd(&Matrix3::from_element(f64::NAN)).is_none());
    }

    #[test]
    fn solves_in_the_least_squares_sense() {
        // The second column repeats the first: of all solutions, the shortest.
        let a = DMatrix::from_row_slice(3, 2, &[1.0, 1.0, 2.0, 2.0, 3.0, 3.0]);
        let x = svd(&a)
            .unwrap()
            .solve(&DVector::from_row_slice(&[2.0, 4.0, 6.0]), 1e-12);
        assert!((x - DVector::from_row_slice(&[1.0, 1.0])).norm() < 1e-14);
    }
}
