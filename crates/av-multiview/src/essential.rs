//! Essential matrices from five correspondences (Nistér's solver, as in libmv).

use nalgebra::{Matrix3, SMatrix, SVector, Vector2, Vector3};

use crate::fundamental::epipolar_system;
use crate::linear::{real_eigenvectors, right_singular_vectors};

/// A polynomial in x, y, z of degree up to three, its terms in the order of [`term`].
type Polynomial = [f64; 20];

mod term {
    pub const XXX: usize = 0;
    pub const XXY: usize = 1;
    pub const XYY: usize = 2;
    pub const YYY: usize = 3;
    pub const XXZ: usize = 4;
    pub const XYZ: usize = 5;
    pub const YYZ: usize = 6;
    pub const XZZ: usize = 7;
    pub const YZZ: usize = 8;
    pub const ZZZ: usize = 9;
    pub const XX: usize = 10;
    pub const XY: usize = 11;
    pub const YY: usize = 12;
    pub const XZ: usize = 13;
    pub const YZ: usize = 14;
    pub const ZZ: usize = 15;
    pub const X: usize = 16;
    pub const Y: usize = 17;
    pub const Z: usize = 18;
    pub const ONE: usize = 19;
}
use term::*;

/// The product of two polynomials of degree one.
fn product1(a: &Polynomial, b: &Polynomial) -> Polynomial {
    let mut r = [0.0; 20];
    r[XX] = a[X] * b[X];
    r[XY] = a[X] * b[Y] + a[Y] * b[X];
    r[XZ] = a[X] * b[Z] + a[Z] * b[X];
    r[YY] = a[Y] * b[Y];
    r[YZ] = a[Y] * b[Z] + a[Z] * b[Y];
    r[ZZ] = a[Z] * b[Z];
    r[X] = a[X] * b[ONE] + a[ONE] * b[X];
    r[Y] = a[Y] * b[ONE] + a[ONE] * b[Y];
    r[Z] = a[Z] * b[ONE] + a[ONE] * b[Z];
    r[ONE] = a[ONE] * b[ONE];
    r
}

/// The product of a polynomial of degree two and one of degree one.
fn product2(a: &Polynomial, b: &Polynomial) -> Polynomial {
    let mut r = [0.0; 20];
    r[XXX] = a[XX] * b[X];
    r[XXY] = a[XX] * b[Y] + a[XY] * b[X];
    r[XXZ] = a[XX] * b[Z] + a[XZ] * b[X];
    r[XYY] = a[XY] * b[Y] + a[YY] * b[X];
    r[XYZ] = a[XY] * b[Z] + a[YZ] * b[X] + a[XZ] * b[Y];
    r[XZZ] = a[XZ] * b[Z] + a[ZZ] * b[X];
    r[YYY] = a[YY] * b[Y];
    r[YYZ] = a[YY] * b[Z] + a[YZ] * b[Y];
    r[YZZ] = a[YZ] * b[Z] + a[ZZ] * b[Y];
    r[ZZZ] = a[ZZ] * b[Z];
    r[XX] = a[XX] * b[ONE] + a[X] * b[X];
    r[XY] = a[XY] * b[ONE] + a[X] * b[Y] + a[Y] * b[X];
    r[XZ] = a[XZ] * b[ONE] + a[X] * b[Z] + a[Z] * b[X];
    r[YY] = a[YY] * b[ONE] + a[Y] * b[Y];
    r[YZ] = a[YZ] * b[ONE] + a[Y] * b[Z] + a[Z] * b[Y];
    r[ZZ] = a[ZZ] * b[ONE] + a[Z] * b[Z];
    r[X] = a[X] * b[ONE] + a[ONE] * b[X];
    r[Y] = a[Y] * b[ONE] + a[ONE] * b[Y];
    r[Z] = a[Z] * b[ONE] + a[ONE] * b[Z];
    r[ONE] = a[ONE] * b[ONE];
    r
}

fn combine(a: &Polynomial, b: &Polynomial, scale: f64) -> Polynomial {
    std::array::from_fn(|i| a[i] + scale * b[i])
}

fn sum(terms: [Polynomial; 3]) -> Polynomial {
    std::array::from_fn(|i| terms[0][i] + terms[1][i] + terms[2][i])
}

