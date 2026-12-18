//! Fundamental matrices from point correspondences.

use nalgebra::{DMatrix, Matrix3, SMatrix, SVector, Vector2, Vector3};

use crate::linear::right_singular_vectors;
use crate::polynomial::solve_cubic;

/// One row per correspondence of the linear system `y' F x = 0`, `F` row by row.
pub(crate) fn epipolar_system(
    x: &[Vector3<f64>],
    y: &[Vector3<f64>],
    weights: Option<&[f64]>,
) -> DMatrix<f64> {
    DMatrix::from_fn(x.len(), 9, |row, column| {
        let weight = weights.map_or(1.0, |w| w[row]);
        y[row][column / 3] * x[row][column % 3] * weight
    })
}

fn homogeneous(points: &[Vector2<f64>]) -> Vec<Vector3<f64>> {
    points.iter().map(|p| Vector3::new(p.x, p.y, 1.0)).collect()
}

fn matrix(vectors: &SMatrix<f64, 9, 9>, column: usize) -> Matrix3<f64> {
    Matrix3::from_fn(|i, j| vectors[(3 * i + j, column)])
}

/// The singular matrices in the plane spanned by the two null vectors of the system.
fn from_null_space(x: &[Vector3<f64>], y: &[Vector3<f64>], models: &mut Vec<Matrix3<f64>>) {
    let Some(v) = right_singular_vectors(epipolar_system(x, y, None)) else {
        return;
    };
    let (f1, f2) = (matrix(&v, 8), matrix(&v, 7));
    // det(f1 + t f2), whose coefficients are determinants of columns taken from each.
    let mixed = |from_second: [bool; 3]| {
        Matrix3::from_fn(|i, j| {
            if from_second[j] {
                f2[(i, j)]
            } else {
                f1[(i, j)]
            }
        })
        .determinant()
    };
    let coefficients = [
        f1.determinant(),
        mixed([true, false, false]) + mixed([false, true, false]) + mixed([false, false, true]),
        mixed([false, true, true]) + mixed([true, false, true]) + mixed([true, true, false]),
        f2.determinant(),
    ];
    let mut roots = [0.0; 3];
    let count = solve_cubic(coefficients, &mut roots);
    models.extend(roots[..count].iter().map(|&t| f1 + f2 * t));
}

/// Up to three matrices from seven or more correspondences.
pub fn seven_points(x: &[Vector2<f64>], y: &[Vector2<f64>], models: &mut Vec<Matrix3<f64>>) {
    from_null_space(&homogeneous(x), &homogeneous(y), models);
}

/// [`seven_points`] on rays rather than image points.
pub fn seven_points_spherical(
    x: &[Vector3<f64>],
    y: &[Vector3<f64>],
    models: &mut Vec<Matrix3<f64>>,
) {
    from_null_space(x, y, models);
}

/// The least squares matrix of eight or more correspondences; of rank two if there are more
/// than eight.
pub fn eight_points(
    x: &[Vector2<f64>],
    y: &[Vector2<f64>],
    weights: Option<&[f64]>,
    models: &mut Vec<Matrix3<f64>>,
) {
    let system = epipolar_system(&homogeneous(x), &homogeneous(y), weights);
    let Some(v) = right_singular_vectors(system) else {
        return;
    };
    let mut f = matrix(&v, 8);
    if x.len() > 8 {
        let Some(svd) = f.try_svd(true, true, f64::EPSILON, 500) else {
            return;
        };
        let (Some(u), Some(v_t)) = (svd.u, svd.v_t) else {
            return;
        };
        let mut values = svd.singular_values;
        values[2] = 0.0;
        f = u * Matrix3::from_diagonal(&values) * v_t;
    }
    models.push(f);
}

/// Brings `m` to reduced column echelon form, row by row.
fn column_echelon_form(m: &mut SMatrix<f64, 20, 10>, tolerance: f64) {
    let (rows, columns) = m.shape();
    let (mut i, mut j) = (0, 0);
    while i < columns && j < rows {
        let mut pivot = f64::MIN_POSITIVE;
        let mut column = i;
        for k in i..columns {
            if m[(j, k)].abs() > pivot {
                pivot = m[(j, k)].abs();
                column = k;
            }
        }
        if pivot < tolerance {
            for k in i..columns {
                m[(j, k)] = 0.0;
            }
            j += 1;
            continue;
        }
        if column != i {
            for row in j..rows {
                m.swap((row, i), (row, column));
            }
        }
        let scale = m[(j, i)];
        for row in j + 1..rows {
            m[(row, i)] /= scale;
        }
        m[(j, i)] = 1.0;
        for k in (0..columns).filter(|&k| k != i) {
            let factor = m[(j, k)];
            for row in j..rows {
                m[(row, k)] -= factor * m[(row, i)];
            }
        }
        i += 1;
        j += 1;
    }
}

