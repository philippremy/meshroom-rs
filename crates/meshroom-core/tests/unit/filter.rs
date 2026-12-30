use super::*;

fn view() -> View<'static> {
    View {
        id: 42,
        frame_id: 7,
        path: "/data/Cam_A/IMG_0007.JPG",
        observed_landmarks: 150,
    }
}

fn selects(text: &str) -> Result<bool, Error> {
    Filter::parse(text)?.selects(&view())
}

#[test]
fn as_upstream_evaluates() {
    for (text, expected) in [
        ("True", true),
        ("False", false),
        ("id == 42", true),
        ("id != 42", false),
        ("5 < frameId <= 7", true),
        ("1 < 2 > 3", false),
        ("observedLandmarks >= 100 and frameId > 3", true),
        ("observedLandmarks < 100 or contains(path, 'Cam_A')", true),
        ("(id == 1 or id == 42) and frameId == 7", true),
        (r#"match(path, r"IMG_\d{4}\.JPG$")"#, true),
        ("match(input=path, regex='cam_a')", false),
        ("contains(lower(path), \"cam_a\")", true),
        ("contains(txt='JPG', input=path)", true),
        ("lower(path) == '/data/cam_a/img_0007.jpg'", true),
        ("path", true),
        ("id == '42'", false),
        ("id != '42'", true),
        ("True == 1", true),
        ("frameId == 7.0", true),
        ("'a' 'b' == 'ab'", true),
        ("x.path == path", true),
        ("1e1 == 10", true),
        ("'\\x41' == 'A'", true),
    ] {
        assert_eq!(selects(text), Ok(expected), "{text}");
    }
}

#[test]
fn as_upstream_refuses() {
    for text in [
        "not True",
        "id + 1 == 43",
        "-1 < id",
        "id in [1, 2]",
        "id < 'a'",
        "unknown == 1",
        "open('x')",
        "path.lower() == 'a'",
        "lower(path, 'x')",
        "id ==",
        "(1, 2)",
        "'open",
    ] {
        assert!(selects(text).is_err(), "{text}");
    }
}

#[test]
fn variables_and_functions() {
    let filter = Filter::parse("contains(path, 'a') and observedLandmarks > 3").unwrap();
    let names: Vec<String> = filter.variables().into_iter().collect();
    assert_eq!(names, ["contains", "observedLandmarks", "path"]);
}
