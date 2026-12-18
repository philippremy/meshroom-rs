//! `mathop.c` and `mathop.h`: VLFeat's approximations and small solvers.

use std::f64::consts::PI;
use std::sync::LazyLock;

/// `vl_fast_atan2_f`.
fn fast_atan2(y: f32, x: f32) -> f32 {
    const C3: f32 = 0.1821;
    const C1: f32 = 0.9675;
    let abs_y = y.abs() + f32::EPSILON;
    let (r, base) = if x >= 0.0 {
        ((x - abs_y) / (x + abs_y), (PI / 4.0) as f32)
    } else {
        ((x + abs_y) / (abs_y - x), (3.0 * PI / 4.0) as f32)
    };
    let angle = (C3 * r).mul_add(r, -C1).mul_add(r, base);
    if y < 0.0 { -angle } else { angle }
}

/// `vl_fast_sqrt_f`: Quake's inverse square root with two Newton steps.
pub(super) fn fast_sqrt(x: f32) -> f32 {
    if f64::from(x) < 1e-8 {
        return 0.0;
    }
    let half = 0.5 * x;
    let mut inverse = f32::from_bits((0x5f37_59df - (x.to_bits() as i32 >> 1)) as u32);
    for _ in 0..2 {
        inverse *= (-(half * inverse)).mul_add(inverse, 1.5);
    }
    x * inverse
}

/// `vl_mod_2pi_f`.
pub(super) fn mod_2pi(mut x: f32) -> f32 {
    const TURN: f32 = (2.0 * PI) as f32;
    while x > TURN {
        x -= TURN;
    }
    while x < 0.0 {
        x += TURN;
    }
    x
}

/// Modulus and angle (in `0..=2π`) of a gradient.
pub(super) fn polar(x: f32, y: f32) -> [f32; 2] {
    let modulus = fast_sqrt(x.mul_add(x, y * y));
    let angle = mod_2pi((f64::from(fast_atan2(y, x)) + 2.0 * PI) as f32);
    [modulus, angle]
}

const EXP_STEPS: usize = 256;
const EXP_MAX: f64 = 25.0;

static EXP_TABLE: LazyLock<[f64; EXP_STEPS + 1]> =
    LazyLock::new(|| std::array::from_fn(|k| (-(k as f64) * (EXP_MAX / EXP_STEPS as f64)).exp()));

/// `fast_expn`: `exp(-x)` for `x >= 0`, interpolated from a table.
pub(super) fn fast_expn(x: f64) -> f64 {
    if x > EXP_MAX {
        return 0.0;
    }
    let x = x * (EXP_STEPS as f64 / EXP_MAX);
    let i = x.floor() as usize;
    let r = x - i as f64;
    let a = EXP_TABLE[i];
    // Upstream reads one past the table at x == 25, where r is 0.
    let b = EXP_TABLE[(i + 1).min(EXP_STEPS)];
    r.mul_add(b - a, a)
}

/// Gaussian elimination with partial pivoting of an `N`×`N` system, `a` by columns.
/// `None` if a pivot is smaller than `tolerance`.
pub(super) fn solve<const N: usize>(
    mut a: [[f64; N]; N],
    mut b: [f64; N],
    tolerance: f64,
) -> Option<[f64; N]> {
    for j in 0..N {
        let mut pivot = 0.0;
        let mut largest = 0.0;
        let mut row = j;
        for (i, &value) in a[j].iter().enumerate().skip(j) {
            if value.abs() > largest {
                (pivot, largest, row) = (value, value.abs(), i);
            }
        }
        if largest < tolerance {
            return None;
        }
        for column in &mut a[j..] {
            column.swap(row, j);
            column[j] /= pivot;
        }
        b.swap(row, j);
        b[j] /= pivot;
        for i in j + 1..N {
            let factor = a[j][i];
            for column in &mut a[j..] {
                column[i] = (-factor).mul_add(column[j], column[i]);
            }
            b[i] = (-factor).mul_add(b[j], b[i]);
        }
    }
    for j in (1..N).rev() {
        let x = b[j];
        for i in (0..j).rev() {
            b[i] = (-x).mul_add(a[j][i], b[i]);
        }
    }
    Some(b)
}

