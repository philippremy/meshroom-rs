use super::*;

#[test]
fn frames_are_found_in_names() {
    let split = |s| frame_number(s);
    assert_eq!(split("0012"), Some((12, String::new(), String::new())));
    assert_eq!(split("img_0012"), Some((12, "img_".into(), String::new())));
    assert_eq!(
        split("frame0012_left"),
        Some((12, "frame".into(), "_left".into()))
    );
    // A suffix needs a letter.
    assert_eq!(split("a12_34"), Some((34, "a12_".into(), String::new())));
    assert_eq!(split("photo"), None);
}

#[test]
fn dates_grow_with_time() {
    assert!(timestamp("2020:01:02 03:04:05") < timestamp("2020:01:02 03:04:06"));
    assert_eq!(timestamp("not a date"), -1);
}

#[test]
fn filters_match_whole_paths() {
    let filter = filter_regex("/images/img_@.jpg").unwrap();
    assert!(filter.is_match("/images/img_012.jpg"));
    assert!(!filter.is_match("/images/img_012.jpg.png"));
    assert!(!filter.is_match("/images/img_.jpg"));
}
