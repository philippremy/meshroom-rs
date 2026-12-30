use super::*;

#[test]
fn nothing_is_shared() {
    let (release, nightly) = (Edition::default(), Edition { nightly: true });
    for name in [
        Edition::product,
        Edition::file,
        Edition::command,
        Edition::identifier,
    ] {
        assert_ne!(name(release), name(nightly));
    }
    // The window says the same as the launcher.
    let main = include_str!("../../../../crates/meshroom/src/main.rs");
    for edition in [release, nightly] {
        assert!(main.contains(&format!("\"{}\"", edition.identifier())));
        assert!(main.contains(&format!("\"{}\"", edition.product())));
    }
}
