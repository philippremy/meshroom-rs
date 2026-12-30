use super::*;

#[test]
fn options_are_read_as_meshroom_writes_them() {
    command().debug_assert();
    let base = ["x", "--input", "a.sfm", "--outputData", "b/c.json"];
    let more = ["--ccType", "Vinyl18", "--processAllImages", "False"];
    let arguments = command().get_matches_from(base.iter().chain(&more));
    assert_eq!(arguments.get_one("ccType"), Some(&ChartKind::Vinyl));
    assert_eq!(arguments.get_one("processAllImages"), Some(&false));
    let wrong = base.iter().chain(&["--ccType", "mcc25"]);
    assert!(command().try_get_matches_from(wrong).is_err());
}
