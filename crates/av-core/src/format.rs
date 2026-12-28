//! Numbers as text.

/// A number as C's `%g` with a precision and C++'s streams print it: that many significant
/// digits, no trailing zeros, and the exponent form only below 1e-4 or if the precision does not
/// reach the point.
pub fn format_g(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    let trim = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            s.to_owned()
        }
    };
    let scientific = format!("{:.*e}", precision - 1, value);
    let (mantissa, exponent) = scientific.split_once('e').expect("has an exponent");
    let exponent: i32 = exponent.parse().expect("an integer");
    if exponent < -4 || exponent >= precision as i32 {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(mantissa), exponent.abs())
    } else {
        let decimals = (precision as i32 - 1 - exponent) as usize;
        trim(&format!("{value:.decimals$}"))
    }
}

#[cfg(test)]
mod tests {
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
}
