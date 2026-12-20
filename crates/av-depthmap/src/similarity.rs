//! The similarity volume of semi-global matching: upstream's `sycl_volumeComputeSimilarity`.
//!
//! For each pixel of the reference image and each depth plane, a small patch lying on the
//! surface at that depth is projected into the reference image and into another, and the two
//! are compared by a weighted normalised cross-correlation. The volume keeps the best and the
//! second best value over the other images, `0` to `254`, `255` where there is none.

use std::ops::Range;

use cubecl::prelude::*;
use cubecl::server::Handle;
use half::f16;

use crate::camera::{Camera, point, point_on_plane, ray};
use crate::math::{Float3, add, cross, length, normalize, scale, sub};
use crate::pyramid::{Color, Level, Pyramid, bilinear, level_info, next_level, trilinear};

/// The smallest alpha, of 255, at a patch's centre: in the reference image and in the other.
pub(crate) const RC_MIN_ALPHA: f32 = 255.0 * 0.9;
pub(crate) const TC_MIN_ALPHA: f32 = 255.0 * 0.4;
/// Depth planes per dispatch, so that none runs long enough for the system to stop it.
const PLANES_PER_DISPATCH: usize = 16;

/// Upstream's `SgmParams`, as far as this kernel reads them.
#[derive(Clone, Copy, Debug)]
pub struct SimilaritySettings {
    /// The level patches are sampled at, as a downscale of the pyramid's first: a power of two.
    pub downscale: u32,
    /// Pixels of that level per pixel of the volume.
    pub step: u32,
    /// Half the side of the patch.
    pub half_window: u32,
    pub gamma_c: f32,
    pub gamma_p: f32,
    /// Sample each image at the level at which the patch has the same size in both.
    pub consistent_scale: bool,
    /// The volume's first pixel in the image.
    pub origin: (u32, u32),
}

/// A camera and its image.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub camera: Camera,
    pub pyramid: &'a Pyramid,
}

/// The settings as the kernel reads them.
#[derive(CubeType, CubeLaunch, Clone, Copy)]
pub(crate) struct Setup {
    pub(crate) step: u32,
    pub(crate) half_window: u32,
    pub(crate) inverse_gamma_c: f32,
    pub(crate) inverse_gamma_p: f32,
    pub(crate) origin_x: u32,
    pub(crate) origin_y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) mipmap_level: f32,
}

#[derive(CubeType, CubeLaunch, Clone, Copy)]
pub(crate) struct Image {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The size of the level `Setup::mipmap_level` is.
    pub(crate) level_width: u32,
    pub(crate) level_height: u32,
}

