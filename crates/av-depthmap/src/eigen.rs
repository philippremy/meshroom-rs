//! The eigen decomposition of a symmetric 3x3 matrix, after upstream's `sycl/eig33.hpp`
//! (JAMA's `tred2` and `tql2`). Matrices are row by row in nine values.

use cubecl::prelude::*;

use crate::math::hypot;

/// 2^-23, `f32`'s precision.
const EPSILON: f32 = 1.192_092_9e-7;
/// Far more than a 3x3 matrix needs; only keeps a device from looping forever.
const MAX_ITERATIONS: u32 = 30;

/// Householder reduction to tridiagonal form.
#[cube]
fn tred2(v: &mut Array<f32>, d: &mut Array<f32>, e: &mut Array<f32>) {
    for j in 0..3usize {
        d[j] = v[6 + j];
    }
    let mut i = 2usize;
    while i > 0 {
        // Scale to avoid under- and overflow.
        let mut scale = 0.0f32;
        let mut h = 0.0f32;
        for k in 0..i {
            scale += d[k].abs();
        }
        if scale == 0.0 {
            e[i] = d[i - 1];
            for j in 0..i {
                d[j] = v[(i - 1) * 3 + j];
                v[i * 3 + j] = 0.0;
                v[j * 3 + i] = 0.0;
            }
        } else {
            for k in 0..i {
                d[k] /= scale;
                h += d[k] * d[k];
            }
            let mut f = d[i - 1];
            let mut g = h.sqrt();
            if f > 0.0 {
                g = -g;
            }
            e[i] = scale * g;
            h -= f * g;
            d[i - 1] = f - g;
            for j in 0..i {
                e[j] = 0.0;
            }
            // The similarity transformation of the remaining columns.
            for j in 0..i {
                f = d[j];
                v[j * 3 + i] = f;
                g = e[j] + v[j * 3 + j] * f;
                let mut k = j + 1;
                while k < i {
                    g += v[k * 3 + j] * d[k];
                    e[k] += v[k * 3 + j] * f;
                    k += 1;
                }
                e[j] = g;
            }
            f = 0.0;
            for j in 0..i {
                e[j] /= h;
                f += e[j] * d[j];
            }
            let hh = f / (h + h);
            for j in 0..i {
                e[j] -= hh * d[j];
            }
            for j in 0..i {
                f = d[j];
                g = e[j];
                let mut k = j;
                while k < i {
                    v[k * 3 + j] -= f * e[k] + g * d[k];
                    k += 1;
                }
                d[j] = v[(i - 1) * 3 + j];
                v[i * 3 + j] = 0.0;
            }
        }
        d[i] = h;
        i -= 1;
    }
    // Accumulate the transformations.
    for i in 0..2usize {
        v[6 + i] = v[i * 3 + i];
        v[i * 3 + i] = 1.0;
        let h = d[i + 1];
        if h != 0.0 {
            for k in 0..i + 1 {
                d[k] = v[k * 3 + i + 1] / h;
            }
            for j in 0..i + 1 {
                let mut g = 0.0f32;
                for k in 0..i + 1 {
                    g += v[k * 3 + i + 1] * v[k * 3 + j];
                }
                for k in 0..i + 1 {
                    v[k * 3 + j] -= g * d[k];
                }
            }
        }
        for k in 0..i + 1 {
            v[k * 3 + i + 1] = 0.0;
        }
    }
    for j in 0..3usize {
        d[j] = v[6 + j];
        v[6 + j] = 0.0;
    }
    v[8] = 1.0;
    e[0] = 0.0;
}

/// The QL algorithm on the tridiagonal form.
#[cube]
fn tql2(v: &mut Array<f32>, d: &mut Array<f32>, e: &mut Array<f32>) {
    for i in 1..3usize {
        e[i - 1] = e[i];
    }
    e[2] = 0.0;
    let mut f = 0.0f32;
    let mut tst1 = 0.0f32;
    for l in 0..3usize {
        // Find a small subdiagonal element.
        tst1 = f32::max(tst1, d[l].abs() + e[l].abs());
        let mut m = l;
        while m < 3 {
            if e[m].abs() <= EPSILON * tst1 {
                break;
            }
            m += 1;
        }
        // If m == l, d[l] is an eigenvalue; otherwise iterate.
        if m > l {
            let mut iteration = 0u32;
            loop {
                iteration += 1;
                // The implicit shift.
                let g = d[l];
                let mut p = (d[l + 1] - g) / (2.0 * e[l]);
                let mut r = hypot(p, 1.0);
                if p < 0.0 {
                    r = -r;
                }
                d[l] = e[l] / (p + r);
                d[l + 1] = e[l] * (p + r);
                let dl1 = d[l + 1];
                let mut h = g - d[l];
                let mut i = l + 2;
                while i < 3 {
                    d[i] -= h;
                    i += 1;
                }
                f += h;
                // The implicit QL transformation.
                p = d[m];
                let mut c = 1.0f32;
                let mut c2 = 1.0f32;
                let mut c3 = 1.0f32;
                let el1 = e[l + 1];
                let mut s = 0.0f32;
                let mut s2 = 0.0f32;
                let mut i = m;
                while i > l {
                    i -= 1;
                    c3 = c2;
                    c2 = c;
                    s2 = s;
                    let g = c * e[i];
                    h = c * p;
                    r = hypot(p, e[i]);
                    e[i + 1] = s * r;
                    s = e[i] / r;
                    c = p / r;
                    p = c * d[i] - s * g;
                    d[i + 1] = h + s * (c * g + s * d[i]);
                    // Accumulate the transformation.
                    for k in 0..3usize {
                        h = v[k * 3 + i + 1];
                        v[k * 3 + i + 1] = s * v[k * 3 + i] + c * h;
                        v[k * 3 + i] = c * v[k * 3 + i] - s * h;
                    }
                }
                p = -s * s2 * c3 * el1 * e[l] / dl1;
                e[l] = s * p;
                d[l] = c * p;
                if iteration >= MAX_ITERATIONS || e[l].abs() <= EPSILON * tst1 {
                    break;
                }
            }
        }
        d[l] += f;
        e[l] = 0.0;
    }
    // Sort by eigenvalue, smallest first.
    for i in 0..2usize {
        let mut k = i;
        let mut p = d[i];
        let mut j = i + 1;
        while j < 3 {
            if d[j] < p {
                k = j;
                p = d[j];
            }
            j += 1;
        }
        if k != i {
            d[k] = d[i];
            d[i] = p;
            for j in 0..3usize {
                let swapped = v[j * 3 + i];
                v[j * 3 + i] = v[j * 3 + k];
                v[j * 3 + k] = swapped;
            }
        }
    }
}

/// Replaces the symmetric `v` by its eigenvectors, one per column, and puts the eigenvalues in
/// `d`, smallest first.
#[cube]
pub(crate) fn decompose(v: &mut Array<f32>, d: &mut Array<f32>) {
    let mut e = Array::<f32>::new(3usize);
    tred2(v, d, &mut e);
    tql2(v, d, &mut e);
}
