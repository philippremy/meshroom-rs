use super::*;

#[test]
fn like_printf() {
    // The expected texts are what C's printf gives.
    for (value, text) in [
        (0.0, "0"),
        (1.0, "1"),
        (-1.5, "-1.5"),
        (72.0, "72"),
        (1.0 / 60.0, "0.0166667"),
        (f64::from(1224.6835_f32), "1224.68"),
        (346.361_702, "346.362"),
        (100_000.0, "100000"),
        (999_999.5, "1e+06"),
        (1_234_567.0, "1.23457e+06"),
        (0.0001, "0.0001"),
        (0.000_012_5, "1.25e-05"),
        (f64::INFINITY, "inf"),
    ] {
        assert_eq!(general(value), text, "{value}");
    }
}
