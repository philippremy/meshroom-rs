//! The singular value decomposition, by one-sided Jacobi rotations.
//!
//! `nalgebra`'s is inaccurate for some matrices: in a few of ten thousand, singular vectors
//! are off in the sixth digit or later. Upstream uses Jacobi rotations too (Eigen's
//! `JacobiSVD`).

use nalgebra::allocator::Allocator;
use nalgebra::storage::Storage;
use nalgebra::{DefaultAllocator, Dim, Matrix, OMatrix, OVector};

/// Rotations settle in a handful of sweeps; this only ends a loop that would not.
const MOST_SWEEPS: usize = 60;

/// `a = u diag(singular_values) vᵀ`, the largest singular value first.
pub struct Svd<R: Dim, C: Dim>
where
    DefaultAllocator: Allocator<R, C> + Allocator<C, C> + Allocator<C>,
{
    pub singular_values: OVector<f64, C>,
    /// The right singular vectors, as columns. All are given, also those of a null space.
    pub v: OMatrix<f64, C, C>,
    /// `a v`, whose columns are the left singular vectors times their singular values.
    scaled: OMatrix<f64, R, C>,
}

/// Rotates the columns of `a` until they are at right angles to each other, and those of `v`
/// along with them. Both are stored column after column.
fn orthogonalize(a: &mut [f64], v: &mut [f64], rows: usize, columns: usize) {
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    // A column this short is rounding noise: rotating it would never end.
    let negligible = f64::EPSILON * f64::EPSILON * dot(a, a);

    for _ in 0..MOST_SWEEPS {
        let mut rotated = false;
        for p in 0..columns {
            // Taking the longest column first settles in fewer sweeps.
            let longest = (p..columns)
                .map(|j| {
                    (
                        j,
                        dot(&a[j * rows..(j + 1) * rows], &a[j * rows..(j + 1) * rows]),
                    )
                })
                .fold(
                    (p, 0.0),
                    |best, next| if next.1 > best.1 { next } else { best },
                )
                .0;
            if longest != p {
                let (first, second) = two_columns(a, rows, p, longest);
                first.swap_with_slice(second);
                let (first, second) = two_columns(v, columns, p, longest);
                first.swap_with_slice(second);
            }
            for q in p + 1..columns {
                let (first, second) = two_columns(a, rows, p, q);
                let (mut x, mut y, mut cross) = (0.0, 0.0, 0.0);
                for (first, second) in first.iter().zip(second.iter()) {
                    x += first * first;
                    y += second * second;
                    cross += first * second;
                }
                if x.min(y) <= negligible || cross.abs() <= f64::EPSILON * (x * y).sqrt() {
                    continue;
                }
                rotated = true;
                // The rotation that makes the two columns orthogonal.
                let z = (y - x) / (2.0 * cross);
                let tangent = z.signum() / (z.abs() + (1.0 + z * z).sqrt());
                let cosine = 1.0 / (1.0 + tangent * tangent).sqrt();
                let sine = cosine * tangent;
                rotate(first, second, cosine, sine);
                let (first, second) = two_columns(v, columns, p, q);
                rotate(first, second, cosine, sine);
            }
        }
        if !rotated {
            break;
        }
    }
}

/// Columns `p` and `q > p` of a matrix stored column after column.
fn two_columns(data: &mut [f64], rows: usize, p: usize, q: usize) -> (&mut [f64], &mut [f64]) {
    let (head, tail) = data.split_at_mut(q * rows);
    (&mut head[p * rows..(p + 1) * rows], &mut tail[..rows])
}

fn rotate(first: &mut [f64], second: &mut [f64], cosine: f64, sine: f64) {
    for (first, second) in first.iter_mut().zip(second) {
        let (a, b) = (*first, *second);
        *first = cosine * a - sine * b;
        *second = sine * a + cosine * b;
    }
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
    let n = columns.value();
    let mut scaled = OMatrix::from_fn_generic(rows, columns, |i, j| a[(i, j)]);
    let mut v = OMatrix::from_fn_generic(columns, columns, |i, j| f64::from(u8::from(i == j)));
    orthogonalize(scaled.as_mut_slice(), v.as_mut_slice(), rows.value(), n);

    let mut singular_values = OVector::from_fn_generic(columns, nalgebra::Const::<1>, |j, _| {
        scaled.column(j).norm()
    });
    // Largest first.
    for first in 0..n {
        let largest = (first..n).fold(first, |best, j| {
            if singular_values[j] > singular_values[best] {
                j
            } else {
                best
            }
        });
        if largest != first {
            singular_values.swap_rows(first, largest);
            scaled.swap_columns(first, largest);
            v.swap_columns(first, largest);
        }
    }
    Some(Svd {
        singular_values,
        v,
        scaled,
    })
}

impl<R: Dim, C: Dim> Svd<R, C>
where
    DefaultAllocator: Allocator<R, C> + Allocator<C, C> + Allocator<C> + Allocator<R>,
{
    /// The left singular vectors, as orthonormal columns, completed where a singular value
    /// is zero. The matrix must have no more columns than rows.
    pub fn u(&self) -> OMatrix<f64, R, C> {
        let (rows, columns) = self.scaled.shape_generic();
        assert!(columns.value() <= rows.value(), "more columns than rows");
        let largest = self.singular_values.iter().copied().fold(0.0, f64::max);
        let negligible = largest * f64::EPSILON * rows.value() as f64;
        let mut u = OMatrix::from_element_generic(rows, columns, 0.0);
        for k in 0..columns.value() {
            // Takes the parts along the earlier vectors out of `vector`.
            let orthogonal = |mut vector: OVector<f64, R>| {
                for j in 0..k {
                    let along = u.column(j).dot(&vector);
                    vector.axpy(-along, &u.column(j), 1.0);
                }
                vector
            };
            let vector = if self.singular_values[k] > negligible {
                orthogonal(self.scaled.column(k) / self.singular_values[k])
            } else {
                // Any direction at right angles to the others: from the axis farthest from them.
                (0..rows.value())
                    .map(|axis| {
                        orthogonal(OVector::from_fn_generic(
                            rows,
                            nalgebra::Const::<1>,
                            |i, _| f64::from(u8::from(i == axis)),
                        ))
                    })
                    .max_by(|a, b| a.norm_squared().total_cmp(&b.norm_squared()))
                    .expect("has a row")
            };
            u.set_column(k, &vector.normalize());
        }
        u
    }

    /// The smallest `x` among those that bring `a x` closest to `b`. Singular values up to
    /// `tolerance` count as zero.
    pub fn solve(&self, b: &OVector<f64, R>, tolerance: f64) -> OVector<f64, C> {
        let (_, columns) = self.scaled.shape_generic();
        let mut x = OVector::from_element_generic(columns, nalgebra::Const::<1>, 0.0);
        for k in 0..columns.value() {
            let value = self.singular_values[k];
            if value > tolerance {
                x.axpy(
                    self.scaled.column(k).dot(b) / (value * value),
                    &self.v.column(k),
                    1.0,
                );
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
