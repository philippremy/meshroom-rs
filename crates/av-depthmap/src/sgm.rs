//! Semi-global matching of one view: upstream's `Sgm`.

use std::ops::Range;

use av_image::LinearImage;
use av_mesh::Region;
use cubecl::prelude::*;

use crate::{
    Camera, DepthMap, OptimizeSettings, Pyramid, RetrieveSettings, SimilaritySettings,
    SimilarityVolume, View, downscale,
};

/// The GPU to compute on.
#[cfg(target_os = "macos")]
pub fn client() -> Result<Client, String> {
    let device = cubecl::metal::MetalDevice::default();
    cubecl::Device::metal(device)
        .map(|device| device.client())
        .map_err(|error| format!("no usable GPU: {error}"))
}

#[cfg(not(target_os = "macos"))]
pub fn client() -> Result<Client, String> {
    Err("depth maps need a GPU, which so far only Apple's are supported as".to_owned())
}

/// The pyramid of an image processed `factor` times smaller, with `levels` levels.
pub fn image_pyramid(client: &Client, image: &LinearImage, factor: u32, levels: u32) -> Pyramid {
    let (pixels, width, height) = downscale(
        client,
        &image.pixels,
        image.width,
        image.height,
        factor as usize,
    );
    Pyramid::build(client, &pixels, width as u32, height as u32, levels)
}

/// What semi-global matching is run with. `similarity.downscale` is its scale and
/// `similarity.step` its step, both of which its pixels are apart.
#[derive(Debug, Clone, Copy)]
pub struct SgmSettings {
    pub similarity: SimilaritySettings,
    pub optimize: OptimizeSettings,
    pub retrieve: RetrieveSettings,
}

/// A view: its camera and the pyramid of its image.
#[derive(Clone, Copy)]
pub struct Image<'a> {
    pub camera: &'a av_mesh::Camera,
    pub pyramid: &'a Pyramid,
}

/// The depth, thickness and similarity of every pixel of a region of the reference view,
/// `scale * step` pixels apart, from `depths` and the views to compare with, each over its
/// range of them. The region must start at a multiple of that. `None` if a camera's matrices
/// cannot be inverted.
pub fn semi_global_matching(
    client: &Client,
    reference: Image,
    others: &[(Image, Range<u32>)],
    depths: &[f32],
    region: Region,
    settings: &SgmSettings,
) -> Option<DepthMap> {
    let apart = settings.similarity.downscale * settings.similarity.step;
    let at = region.downscaled(apart);
    let size = (at.width(), at.height());
    let similarity = &SimilaritySettings {
        origin: (at.left, at.top),
        ..settings.similarity
    };
    let view = |image: &Image| Camera::at_downscale(image.camera, similarity.downscale);
    let rc = View {
        camera: view(&reference)?,
        pyramid: reference.pyramid,
    };
    let mut volume = SimilarityVolume::new(client, size, depths);
    for (other, range) in others {
        let tc = View {
            camera: view(other)?,
            pyramid: other.pyramid,
        };
        let planes = range.start as usize..range.end as usize;
        volume.add(client, similarity, rc, tc, planes);
    }
    volume.optimize(client, similarity, &settings.optimize, reference.pyramid);
    let full = Camera::at_downscale(reference.camera, 1)?;
    Some(volume.best_depths(client, similarity, &settings.retrieve, &full))
}
