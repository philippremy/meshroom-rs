use serde_json::json;

use super::*;

// The expected strings were printed by Python 3.12.
#[test]
fn floats_json_cannot_say() {
    let text = "[\n    NaN,\n    \"NaN \\\" Infinity\",\n    -Infinity,\n    Infinity\n]";
    let value = parse_json(text).unwrap();
    assert_eq!(json(&value), text);
    assert_eq!(repr(&value), "[nan, 'NaN \" Infinity', -inf, inf]");
    assert_eq!(str(&value[0]), "nan");
    assert!(parse_json("[Nan]").is_err());
}

#[test]
fn floats() {
    for (value, expected) in [
        (1000.0, "1000.0"),
        (0.8, "0.8"),
        (-1.0, "-1.0"),
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (0.0001, "0.0001"),
        (0.00001, "1e-05"),
        (1.5e-7, "1.5e-07"),
        (1e15, "1000000000000000.0"),
        (1e16, "1e+16"),
        (123456.789, "123456.789"),
        (1.0 / 3.0, "0.3333333333333333"),
        (1e100, "1e+100"),
    ] {
        assert_eq!(float(value), expected);
    }
}

#[test]
fn containers() {
    assert_eq!(
        repr(&json!([1, 1.0, true, null, "a'b", "é\n"])),
        r#"[1, 1.0, True, None, "a'b", 'é\n']"#
    );
    assert_eq!(str(&json!("a b")), "a b");
}

#[test]
fn sha1_of_text() {
    assert_eq!(hash("abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
}

#[test]
fn json_like_python() {
    let value = json!({"a": [1, 0.00001], "b": {}, "c": [], "d": "é\u{1F600}\u{7f}"});
    assert_eq!(
        json(&value),
        "{\n    \"a\": [\n        1,\n        1e-05\n    ],\n    \"b\": {},\n    \"c\": [],\n    \"d\": \"\\u00e9\\ud83d\\ude00\\u007f\"\n}"
    );
}
