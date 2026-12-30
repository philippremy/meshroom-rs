use super::*;

#[test]
fn the_fast_exponential_is_close() {
    for x in [-3.0f32, -0.5, 0.0, 0.7, 2.0] {
        let got = fast_exp(x);
        assert!(
            (got - x.exp()).abs() <= 1e-5 * x.exp().max(1.0),
            "{x}: {got}"
        );
    }
}

#[test]
fn blurring_keeps_a_constant_image() {
    let map = Map {
        width: 7,
        height: 5,
        values: vec![0.25; 35],
    };
    let blurred = map.gaussian(10.0);
    assert!(blurred.values.iter().all(|v| (v - 0.25).abs() < 1e-6));
}
