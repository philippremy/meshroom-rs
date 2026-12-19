//! Ceres's Armijo line search with cubic interpolation, which it runs along every step of a
//! problem with bounds.

use faer::Mat;

const SUFFICIENT_DECREASE: f64 = 1e-4;
/// The next step size is at least and at most these parts of the last.
const SHORTEST: f64 = 1e-3;
const LONGEST: f64 = 0.6;
const MIN_STEP: f64 = 1e-9;
const MAX_ITERATIONS: usize = 20;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sample {
    pub x: f64,
    /// Not finite if the cost cannot be had there.
    pub value: f64,
    /// The derivative along the line.
    pub gradient: Option<f64>,
}

/// The first step size from 1 down that decreases the cost enough, and the value there, or
/// `None`. `function` gives the value at a step size, `gradient` the derivative there: it is
/// only asked for where needed.
pub(crate) fn armijo(
    initial: Sample,
    initial_gradient: f64,
    largest_direction: f64,
    mut function: impl FnMut(f64) -> f64,
    mut gradient: impl FnMut(f64) -> Option<f64>,
) -> Option<(f64, f64)> {
    let mut current = Sample {
        x: 1.0,
        value: function(1.0),
        gradient: None,
    };
    let mut previous: Option<Sample> = None;
    let mut iterations = 0;
    while !current.value.is_finite()
        || current.value > initial.value + SUFFICIENT_DECREASE * initial_gradient * current.x
    {
        iterations += 1;
        if iterations >= MAX_ITERATIONS {
            return None;
        }
        let (lowest, highest) = (SHORTEST * current.x, LONGEST * current.x);
        let next = if current.value.is_finite() {
            current.gradient = gradient(current.x);
            let mut samples = vec![initial, current];
            samples.extend(previous.filter(|p| p.value.is_finite()));
            minimize(&samples, lowest, highest)
        } else {
            (current.x * 0.5).max(lowest).min(highest)
        };
        if next * largest_direction < MIN_STEP {
            return None;
        }
        previous = Some(current);
        current = Sample {
            x: next,
            value: function(next),
            gradient: None,
        };
    }
    Some((current.x, current.value))
}

/// The value of a polynomial, its highest coefficient first.
fn value(polynomial: &[f64], x: f64) -> f64 {
    polynomial.iter().fold(0.0, |sum, &c| sum * x + c)
}

