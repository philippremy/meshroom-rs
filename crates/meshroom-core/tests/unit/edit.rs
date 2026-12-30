use super::*;

#[test]
fn files_name_this_version() {
    assert_eq!(RELEASE_VERSION, env!("CARGO_PKG_VERSION").replace('-', "+"));
}

#[test]
fn paths() {
    let all = steps("viewpoints[2].path");
    assert_eq!(
        all,
        [
            Step::Name("viewpoints".into()),
            Step::Index(2),
            Step::Name("path".into())
        ]
    );
    assert_eq!(path_text(&all), "viewpoints[2].path");
    assert_eq!(path_text(&steps("a[0][1]")), "a[0][1]");
    assert_eq!(node_type_of("SfMTransform_12"), "SfMTransform");
}
