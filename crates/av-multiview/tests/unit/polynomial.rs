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