#[derive(CubeType, Clone, Copy)]
pub(crate) struct Pixel {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

#[derive(CubeType, Clone, Copy)]
struct Patch {
    centre: Float3,
    /// The size of a pixel at that distance.
    size: f32,
    x: Float3,
    y: Float3,
}

/// Where the sampling of one image happens: two levels and the weight between them.
#[derive(CubeType, Clone, Copy)]
pub(crate) struct Sampling {
    pub(crate) fine: Level,
    pub(crate) coarse: Level,
    pub(crate) fraction: f32,
    pub(crate) inverse_width: f32,
    pub(crate) inverse_height: f32,
}

#[cube]
pub(crate) fn project(camera: &Camera, p: &Float3) -> Pixel {
    let q = add(
        &add(
            &add(
                &scale(&camera.projection_x, p.x),
                &scale(&camera.projection_y, p.y),
            ),
            &scale(&camera.projection_z, p.z),
        ),
        &camera.projection_w,
    );
    Pixel {
        x: q.x / q.z,
        y: q.y / q.z,
    }
}

/// The patch of pixel `(x, y)` at `depth`, a plane facing the reference camera, turned to face
/// halfway between the two cameras.
#[cube]
fn patch_at(rc: &Camera, tc: &Camera, x: f32, y: f32, depth: f32) -> Patch {
    let centre = point_on_plane(rc, x, y, depth);

    let projected = project(rc, &centre);
    let beside = ray(rc, projected.x + 1.0, projected.y);
    let size = length(&cross(&beside, &sub(&rc.centre, &centre)));

    let to_rc = normalize(&sub(&rc.centre, &centre));
    let to_tc = normalize(&sub(&tc.centre, &centre));
    let y = normalize(&cross(&to_rc, &to_tc));
    let normal = normalize(&add(&to_rc, &to_tc));
    Patch {
        centre,
        size,
        x: cross(&y, &normal),
        y,
    }
}

#[cube]
pub(crate) fn sampling(image: &Image, level: f32) -> Sampling {
    let fine = level.floor();
    let finer = level_info(image.width, image.height, fine as u32);
    let coarse = next_level(&finer);
    Sampling {
        fine: finer,
        coarse,
        fraction: level - fine,
        inverse_width: 1.0 / image.level_width as f32,
        inverse_height: 1.0 / image.level_height as f32,
    }
}

#[cube]
pub(crate) fn sample(
    pixels: &[f16],
    at: &Sampling,
    pixel: &Pixel,
    #[comptime] one_level: bool,
) -> Color {
    let u = pixel.x * at.inverse_width;
    let v = pixel.y * at.inverse_height;
    // A whole level needs no second one: interpolating towards it with no weight changes
    // nothing, and reading it takes a quarter longer.
    if comptime!(one_level) {
        bilinear(pixels, &at.fine, u, v)
    } else {
        trilinear(pixels, &at.fine, &at.coarse, at.fraction, u, v)
    }
}

/// How much a pixel belongs to the surface of the patch's centre: the closer in colour and
/// place, the more. After Yoon and Kweon.
#[cube]
pub(crate) fn support(centre: &Color, color: &Color, distance: f32, setup: &Setup) -> f32 {
    let dl = f32::cast_from(centre.l) - f32::cast_from(color.l);
    let da = f32::cast_from(centre.a) - f32::cast_from(color.a);
    let db = f32::cast_from(centre.b) - f32::cast_from(color.b);
    let difference = (dl * dl + da * da + db * db).sqrt() * setup.inverse_gamma_c;
    (-(difference + distance * setup.inverse_gamma_p)).exp()
}

/// The levels at which a pixel step covers the same distance on the surface in both images.
/// Upstream's `computeRcTcMipmapLevels`; returns `(rc, tc)`.
#[cube]
pub(crate) fn consistent_levels(
    rc: &Camera,
    tc: &Camera,
    rp: &Pixel,
    tp: &Pixel,
    p: &Float3,
    level: f32,
) -> Pixel {
    let rc_depth = length(&sub(&rc.centre, p));
    let tc_depth = length(&sub(&tc.centre, p));
    let rc_beside = point(rc, rp.x + 1.0, rp.y, rc_depth);
    let tc_beside = point(tc, tp.x + 1.0, tp.y, tc_depth);
    let factor = length(&sub(p, &rc_beside)) / length(&sub(p, &tc_beside));
    let mut rc_level = level;
    let mut tc_level = level;
    if factor < 1.0 {
        tc_level -= (1.0 / factor).ln() * std::f32::consts::LOG2_E;
        if tc_level < 0.0 {
            rc_level = level + tc_level.abs();
            tc_level = 0.0;
        }
    } else {
        tc_level += factor.ln() * std::f32::consts::LOG2_E;
    }
    Pixel {
        x: rc_level,
        y: tc_level,
    }
}

#[cube(launch)]
fn similarity_kernel(
    rc_pixels: &[f16],
    tc_pixels: &[f16],
    depths: &[f32],
    best: &mut [u8],
    second: &mut [u8],
    rc: Camera,
    tc: Camera,
    rc_image: Image,
    tc_image: Image,
    setup: Setup,
    first_plane: u32,
    end_plane: u32,
    // Both images are sampled at the settings' level, which is a whole one.
    #[comptime] one_level: bool,
) {
    let vx = ABSOLUTE_POS_X;
    let vy = ABSOLUTE_POS_Y;
    let vz = first_plane + ABSOLUTE_POS_Z;
    if vx >= setup.width || vy >= setup.height || vz >= end_plane {
        terminate!();
    }
    let x = ((vx + setup.origin_x) * setup.step) as f32;
    let y = ((vy + setup.origin_y) * setup.step) as f32;
    let patch = patch_at(&rc, &tc, x, y, depths[vz as usize]);

    // 255 is the value of no similarity.
    let mut value = 255.0f32;

    let rp = project(&rc, &patch.centre);
    let tp = project(&tc, &patch.centre);
    let margin = setup.half_window as f32 + 2.0;
    let inside = rp.x >= margin
        && rp.x <= (rc_image.level_width - 1) as f32 - margin
        && tp.x >= margin
        && tp.x <= (tc_image.level_width - 1) as f32 - margin
        && rp.y >= margin
        && rp.y <= (rc_image.level_height - 1) as f32 - margin
        && tp.y >= margin
        && tp.y <= (tc_image.level_height - 1) as f32 - margin;
    if inside {
        let mut rc_level = setup.mipmap_level;
        let mut tc_level = setup.mipmap_level;
        if comptime!(!one_level) {
            let levels = consistent_levels(&rc, &tc, &rp, &tp, &patch.centre, setup.mipmap_level);
            rc_level = levels.x;
            tc_level = levels.y;
        }
        let rc_at = sampling(&rc_image, rc_level);
        let tc_at = sampling(&tc_image, tc_level);
        let rc_centre = sample(rc_pixels, &rc_at, &rp, one_level);
        let tc_centre = sample(tc_pixels, &tc_at, &tp, one_level);
        if f32::cast_from(rc_centre.alpha) >= RC_MIN_ALPHA
            && f32::cast_from(tc_centre.alpha) >= TC_MIN_ALPHA
        {
            let mut xsum = 0.0f32;
            let mut ysum = 0.0f32;
            let mut xxsum = 0.0f32;
            let mut yysum = 0.0f32;
            let mut xysum = 0.0f32;
            let mut wsum = 0.0f32;
            let half_window = setup.half_window as i32;
            let side = 2 * setup.half_window + 1;
            for row in 0..side {
                let dy = row as i32 - half_window;
                for column in 0..side {
                    let dx = column as i32 - half_window;
                    let p = add(
                        &add(
                            &patch.centre,
                            &scale(&scale(&patch.x, patch.size), dx as f32),
                        ),
                        &scale(&scale(&patch.y, patch.size), dy as f32),
                    );
                    let rc_color = sample(rc_pixels, &rc_at, &project(&rc, &p), one_level);
                    let tc_color = sample(tc_pixels, &tc_at, &project(&tc, &p), one_level);
                    let distance = ((dx * dx + dy * dy) as f32).sqrt();
                    let w = support(&rc_centre, &rc_color, distance, &setup)
                        * support(&tc_centre, &tc_color, distance, &setup);
                    let x = f32::cast_from(rc_color.l);
                    let y = f32::cast_from(tc_color.l);
                    wsum += w;
                    xsum = fma(w, x, xsum);
                    ysum = fma(w, y, ysum);
                    xxsum += w * x * x;
                    yysum += w * y * y;
                    xysum += w * x * y;
                }
            }
            let variance_x = (xxsum - xsum * xsum / wsum) / wsum;
            let variance_y = (yysum - ysum * ysum / wsum) / wsum;
            let covariance = (xysum - xsum * ysum / wsum) / wsum;
            let correlation = covariance * (1.0 / (variance_x * variance_y).sqrt());
            // -1 is best. A flat patch has no correlation and counts as worst.
            let mut similarity = 1.0f32;
            if !correlation.is_nan() && !correlation.is_inf() {
                similarity = -correlation;
            }
            value = clamp((similarity + 1.0) * 0.5, 0.0f32, 1.0f32) * 254.0;
        }
    }

    let at = ((vz * setup.height + vy) * setup.width + vx) as usize;
    let first = best[at];
    if value < first as f32 {
        second[at] = first;
        best[at] = value as u8;
    } else if value < second[at] as f32 {
        second[at] = value as u8;
    }
}

/// A volume in device memory, plane by plane, row by row.
pub struct SimilarityVolume {
    pub(crate) best: Handle,
    pub(crate) second: Handle,
    pub(crate) depths: Handle,
    pub(crate) size: (u32, u32),
    pub(crate) planes: usize,
}

impl SimilarityVolume {
    /// A volume of `size` pixels and one plane per depth, the depths along the reference
    /// camera's viewing direction.
    pub fn new(client: &Client, size: (u32, u32), depths: &[f32]) -> Self {
        let values = size.0 as usize * size.1 as usize * depths.len();
        let empty = vec![255u8; values];
        Self {
            best: client.create_from_slice(&empty),
            second: client.create_from_slice(&empty),
            depths: client.create_from_slice(f32::as_bytes(depths)),
            size,
            planes: depths.len(),
        }
    }