/// The solutions (l1, l2) of the ten point problem from its 29 coefficients (Kukelova et al.,
/// "Efficient Solution to the Epipolar Geometry for Radially Distorted Camera Pairs").
fn distortion_pairs(p: &[f64; 29]) -> Vec<(f64, f64)> {
    // Each of the 36 coefficients is a sum of products of two parameters.
    #[rustfmt::skip]
    const TERMS: [&[(i8, usize, usize)]; 36] = [
        &[(1, 0, 14), (-1, 4, 10)],
        &[(1, 0, 16), (1, 2, 14), (-1, 4, 12), (-1, 6, 10)],
        &[(1, 2, 18), (-1, 8, 12)],
        &[(1, 1, 15), (-1, 5, 11)],
        &[(1, 1, 17), (1, 3, 15), (-1, 5, 13), (-1, 7, 11)],
        &[(1, 0, 15), (1, 1, 14), (-1, 4, 11), (-1, 5, 10)],
        &[(1, 0, 17), (1, 1, 16), (1, 2, 15), (1, 3, 14), (-1, 4, 13), (-1, 5, 12), (-1, 6, 11), (-1, 7, 10)],
        &[(1, 0, 18), (1, 2, 16), (-1, 6, 12), (-1, 8, 10)],
        &[(1, 0, 19), (1, 1, 18), (1, 2, 17), (1, 3, 16), (-1, 6, 13), (-1, 7, 12), (-1, 8, 11), (-1, 9, 10)],
        &[(1, 2, 19), (1, 3, 18), (-1, 8, 13), (-1, 9, 12)],
        &[(1, 1, 19), (1, 3, 17), (-1, 7, 13), (-1, 9, 11)],
        &[(1, 3, 19), (-1, 9, 13)],
        &[(1, 0, 23), (-1, 4, 20)],
        &[(1, 1, 23), (1, 0, 25), (-1, 4, 21), (-1, 5, 20)],
        &[(1, 2, 24), (-1, 8, 20)],
        &[(1, 3, 24), (1, 2, 27), (-1, 8, 21), (-1, 9, 20)],
        &[(1, 1, 26), (-1, 5, 22)],
        &[(1, 0, 24), (1, 2, 23), (-1, 6, 20)],
        &[(1, 0, 26), (1, 1, 25), (-1, 4, 22), (-1, 5, 21)],
        &[(1, 1, 24), (1, 3, 23), (1, 0, 27), (1, 2, 25), (-1, 6, 21), (-1, 7, 20)],
        &[(1, 0, 28), (1, 1, 27), (1, 2, 26), (1, 3, 25), (-1, 6, 22), (-1, 7, 21)],
        &[(1, 2, 28), (1, 3, 27), (-1, 8, 22), (-1, 9, 21)],
        &[(1, 1, 28), (1, 3, 26), (-1, 7, 22)],
        &[(1, 3, 28), (-1, 9, 22)],
        &[(1, 10, 23), (-1, 14, 20)],
        &[(1, 11, 23), (1, 10, 25), (-1, 14, 21), (-1, 15, 20)],
        &[(1, 12, 24), (-1, 18, 20)],
        &[(1, 13, 24), (1, 12, 27), (-1, 18, 21), (-1, 19, 20)],
        &[(1, 11, 26), (-1, 15, 22)],
        &[(1, 10, 24), (1, 12, 23), (-1, 16, 20)],
        &[(1, 10, 26), (1, 11, 25), (-1, 14, 22), (-1, 15, 21)],
        &[(1, 11, 24), (1, 13, 23), (1, 10, 27), (1, 12, 25), (-1, 16, 21), (-1, 17, 20)],
        &[(1, 10, 28), (1, 11, 27), (1, 12, 26), (1, 13, 25), (-1, 16, 22), (-1, 17, 21)],
        &[(1, 12, 28), (1, 13, 27), (-1, 18, 22), (-1, 19, 21)],
        &[(1, 11, 28), (1, 13, 26), (-1, 17, 22)],
        &[(1, 13, 28), (-1, 19, 22)],
    ];
    // Where each coefficient goes in the 20 x 10 matrix, column by column.
    #[rustfmt::skip]
    const PLACES: [&[usize]; 36] = [
        &[0, 61, 82, 144], &[2, 64, 85, 148], &[9, 72, 93, 156], &[3, 66, 87, 150],
        &[7, 70, 91, 154], &[1, 63, 84, 147], &[4, 67, 88, 151], &[5, 68, 89, 152],
        &[8, 71, 92, 155], &[12, 75, 96, 158], &[11, 74, 95, 157], &[15, 77, 98, 159],
        &[20, 102, 165], &[21, 104, 168], &[25, 109, 173], &[28, 112, 176],
        &[26, 110, 174], &[22, 105, 169], &[23, 107, 171], &[24, 108, 172],
        &[27, 111, 175], &[31, 115, 178], &[30, 114, 177], &[34, 117, 179],
        &[40, 122, 185], &[41, 124, 188], &[45, 129, 193], &[48, 132, 196],
        &[46, 130, 194], &[42, 125, 189], &[43, 127, 191], &[44, 128, 192],
        &[47, 131, 195], &[51, 135, 198], &[50, 134, 197], &[54, 137, 199],
    ];

    let mut m = SMatrix::<f64, 20, 10>::zeros();
    for (terms, places) in TERMS.iter().zip(PLACES) {
        let value: f64 = terms
            .iter()
            .map(|&(sign, a, b)| f64::from(sign) * p[a] * p[b])
            .sum();
        for &place in places {
            m[place] = value;
        }
    }
    column_echelon_form(&mut m, 1e-16);

    let mut action = SMatrix::<f64, 10, 10>::zeros();
    for (row, column) in [(0, 2), (1, 4), (2, 5), (3, 7), (4, 8), (5, 9)] {
        action[(row, column)] = 1.0;
    }
    for (row, source) in [(6, 9), (7, 8), (8, 7), (9, 6)] {
        for column in 0..10 {
            action[(row, column)] = -m[(19 - column, source)];
        }
    }
    crate::linear::real_eigenvectors(&action)
        .into_iter()
        .map(|(_, v)| (v[2] / v[0], v[1] / v[0]))
        .collect()
}

