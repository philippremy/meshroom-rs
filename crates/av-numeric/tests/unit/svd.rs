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
                let residual = &gram * found.v.column(k) - found.v.column(k) * values[k].powi(2);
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
