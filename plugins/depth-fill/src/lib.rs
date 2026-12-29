//! Meshroom's plugin that fills measured depth maps with depths estimated from single images.

pub mod fill;
pub mod program;

meshroom_plugin::export!(|program, arguments| {
    (program == "depthMapFill").then(|| program::run(arguments))
});

#[cfg(test)]
mod tests {
    #[test]
    fn the_plugin_has_the_version_of_its_crate() {
        let version = concat!("\"version\": \"", env!("CARGO_PKG_VERSION"), "\"");
        assert!(include_str!("../plugin.json").contains(version));
    }
}
