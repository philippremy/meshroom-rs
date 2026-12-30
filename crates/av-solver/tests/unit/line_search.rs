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