/// The singular value decomposition of a 2×2 matrix (by columns), `vl_svd2`.
pub(super) struct Svd2 {
    /// Larger singular value first. Either may be negative.
    pub s: [f64; 2],
    /// By columns.
    pub u: [f64; 4],
    /// By columns.
    pub v: [f64; 4],
}

pub(super) fn svd2([m11, m21, m12, m22]: [f64; 4]) -> Svd2 {
    let norm = m11.mul_add(m11, m21 * m21).sqrt();
    let cu1 = m11 / norm;
    let su1 = m21 / norm;
    let f = cu1.mul_add(m11, su1 * m21);
    let g = cu1.mul_add(m12, su1 * m22);
    let h = (-su1).mul_add(m12, cu1 * m22);
    let Lasv2 {
        s,
        cv: cv2,
        sv: sv2,
        cu: cu2,
        su: su2,
    } = lasv2(f, g, h);
    Svd2 {
        s,
        u: [
            cu2.mul_add(cu1, -(su2 * su1)),
            su2.mul_add(cu1, cu2 * su1),
            (-cu2).mul_add(su1, -(su2 * cu1)),
            (-su2).mul_add(su1, cu2 * cu1),
        ],
        v: [cv2, sv2, -sv2, cv2],
    }
}

struct Lasv2 {
    s: [f64; 2],
    cv: f64,
    sv: f64,
    cu: f64,
    su: f64,
}

/// LAPACK's `dlasv2`: the SVD of the upper triangular `[f g; 0 h]`.
fn lasv2(f: f64, g: f64, h: f64) -> Lasv2 {
    let sign = |x: f64| if x < 0.0 { -1 } else { 1 };
    let (mut ft, gt, mut ht) = (f, g, h);
    let (mut fa, ga, mut ha) = (f.abs(), g.abs(), h.abs());
    // Which of f, g, h is the largest in magnitude.
    let mut largest = 1;
    let swap = fa < ha;
    if swap {
        largest = 3;
        std::mem::swap(&mut ft, &mut ht);
        std::mem::swap(&mut fa, &mut ha);
    }

    let (mut smin, mut smax);
    let (cut, sut, cvt, svt);
    if ga == 0.0 {
        (smin, smax) = (ha, fa);
        (cut, sut, cvt, svt) = (1.0, 0.0, 1.0, 0.0);
    } else {
        let mut g_is_huge = false;
        if ga > fa {
            largest = 2;
            g_is_huge = fa / ga < f64::EPSILON;
        }
        if g_is_huge {
            smax = ga;
            smin = if ha > 1.0 {
                fa / (ga / ha)
            } else {
                (fa / ga) * ha
            };
            (cut, sut, cvt, svt) = (1.0, ht / gt, 1.0, ft / gt);
        } else {
            let fmh = fa - ha;
            let d = if fmh == fa { 1.0 } else { fmh / fa };
            let q = gt / ft;
            let mut s = 2.0 - d;
            let dd = d * d;
            let qq = q * q;
            let ss = s * s;
            let spq = (ss + qq).sqrt();
            let dpq = if d == 0.0 { q.abs() } else { (dd + qq).sqrt() };
            let a = 0.5 * (spq + dpq);
            smin = ha / a;
            smax = fa * a;
            let tmp = if qq != 0.0 {
                (q / (spq + s) + q / (dpq + d)) * (1.0 + a)
            } else if d == 0.0 {
                f64::from(sign(ft) * 2 * sign(gt))
            } else {
                gt / (f64::from(sign(ft)) * fmh) + q / s
            };
            let tt = tmp.mul_add(tmp, 4.0).sqrt();
            let cv = 2.0 / tt;
            let sv = tmp / tt;
            cut = sv.mul_add(q, cv) / a;
            s = (ht / ft) * sv / a;
            (sut, cvt, svt) = (s, cv, sv);
        }
    }

    let (cu, su, cv, sv) = if swap {
        (svt, cvt, sut, cut)
    } else {
        (cut, sut, cvt, svt)
    };
    let sign_of_max = match largest {
        1 => sign(cv) * sign(cu) * sign(f),
        2 => sign(sv) * sign(cu) * sign(g),
        _ => sign(sv) * sign(su) * sign(h),
    };
    smax *= f64::from(sign(f64::from(sign_of_max)));
    smin *= f64::from(sign(f64::from(sign_of_max * sign(f) * sign(h))));
    Lasv2 {
        s: [smax, smin],
        cv,
        sv,
        cu,
        su,
    }
}
