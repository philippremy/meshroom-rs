use super::*;

#[test]
fn patterns_are_for_whole_paths() {
    let fits = |pattern: &str, path: &str| Pattern::new(pattern).unwrap().fits(path.as_ref());
    assert!(fits("*_macbeth.*", "/a/b_macbeth.jpg"));
    assert!(!fits("*_macbeth.*", "/a/b_macbethXjpg"));
    assert!(fits("a##.?xr", "a12.exr"));
    assert!(!fits("a##.?xr", "a1.exr"));
    assert!(fits("a@.exr", "a123.exr"));
    // Upstream takes these for parts of a regular expression.
    assert!(fits("a (1)+.jpg", "a (1)+.jpg"));
}
