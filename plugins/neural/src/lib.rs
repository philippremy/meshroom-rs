//! What the plugins with neural networks share. Only they link `burn`.

pub mod gpu;
pub mod orientation;

use anyhow::{Result, anyhow};
use burn::prelude::*;

/// A tensor's numbers, fetched from the GPU.
pub fn values<const D: usize>(tensor: Tensor<D>) -> Result<Vec<f32>> {
    let data = tensor.into_data().convert::<f32>();
    data.try_to_vec::<f32>().map_err(|e| anyhow!("{e:?}"))
}
