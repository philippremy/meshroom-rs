#[test]
fn the_plugin_has_the_version_of_its_crate() {
    let version = concat!("\"version\": \"", env!("CARGO_PKG_VERSION"), "\"");
    assert!(include_str!("../../plugin.json").contains(version));
}
