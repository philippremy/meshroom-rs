use super::*;

#[test]
fn shape_files_and_colours() {
    let file = serde_json::json!({"shapes": [
        {"name": "sphere", "type": "Circle", "properties": {"color": "#ff0000"},
         "observations": {"12": {"center": {"x": "10.5", "y": 20}, "radius": 4}}},
        {"name": "label", "type": "Text",
         "properties": {"center": {"x": 1, "y": 2}, "content": "hello"}},
    ]});
    let dir = std::env::current_dir()
        .unwrap()
        .join("../../tmp/meshroom-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shapes.json");
    std::fs::write(&path, file.to_string()).unwrap();
    let in_12 = from_file(&path, "12");
    assert_eq!(in_12.len(), 2);
    assert_eq!(in_12[0].kind, Kind::Circle);
    assert_eq!(
        point(in_12[0].observation.get("center")),
        Some(vec2(10.5, 20.0))
    );
    // Not seen in view 13; a shape without observations is in every view.
    let in_13 = from_file(&path, "13");
    assert_eq!(in_13.len(), 1);
    assert_eq!(in_13[0].kind, Kind::Text);

    let c = |s: &str| color(Some(&Value::String(s.into())));
    assert_eq!(c("#3366cc"), Some(DEFAULT_COLOR));
    assert_eq!(c("#f00"), Some(Color32::from_rgb(255, 0, 0)));
    assert_eq!(c("#80ff0000").map(|c| c.a()), Some(128));
    assert_eq!(c("nonsense"), None);
}

#[test]
fn kinds_from_geometry() {
    assert_eq!(Kind::of_geometry(&["center", "radius"]), Some(Kind::Circle));
    assert_eq!(
        Kind::of_geometry(&["center", "size"]),
        Some(Kind::Rectangle)
    );
    assert_eq!(Kind::of_geometry(&["a", "b"]), Some(Kind::Line));
    assert_eq!(Kind::of_geometry(&["x", "y"]), Some(Kind::Point));
    assert_eq!(
        Kind::of_geometry(&["X", "Y", "Z", "x", "y", "ex", "ey"]),
        Some(Kind::SurveyPoint)
    );
}