    /// Replaces the volume's best and second best values, as if `add` had computed them.
    pub fn set(&mut self, client: &Client, best: &[u8], second: &[u8]) {
        assert_eq!(best.len(), self.units());
        assert_eq!(second.len(), self.units());
        self.best = client.create_from_slice(best);
        self.second = client.create_from_slice(second);
    }

    pub(crate) fn units(&self) -> usize {
        self.size.0 as usize * self.size.1 as usize * self.planes
    }

    /// Compares the reference view with another over `planes`, keeping the two best values.
    pub fn add(
        &mut self,
        client: &Client,
        settings: &SimilaritySettings,
        rc: View,
        tc: View,
        planes: Range<usize>,
    ) {
        assert!(settings.downscale.is_power_of_two());
        assert!(planes.end <= self.planes);
        let (width, height) = self.size;
        let values = self.units();
        let image = |view: &View| {
            let (level_width, level_height) = view.pyramid.level_size(settings.downscale);
            ImageLaunch::new(
                view.pyramid.width,
                view.pyramid.height,
                level_width,
                level_height,
            )
        };
        for first in planes.clone().step_by(PLANES_PER_DISPATCH) {
            let end = planes.end.min(first + PLANES_PER_DISPATCH);
            // Safety: each handle holds as many values as its argument says.
            let [rc_pixels, tc_pixels, depths, best, second] = unsafe {
                [
                    (&rc.pyramid.handle, rc.pyramid.len),
                    (&tc.pyramid.handle, tc.pyramid.len),
                    (&self.depths, self.planes),
                    (&self.best, values),
                    (&self.second, values),
                ]
                .map(|(handle, len)| BufferArg::from_raw_parts(handle.clone(), len))
            };
            similarity_kernel::launch(
                client,
                CubeCount::new_3d(width.div_ceil(8), height.div_ceil(8), (end - first) as u32),
                CubeDim::new_3d(8, 8, 1),
                rc_pixels,
                tc_pixels,
                depths,
                best,
                second,
                rc.camera.launch(),
                tc.camera.launch(),
                image(&rc),
                image(&tc),
                SetupLaunch::new(
                    settings.step,
                    settings.half_window,
                    1.0 / settings.gamma_c,
                    1.0 / settings.gamma_p,
                    settings.origin.0,
                    settings.origin.1,
                    width,
                    height,
                    settings.downscale.ilog2() as f32,
                ),
                first as u32,
                end as u32,
                !settings.consistent_scale,
            );
            client.flush().expect("the device runs the kernel");
        }
    }

    /// The best values and the second best. After `optimize`, the first are the optimised
    /// volume.
    pub fn read(&self, client: &Client) -> (Vec<u8>, Vec<u8>) {
        (
            client.read_one_unchecked(self.best.clone()).to_vec(),
            client.read_one_unchecked(self.second.clone()).to_vec(),
        )
    }
}
