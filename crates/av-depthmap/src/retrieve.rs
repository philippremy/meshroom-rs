//! The depth map of semi-global matching: upstream's `sycl_volumeRetrieveBestDepth`.
//!
//! Each pixel takes the depth plane with the lowest value of the optimised volume. The planes
//! face the camera, so the depth is that of the pixel's ray where it meets the plane.

use cubecl::prelude::*;

use crate::camera::{Camera, point_on_plane};
use crate::math::{length, sub};
use crate::similarity::{SimilaritySettings, SimilarityVolume};

/// Upstream's `SgmParams`, as far as the retrieval reads them.
#[derive(Clone, Copy, Debug)]
pub struct RetrieveSettings {
    /// Pixels whose best value, from 0 to 1, is above this get no depth.
    pub max_similarity: f32,
    /// The thickness is enlarged by this share of itself.
    pub thickness_inflate: f32,
}

/// One value per pixel of the volume, row by row. A pixel without a depth has `-1` as depth and
/// thickness, and `1`, the worst, as similarity.
pub struct DepthMap {
    /// The distance from the camera's centre.
    pub depth: Vec<f32>,
    /// How far the neighbouring planes are: what refinement may search.
    pub thickness: Vec<f32>,
    /// From `-1`, the best, to `1`.
    pub similarity: Vec<f32>,
}

#[derive(CubeType, CubeLaunch, Clone, Copy)]
struct Retrieval {
    width: u32,
    height: u32,
    planes: u32,
    origin_x: u32,
    origin_y: u32,
    /// Pixels of the full-size image per pixel of the volume.
    pixels_per_value: u32,
    /// On the volume's scale, 0 to 254.
    max_similarity: f32,
    thickness_factor: f32,
}

#[cube]
fn distance_at(camera: &Camera, x: f32, y: f32, plane_depth: f32) -> f32 {
    length(&sub(
        &point_on_plane(camera, x, y, plane_depth),
        &camera.centre,
    ))
}

/// `out` holds depth, thickness and similarity of each pixel.
#[cube(launch)]
fn retrieve_kernel(
    volume: &[u8],
    depths: &[f32],
    out: &mut [f32],
    camera: Camera,
    setup: Retrieval,
) {
    let vx = ABSOLUTE_POS_X;
    let vy = ABSOLUTE_POS_Y;
    if vx >= setup.width || vy >= setup.height {
        terminate!();
    }
    let pixel = vy * setup.width + vx;
    let mut lowest = 255u8;
    let mut best = 0u32;
    for plane in 0..setup.planes {
        let value = volume[(plane * setup.width * setup.height + pixel) as usize];
        if value < lowest {
            lowest = value;
            best = plane;
        }
    }

    let mut depth = f32::new(-1.0f32);
    let mut thickness = f32::new(-1.0f32);
    let mut similarity = 1.0f32;
    if lowest < 255u8 && lowest as f32 <= setup.max_similarity {
        let x = ((setup.origin_x + vx) * setup.pixels_per_value) as f32;
        let y = ((setup.origin_y + vy) * setup.pixels_per_value) as f32;
        let mut before = best;
        if best > 0 {
            before = best - 1;
        }
        let after = u32::min(best + 1, setup.planes - 1);
        depth = distance_at(&camera, x, y, depths[best as usize]);
        let nearer = distance_at(&camera, x, y, depths[before as usize]);
        let farther = distance_at(&camera, x, y, depths[after as usize]);
        thickness = f32::max(farther - depth, depth - nearer) * setup.thickness_factor;
        similarity = lowest as f32 / 255.0 * 2.0 - 1.0;
    }
    let at = pixel as usize * 3;
    out[at] = depth;
    out[at + 1] = thickness;
    out[at + 2] = similarity;
}

impl SimilarityVolume {
    /// The depth map of the optimised volume. `camera` is the reference camera of the image at
    /// its full size, the pyramid's first level.
    pub fn best_depths(
        &self,
        client: &Client,
        settings: &SimilaritySettings,
        retrieve: &RetrieveSettings,
        camera: &Camera,
    ) -> DepthMap {
        let (width, height) = self.size;
        let pixels = width as usize * height as usize;
        let out = client.empty(pixels * 3 * size_of::<f32>());
        // Safety: each handle holds as many values as its argument says.
        let [volume, depths, output] = unsafe {
            [
                (&self.best, self.units()),
                (&self.depths, self.planes),
                (&out, pixels * 3),
            ]
            .map(|(handle, len)| BufferArg::from_raw_parts(handle.clone(), len))
        };
        retrieve_kernel::launch(
            client,
            CubeCount::new_2d(width.div_ceil(8), height.div_ceil(8)),
            CubeDim::new_2d(8, 8),
            volume,
            depths,
            output,
            camera.launch(),
            RetrievalLaunch::new(
                width,
                height,
                self.planes as u32,
                settings.origin.0,
                settings.origin.1,
                settings.downscale * settings.step,
                retrieve.max_similarity * 254.0,
                1.0 + retrieve.thickness_inflate,
            ),
        );
        let values = client.read_one_unchecked(out);
        let values = f32::from_bytes(&values);
        let every = |k: usize| values.iter().skip(k).step_by(3).copied().collect();
        DepthMap {
            depth: every(0),
            thickness: every(1),
            similarity: every(2),
        }
    }
}
