//! Meshroom's scene preview plugin: a reconstruction drawn over the photos it was made from.

mod blender;
mod overlay;
pub mod program;

meshroom_plugin::export!(|program, arguments| {
    (program == "scenePreview").then(|| program::run(arguments))
});

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
