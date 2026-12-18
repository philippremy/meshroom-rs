//! Real roots of a cubic, after the GSL, as upstream computes them.

use std::f64::consts::PI;

/// The real roots of `c[0] + c[1] x + c[2] x² + c[3] x³`. Returns how many of `roots` are
/// set.
pub(crate) fn solve_cubic(c: [f64; 4], roots: &mut [f64; 3]) -> usize {
    if c[3] == 0.0 {
        return solve_quadratic([c[0], c[1], c[2]], roots);
    }
    let (a, b, c) = (c[2] / c[3], c[1] / c[3], c[0] / c[3]);
    let q = a * a - 3.0 * b;
    let r = 2.0 * a * a * a - 9.0 * a * b + 27.0 * c;
    let big_q = q / 9.0;
    let big_r = r / 54.0;
    let q3 = big_q * big_q * big_q;
    let r2 = big_r * big_r;
    let cr2 = 729.0 * r * r;
    let cq3 = 2916.0 * q * q * q;

    if big_r == 0.0 && big_q == 0.0 {
        *roots = [-a / 3.0; 3];
        3
    } else if cr2 == cq3 {
        let sq = big_q.sqrt();
        *roots = if big_r > 0.0 {
            [-2.0 * sq - a / 3.0, sq - a / 3.0, sq - a / 3.0]
        } else {
            [-sq - a / 3.0, -sq - a / 3.0, 2.0 * sq - a / 3.0]
        };
        3
    } else if cr2 < cq3 {
        let sq = big_q.sqrt();
        let theta = (big_r / (sq * sq * sq)).acos();
        let norm = -2.0 * sq;
        *roots = [
            norm * (theta / 3.0).cos() - a / 3.0,
            norm * ((theta + 2.0 * PI) / 3.0).cos() - a / 3.0,
            norm * ((theta - 2.0 * PI) / 3.0).cos() - a / 3.0,
        ];
        roots.sort_by(f64::total_cmp);
        3
    } else {
        let sign = if big_r >= 0.0 { 1.0 } else { -1.0 };
        let big_a = -sign * (big_r.abs() + (r2 - q3).sqrt()).powf(1.0 / 3.0);
        let big_b = big_q / big_a;
        roots[0] = big_a + big_b - a / 3.0;
        1
    }
}

fn solve_quadratic(c: [f64; 3], roots: &mut [f64; 3]) -> usize {
    let [c, b, a] = c;
    if a == 0.0 {
        if b == 0.0 {
            return 0;
        }
        roots[0] = -c / b;
        return 1;
    }
    let discriminant = b * b - 4.0 * a * c;
    if discriminant < 0.0 {
        return 0;
    }
    // Avoids subtracting nearly equal numbers.
    let q = -0.5 * (b + discriminant.sqrt().copysign(b));
    roots[0] = q / a;
    roots[1] = if q == 0.0 { 0.0 } else { c / q };
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_roots() {
        let mut roots = [0.0; 3];
        // (x - 1)(x - 2)(x - 3)
        assert_eq!(solve_cubic([-6.0, 11.0, -6.0, 1.0], &mut roots), 3);
        for (found, expected) in roots.iter().zip([1.0, 2.0, 3.0]) {
            assert!((found - expected).abs() < 1e-12);
        }
        // (x - 2)(x² + 1)
        assert_eq!(solve_cubic([-2.0, 1.0, -2.0, 1.0], &mut roots), 1);
        assert!((roots[0] - 2.0).abs() < 1e-12);
        // x (x - 1)(x - 2): upstream finds no root when the constant term is zero.
        assert_eq!(solve_cubic([0.0, 2.0, -3.0, 1.0], &mut roots), 3);
        // (x - 1)(x - 3), without a cubic term.
        assert_eq!(solve_cubic([3.0, -4.0, 1.0, 0.0], &mut roots), 2);
    }
}
