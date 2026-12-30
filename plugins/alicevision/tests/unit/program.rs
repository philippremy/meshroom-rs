use super::*;

fn split(line: &[&str]) -> Option<(String, Vec<OsString>)> {
    split_invocation(line.iter().map(OsString::from).collect())
}

fn expected(name: &str, args: &[&str]) -> Option<(String, Vec<OsString>)> {
    Some((name.to_owned(), args.iter().map(OsString::from).collect()))
}

#[test]
fn program_from_link_name() {
    assert_eq!(
        split(&["/opt/av/bin/aliceVision_cameraInit", "-i", "x"]),
        expected("cameraInit", &["-i", "x"])
    );
}

#[test]
fn version_suffix_is_ignored() {
    // macOS and Linux separate the version parts differently.
    assert_eq!(
        split(&["aliceVision_cameraInit-13_1"]),
        expected("cameraInit", &[])
    );
    assert_eq!(
        split(&["aliceVision_cameraInit-13.1"]),
        expected("cameraInit", &[])
    );
}

#[test]
fn program_from_first_argument() {
    assert_eq!(
        split(&["alicevision", "meshing", "--help"]),
        expected("meshing", &["--help"])
    );
}

#[test]
fn nothing_requested() {
    assert_eq!(split(&["alicevision"]), None);
    assert_eq!(split(&[]), None);
}