/// Matrices from ten correspondences between images with unknown radial distortion, around
/// the origin. The distortion itself is solved for and dropped, as upstream drops it.
pub fn ten_points(x: &[Vector2<f64>], y: &[Vector2<f64>], models: &mut Vec<Matrix3<f64>>) {
    debug_assert!(x.len() >= 10);
    let a = SMatrix::<f64, 10, 16>::from_fn(|row, column| {
        let (p, q) = (x[row], y[row]);
        let z1 = p.x * p.x + p.y * p.y;
        let z2 = q.x * q.x + q.y * q.y;
        [
            p.x * q.x,
            p.x * q.y,
            p.y * q.x,
            p.y * q.y,
            q.x * z1,
            q.x,
            q.y * z1,
            q.y,
            p.x * z2,
            p.x,
            p.y * z2,
            p.y,
            z1 * z2,
            z1,
            z2,
            1.0,
        ][column]
    });
    let left: SMatrix<f64, 10, 10> = a.fixed_view::<10, 10>(0, 0).into_owned();
    let right: SMatrix<f64, 10, 6> = a.fixed_view::<10, 6>(0, 10).into_owned();
    let Some(mr) = left.lu().solve(&right) else {
        return;
    };
    let r = |i: usize, j: usize| mr[(i, j)];
    let params = [
        r(5, 0),
        r(5, 1),
        -r(4, 0),
        -r(4, 1),
        r(5, 2),
        r(5, 3),
        r(5, 4) - r(4, 2),
        r(5, 5) - r(4, 3),
        -r(4, 4),
        -r(4, 5),
        r(7, 0),
        r(7, 1),
        -r(6, 0),
        -r(6, 1),
        r(7, 2),
        r(7, 3),
        r(7, 4) - r(6, 2),
        r(7, 5) - r(6, 3),
        -r(6, 4),
        -r(6, 5),
        r(9, 0),
        r(9, 1) - r(8, 0),
        -r(8, 1),
        r(9, 2),
        r(9, 4),
        r(9, 3) - r(8, 2),
        -r(8, 3),
        r(9, 5) - r(8, 4),
        -r(8, 5),
    ];
    let b: [f64; 10] = std::array::from_fn(|i| params[i]);

    for (l1, l2) in distortion_pairs(&params) {
        let l1l2 = l1 * l2;
        let m1 = [l1l2, l1, l2, 1.0];
        let m2 = SVector::<f64, 6>::from([l1l2 * l1, l1 * l1, l1l2, l1, l2, 1.0]);
        let numerator: f64 = (0..6).map(|i| b[4 + i] * m2[i]).sum();
        let denominator: f64 = (0..4).map(|i| b[i] * m1[i]).sum();
        let f23 = -numerator / denominator;
        let m3 = SVector::<f64, 6>::from([l2 * f23, f23, l1l2, l1, l2, 1.0]);
        let entry = |row: usize| -(0..6).map(|i| m3[i] * r(row, i)).sum::<f64>();
        // Upstream lays these out as the transpose.
        let f = Matrix3::new(
            entry(0),
            entry(2),
            entry(5),
            entry(1),
            entry(3),
            entry(7),
            entry(9),
            f23,
            1.0,
        );
        if f.iter().all(|v| v.is_finite()) {
            models.push(f);
        }
    }
}
