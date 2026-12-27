//! Meshroom's segmentation plugin: masks from text with SAM 3, run by `burn` on the GPU.

// For the generated models.
#![recursion_limit = "512"]

pub mod masks;
pub mod picture;
pub mod program;
pub mod sam3;
pub mod weights;

meshroom_plugin::export!(|program, arguments| {
    (program == "imageSegmentationSam3").then(|| program::run(arguments))
});
