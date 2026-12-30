//! Meshroom's plugin that fills measured depth maps with depths estimated from single images.

pub mod fill;
pub mod program;

meshroom_plugin::export!(|program, arguments| {
    (program == "depthMapFill").then(|| program::run(arguments))
});

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
