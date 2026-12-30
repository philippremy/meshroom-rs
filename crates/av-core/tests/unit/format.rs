use super::*;

#[test]
fn numbers_are_as_c_prints_them() {
    for (value, precision, expected) in [
        (0.0, 6, "0"),
        (36.0, 6, "36"),
        (23.999999999999996, 6, "24"),
        (23.999999999999996, 17, "23.999999999999996"),
        (0.1, 17, "0.10000000000000001"),
        (1234567.0, 6, "1.23457e+06"),
        (-0.00001, 6, "-1e-05"),
    ] {
        assert_eq!(format_g(value, precision), expected);
    }
}