/// The polynomial of lowest degree through the values and derivatives of the samples, by
/// Gaussian elimination with full pivoting.
fn interpolate(samples: &[Sample]) -> Vec<f64> {
    let n: usize = samples
        .iter()
        .map(|s| 1 + usize::from(s.gradient.is_some()))
        .sum();
    let degree = n - 1;
    let mut a = vec![vec![0.0; n + 1]; n];
    let mut row = 0;
    for sample in samples {
        for (j, to) in a[row][..n].iter_mut().enumerate() {
            *to = sample.x.powi((degree - j) as i32);
        }
        a[row][n] = sample.value;
        row += 1;
        if let Some(gradient) = sample.gradient {
            for (j, to) in a[row][..degree].iter_mut().enumerate() {
                *to = (degree - j) as f64 * sample.x.powi((degree - j - 1) as i32);
            }
            a[row][n] = gradient;
            row += 1;
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    let mut rank = n;
    for k in 0..n {
        let (mut best, mut at) = (0.0, (k, k));
        for (i, row) in a.iter().enumerate().skip(k) {
            for (j, v) in row[..n].iter().enumerate().skip(k) {
                if v.abs() > best {
                    best = v.abs();
                    at = (i, j);
                }
            }
        }
        if best == 0.0 {
            rank = k;
            break;
        }
        a.swap(k, at.0);
        a.iter_mut().for_each(|row| row.swap(k, at.1));
        order.swap(k, at.1);
        let pivot = a[k].clone();
        for row in a.iter_mut().skip(k + 1) {
            let factor = row[k] / pivot[k];
            for (v, p) in row.iter_mut().zip(&pivot).skip(k) {
                *v -= factor * p;
            }
        }
    }
    let mut x = vec![0.0; n];
    for k in (0..rank).rev() {
        let known: f64 = (k + 1..rank).map(|j| a[k][j] * x[j]).sum();
        x[k] = (a[k][n] - known) / a[k][k];
    }
    let mut polynomial = vec![0.0; n];
    for (k, &to) in order.iter().enumerate() {
        polynomial[to] = x[k];
    }
    polynomial
}

/// The real parts of the roots of a polynomial, its highest coefficient first.
fn roots(polynomial: &[f64]) -> Vec<f64> {
    let first = polynomial
        .iter()
        .position(|&c| c != 0.0)
        .unwrap_or(polynomial.len());
    match &polynomial[first..] {
        [] | [_] => Vec::new(),
        &[a, b] => vec![-b / a],
        &[a, b, c] => {
            let discriminant = b * b - 4.0 * a * c;
            if discriminant < 0.0 {
                vec![-b / (2.0 * a); 2]
            } else if b >= 0.0 {
                let q = -b - discriminant.sqrt();
                vec![q / (2.0 * a), 2.0 * c / q]
            } else {
                let q = -b + discriminant.sqrt();
                vec![2.0 * c / q, q / (2.0 * a)]
            }
        }
        higher => companion(higher)
            .eigenvalues()
            .map_or_else(|_| Vec::new(), |e| e.iter().map(|v| v.re).collect()),
    }
}

/// The companion matrix of a polynomial of degree 3 or more, its rows and columns scaled by
/// powers of two until their norms are alike, as Ceres does. Without that, the roots of the
/// badly scaled polynomials of a line search come out wrong.
fn companion(polynomial: &[f64]) -> Mat<f64> {
    let degree = polynomial.len() - 1;
    let mut m = Mat::<f64>::from_fn(degree, degree, |i, j| {
        if j + 1 == degree {
            -polynomial[degree - i] / polynomial[0]
        } else {
            f64::from(u8::from(i == j + 1))
        }
    });
    loop {
        let mut changed = false;
        for i in 0..degree {
            let others = (0..degree).filter(|&k| k != i);
            let column: f64 = others.clone().map(|k| m[(k, i)].abs()).sum();
            if column == 0.0 {
                continue;
            }
            let row: f64 = others.clone().map(|k| m[(i, k)].abs()).sum();
            // Half the binary exponent of the norms' ratio.
            let exponent = binary_exponent(row / column) / 2;
            let factor = 2.0f64.powi(exponent);
            if exponent != 0 && column * factor + row / factor < 0.9 * (column + row) {
                changed = true;
                for k in others {
                    m[(i, k)] /= factor;
                    m[(k, i)] *= factor;
                }
            }
        }
        if !changed {
            return m;
        }
    }
}

/// `e` of C's `frexp`: `v = m 2^e` with `m` from a half to one. 0 for what is not finite.
fn binary_exponent(v: f64) -> i32 {
    if v == 0.0 || !v.is_finite() {
        return 0;
    }
    let biased = ((v.to_bits() >> 52) & 0x7ff) as i32;
    // A subnormal is brought into the normal range first.
    if biased == 0 {
        binary_exponent(v * 2.0f64.powi(64)) - 64
    } else {
        biased - 1022
    }
}

/// Where the polynomial through the samples is lowest between `lowest` and `highest`.
fn minimize(samples: &[Sample], lowest: f64, highest: f64) -> f64 {
    let polynomial = interpolate(samples);
    let degree = polynomial.len() - 1;
    let derivative: Vec<f64> = polynomial[..degree]
        .iter()
        .enumerate()
        .map(|(j, &c)| (degree - j) as f64 * c)
        .collect();

    let mut best = (lowest + highest) / 2.0;
    let mut least = value(&polynomial, best);
    let mut consider = |x: f64| {
        let v = value(&polynomial, x);
        if v < least {
            (best, least) = (x, v);
        }
    };
    consider(lowest);
    consider(highest);
    if polynomial.len() > 2 {
        roots(&derivative)
            .into_iter()
            .filter(|x| (lowest..=highest).contains(x))
            .for_each(&mut consider);
    }
    samples
        .iter()
        .map(|s| s.x)
        .filter(|x| (lowest..=highest).contains(x))
        .for_each(&mut consider);
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cubic_is_found_and_minimised() {
        // x³ - 3x has its minimum at 1.
        let at = |x: f64| Sample {
            x,
            value: x * x * x - 3.0 * x,
            gradient: Some(3.0 * x * x - 3.0),
        };
        let found = minimize(&[at(0.0), at(2.0)], 0.1, 1.9);
        assert!((found - 1.0).abs() < 1e-12, "{found}");
    }

    #[test]
    fn roots_of_a_badly_scaled_polynomial_are_found() {
        // (x - 1e-6)(x - 1)(x - 1e6), its roots twelve orders apart.
        let (a, b, c) = (1e-6, 1.0, 1e6);
        let polynomial = [1.0, -(a + b + c), a * b + b * c + c * a, -a * b * c];
        let mut found = roots(&polynomial);
        found.sort_by(f64::total_cmp);
        for (found, root) in found.iter().zip([a, b, c]) {
            assert!((found - root).abs() < 1e-9 * root, "{found} for {root}");
        }
    }

    #[test]
    fn a_step_that_overshoots_is_shortened() {
        // (x - 0.1)², from 0.
        let f = |x: f64| (x - 0.1) * (x - 0.1);
        let initial = Sample {
            x: 0.0,
            value: f(0.0),
            gradient: Some(-0.2),
        };
        let found = armijo(initial, -0.2, 1.0, f, |x| Some(2.0 * (x - 0.1))).unwrap();
        assert!((found.0 - 0.1).abs() < 1e-9, "{found:?}");
    }
}
