use super::*;

#[test]
fn braces() {
    let value = |name: &str| (name == "a").then(|| "1".to_string());
    assert_eq!(format("x {a} {{a}}", value).unwrap(), "x 1 {a}");
    assert_eq!(format("{b}", value), Err(FormatError::Missing("b".into())));
    assert_eq!(format("{a", value), Err(FormatError::Brace));
    assert_eq!(format("a}", value), Err(FormatError::Brace));
}

#[test]
fn variables() {
    let value = |name: &str| (name == "A_1").then(|| "x".to_string());
    assert_eq!(
        substitute("$A_1/${A_1}/$$/$B/${B}/$", value),
        "x/x/$/$B/${B}/$"
    );
    assert_eq!(substitute("${A_1", value), "${A_1");
}
