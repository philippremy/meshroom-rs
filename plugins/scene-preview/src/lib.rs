//! Meshroom's scene preview plugin: a reconstruction drawn over the photos it was made from.

mod blender;
mod overlay;
pub mod program;

meshroom_plugin::export!(|program, arguments| {
    (program == "scenePreview").then(|| program::run(arguments))
});

#[cfg(test)]
mod tests {
    #[test]
    fn the_plugin_has_the_version_of_its_crate() {
        let version = concat!("\"version\": \"", env!("CARGO_PKG_VERSION"), "\"");
        assert!(include_str!("../plugin.json").contains(version));
    }
}