/// The ten cubic equations an essential matrix satisfies: det E = 0 and
/// 2 E Eᵀ E - trace(E Eᵀ) E = 0, for E = x X + y Y + z Z + W.
fn constraints(basis: &SMatrix<f64, 9, 4>) -> SMatrix<f64, 10, 20> {
    let e: [[Polynomial; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let mut p = [0.0; 20];
            for (column, at) in [X, Y, Z, ONE].into_iter().enumerate() {
                p[at] = basis[(3 * i + j, column)];
            }
            p
        })
    });
    let mut rows = Vec::with_capacity(10);
    let minor = |a: (usize, usize), b: (usize, usize), c: (usize, usize), d: (usize, usize)| {
        combine(
            &product1(&e[a.0][a.1], &e[b.0][b.1]),
            &product1(&e[c.0][c.1], &e[d.0][d.1]),
            -1.0,
        )
    };
    rows.push(sum([
        product2(&minor((0, 1), (1, 2), (0, 2), (1, 1)), &e[2][0]),
        product2(&minor((0, 2), (1, 0), (0, 0), (1, 2)), &e[2][1]),
        product2(&minor((0, 0), (1, 1), (0, 1), (1, 0)), &e[2][2]),
    ]));

    // L = E Eᵀ - trace(E Eᵀ) / 2 I, so that the second equations read L E = 0.
    let mut l: [[Polynomial; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let (i, j) = (i.min(j), i.max(j));
            sum(std::array::from_fn(|k| product1(&e[i][k], &e[j][k])))
        })
    });
    let trace = sum([l[0][0], l[1][1], l[2][2]]).map(|v| 0.5 * v);
    for (i, row) in l.iter_mut().enumerate() {
        row[i] = combine(&row[i], &trace, -1.0);
    }
    let columns: [[Polynomial; 3]; 3] = std::array::from_fn(|j| e.map(|row| row[j]));
    for l_row in &l {
        for column in &columns {
            rows.push(sum(std::array::from_fn(|k| {
                product2(&l_row[k], &column[k])
            })));
        }
    }
    SMatrix::from_fn(|i, j| rows[i][j])
}

/// Up to ten essential matrices from five or more correspondences in camera coordinates.
pub fn five_points(x: &[Vector2<f64>], y: &[Vector2<f64>], models: &mut Vec<Matrix3<f64>>) {
    let homogeneous = |points: &[Vector2<f64>]| -> Vec<Vector3<f64>> {
        points.iter().map(|p| Vector3::new(p.x, p.y, 1.0)).collect()
    };
    five_points_rays(&homogeneous(x), &homogeneous(y), models);
}

/// Up to ten essential matrices from five or more correspondences given as rays from each
/// camera, with `yᵀ E x = 0`.
pub fn five_points_rays(x: &[Vector3<f64>], y: &[Vector3<f64>], models: &mut Vec<Matrix3<f64>>) {
    let system = epipolar_system(x, y, None);
    let Some(v) = right_singular_vectors(system) else {
        return;
    };
    let basis: SMatrix<f64, 9, 4> = v.fixed_view::<9, 4>(0, 5).into_owned();
    let equations = constraints(&basis);

    // Gauss-Jordan elimination of the cubic terms.
    let cubic: SMatrix<f64, 10, 10> = equations.fixed_view::<10, 10>(0, 0).into_owned();
    let rest: SMatrix<f64, 10, 10> = equations.fixed_view::<10, 10>(0, 10).into_owned();
    let Some(b) = cubic.full_piv_lu().solve(&rest) else {
        return;
    };
    let mut action = SMatrix::<f64, 10, 10>::zeros();
    for (to, from) in [(0, 0), (1, 1), (2, 2), (3, 4), (4, 5), (5, 7)] {
        action.set_row(to, &b.row(from));
    }
    for (row, column) in [(6, 0), (7, 1), (8, 3), (9, 6)] {
        action[(row, column)] = -1.0;
    }
    for (_, vector) in real_eigenvectors(&action) {
        let tail: SVector<f64, 4> = vector.fixed_rows::<4>(6).into_owned();
        let e = basis * tail;
        models.push(Matrix3::from_fn(|i, j| e[3 * i + j]));
    }
}
