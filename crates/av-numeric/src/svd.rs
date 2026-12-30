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
#[path = "../tests/unit/svd.rs"]
mod tests;
