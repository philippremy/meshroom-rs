//! Meshroom's depth estimation plugin: how far away things in single images are, by Depth
//! Anything 3, run by `burn` on the GPU.

#![recursion_limit = "512"]

pub mod network;
pub mod picture;
pub mod program;

meshroom_plugin::export!(|program, arguments| {
    (program == "depthAnything3").then(|| program::run(arguments))
});

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
