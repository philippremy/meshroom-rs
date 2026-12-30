use super::*;

#[test]
fn ranges() {
    let of = |start: &str, size: &str| {
        let command = clap::Command::new("test").args(range_arguments());
        let arguments = ["test", "--rangeStart", start, "--rangeSize", size];
        range(&command.try_get_matches_from(arguments).unwrap(), 5).ok()
    };
    assert_eq!(of("-1", "1"), Some(0..5));
    assert_eq!(of("1", "2"), Some(1..3));
    assert_eq!(of("4", "3"), Some(4..5));
    assert_eq!(of("5", "1"), Some(5..5));
    assert_eq!(of("6", "1"), None);
    assert_eq!(of("-2", "1"), None);
}

#[test]
fn files_of_an_intrinsic() {
    let of = |path: &str| intrinsic_file(Path::new(path), "response", 7, "csv");
    assert_eq!(of("a/r_<INTRINSIC_ID>.csv"), Path::new("a/r_7.csv"));
    assert_eq!(of("a/response.csv"), Path::new("a/response_7.csv"));
}

#[test]
fn automatic_method() {
    assert_eq!(Method::Auto.of(true), Method::Linear);
    assert_eq!(Method::Auto.of(false), Method::Debevec);
    assert_eq!(Method::Grossberg.of(true), Method::Grossberg);
}
