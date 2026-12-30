use super::*;

#[test]
fn derivatives_match_differences() {
    for a in [-0.9, -0.3, 0.0, 0.5, 0.8] {
        for x in [0.0, 0.2, 0.5, 0.9, 1.0] {
            let h = 1e-6;
            let f = laguerre_function;
            let (by_a, by_x) = derivatives(a, x);
            assert!((by_a - (f(a + h, x) - f(a - h, x)) / (2.0 * h)).abs() < 1e-7);
            assert!((by_x - (f(a, x + h) - f(a, x - h)) / (2.0 * h)).abs() < 1e-7);
            assert!((f(-a, f(a, x)) - x).abs() < 1e-12);
        }
    }
}
