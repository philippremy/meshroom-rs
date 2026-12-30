use super::*;

#[test]
fn reads_upstream_response() {
    let text =
        "Response,Red,Green,Blue,\n0,0.000000,0.000000,0.000000,\n1,0.010000,0.020000,0.030000,\n";
    let curves = Curves::parse(text).unwrap();
    assert_eq!(curves.brightness, [0.0, 1.0]);
    assert_eq!(curves.curves[1], ("Green".to_owned(), vec![0.0, 0.02]));
    assert!(Curves::parse("Response,Red,\n0,1,\n").is_err());
}
