//! Maps of one value per pixel: depth, similarity and the like, as `depthMapEstimation` writes
//! them.

use std::path::Path;

use exr::prelude::{FlatSamples, ReadChannels, ReadLayers, read};

use crate::Error;

/// An image of one channel.
#[derive(Debug, Clone, PartialEq)]
pub struct Map {
    pub width: usize,
    pub height: usize,
    /// Row by row from the top.
    pub values: Vec<f32>,
}

/// Reads an EXR image of one channel, of any name, as it is stored.
pub fn read_exr_map(path: &Path) -> Result<Map, Error> {
    let image = read()
        .no_deep_data()
        .largest_resolution_level()
        .all_channels()
        .first_valid_layer()
        .all_attributes()
        .from_file(path)
        .map_err(|source| Error::Exr {
            path: path.to_owned(),
            source,
        })?;
    let layer = image.layer_data;
    let [channel] = layer.channel_data.list.as_slice() else {
        return Err(Error::Channels(path.to_owned()));
    };
    if channel.sampling.0 != 1 || channel.sampling.1 != 1 {
        return Err(Error::Channels(path.to_owned()));
    }
    let values = match &channel.sample_data {
        FlatSamples::F16(v) => v.iter().map(|v| v.to_f32()).collect(),
        FlatSamples::F32(v) => v.clone(),
        FlatSamples::U32(v) => v.iter().map(|&v| v as f32 / u32::MAX as f32).collect(),
    };
    Ok(Map {
        width: layer.size.width(),
        height: layer.size.height(),
        values,
    })
}

/// Writes an 8-bit gray PNG, row by row from the top.
pub fn write_png_gray(
    path: &Path,
    (width, height): (usize, usize),
    values: &[u8],
) -> Result<(), Error> {
    assert_eq!(values.len(), width * height);
    image::GrayImage::from_raw(width as u32, height as u32, values.to_vec())
        .expect("the buffer has the size of the image")
        .save(path)
        .map_err(|source| Error::Decode {
            path: path.to_owned(),
            source,
        })
}
