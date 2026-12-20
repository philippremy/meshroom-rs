//! Refinement of a depth map: upstream's `Refine`.
//!
//! Semi-global matching finds a depth for every few pixels, from planes that are a fixed
//! distance apart. Refinement takes it from there at the full resolution of the image:
//!
//! 1. The depth map is upscaled, and each pixel's thickness becomes the size of a step.
//! 2. Around the depth of each pixel, 31 depths a step apart are compared with the other views
//!    (a volume of half-precision values, one per depth, summed over the views).
//! 3. A sliding Gaussian window over that volume, finer than the steps, gives a depth per pixel.
//! 4. Several iterations pull each depth towards that fine depth, towards the coarse one of
//!    semi-global matching, and towards its neighbours, depending on how flat the surface is
//!    and how much the image varies there.

use cubecl::prelude::*;
use cubecl::server::Handle;
use half::f16;
use rayon::prelude::*;

use av_mesh::Region;

use crate::camera::{Camera, point};
use crate::math::{Float3, cross, dot, float3, length, normalize, scale, sub};
use crate::pyramid::Pyramid;
use crate::retrieve::DepthMap;
use crate::sgm::Image as View;
use crate::similarity::{
    Image, ImageLaunch, Pixel, RC_MIN_ALPHA, Setup, SetupLaunch, TC_MIN_ALPHA, consistent_levels,
    project, sample, sampling, support,
};

/// Threads per dispatch of the similarity kernel, so that none runs long enough for the system
/// to stop it.
const THREADS_PER_DISPATCH: usize = 1 << 20;

/// Upstream's `RefineParams`, as far as it is ported.
#[derive(Debug, Clone, Copy)]
pub struct RefineSettings {
    /// The level patches are sampled at, as a downscale of the pyramid's first: a power of two.
    pub scale: u32,
    /// Pixels of that level per pixel of the depth map.
    pub step: u32,
    /// Half the side of the patch.
    pub half_window: u32,
    /// Depths compared on each side of the one of semi-global matching.
    pub half_depths: u32,
    /// Depths tried between two compared ones.
    pub subsamples: u32,
    /// Of the Gaussian window.
    pub sigma: f32,
    pub gamma_c: f32,
    pub gamma_p: f32,
    /// Interpolate the depths of semi-global matching when upscaling them.
    pub interpolate_middle_depth: bool,
    /// Sample each image at the level at which the patch has the same size in both.
    pub consistent_scale: bool,
    /// Compare with the other views at all. Without, the depths are those of semi-global
    /// matching.
    pub fuse: bool,
    /// Iterations of the optimisation; none if 0.
    pub iterations: u32,
    /// Pixels of the image per pixel of semi-global matching's depth map.
    pub sgm_apart: u32,
    /// Also return the maps in between.
    pub keep_intermediate: bool,
}

/// One value per pixel of the region, row by row. A pixel without a depth has a depth of at
/// most `0` and `1`, the worst, as similarity.
#[derive(Debug, Default)]
pub struct Refined {
    pub depth: Vec<f32>,
    pub similarity: Vec<f32>,
    /// The depth map of semi-global matching, upscaled, and the size of a step. Only with
    /// `keep_intermediate`.
    pub upscaled_depth: Vec<f32>,
    pub upscaled_step: Vec<f32>,
    /// Depth and similarity before the optimisation. Only with `keep_intermediate`.
    pub fused_depth: Vec<f32>,
    pub fused_similarity: Vec<f32>,
}

/// Makes the thickness of each pixel the average distance in depth to its neighbours, at least
/// `min_inflate` and at most `max_inflate` times what it was, so that the steps of refinement
/// reach the neighbours' depths. A pixel with fewer than three neighbours that have a depth
/// keeps its thickness. Upstream's `depthThicknessMapSmoothThickness`, as CUDA has it: the SYCL
/// port compares the neighbours with their own depth, which ends in `min_inflate` times the
/// thickness for every pixel.
pub fn smooth_thickness(
    depth: &[f32],
    thickness: &mut [f32],
    size: (u32, u32),
    min_inflate: f32,
    max_inflate: f32,
) {
    let (width, height) = (size.0 as usize, size.1 as usize);
    assert_eq!(depth.len(), width * height);
    assert_eq!(thickness.len(), width * height);
    let original = thickness.to_vec();
    thickness
        .par_chunks_mut(width.max(1))
        .enumerate()
        .for_each(|(y, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let here = depth[y * width + x];
                if here <= 0.0 {
                    continue;
                }
                let min = min_inflate * original[y * width + x];
                let max = max_inflate * original[y * width + x];
                let mut sum = 0.0f32;
                let mut count = 0;
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        if (dx == 0 && dy == 0)
                            || nx < 0
                            || nx >= width as i64
                            || ny < 0
                            || ny >= height as i64
                        {
                            continue;
                        }
                        let there = depth[ny as usize * width + nx as usize];
                        if there > 0.0 {
                            sum += (here - there).abs().min(max).max(min);
                            count += 1;
                        }
                    }
                }
                if count >= 3 {
                    *out = sum / count as f32;
                }
            }
        });
}

/// The settings of the upscaling kernel.
#[derive(CubeType, CubeLaunch, Clone, Copy)]
struct Upscale {
    width: u32,
    height: u32,
    sgm_width: u32,
    sgm_height: u32,
    /// Pixels of this map per pixel of semi-global matching's.
    per: u32,
    inverse_per: f32,
    step: u32,
    origin_x: u32,
    origin_y: u32,
    half_depths: f32,
    level: f32,
}

/// The depth and the size of a step of each pixel, from semi-global matching's depth and
/// thickness. Masked pixels, whose alpha is low, get `-2`.
#[cube(launch)]
fn upscale_kernel(
    rc_pixels: &[f16],
    sgm: &[f32],
    out: &mut [f32],
    rc_image: Image,
    setup: Upscale,
    #[comptime] interpolate: bool,
) {
    let rx = ABSOLUTE_POS_X;
    let ry = ABSOLUTE_POS_Y;
    if rx >= setup.width || ry >= setup.height {
        terminate!();
    }
    let at = ((ry * setup.width + rx) * 2) as usize;
    let on = sampling(&rc_image, setup.level);
    let centre = sample(
        rc_pixels,
        &on,
        &Pixel {
            x: ((setup.origin_x + rx) * setup.step) as f32,
            y: ((setup.origin_y + ry) * setup.step) as f32,
        },
        true,
    );

    let mut depth = f32::new(-2.0f32);
    let mut step = 0.0f32;
    if f32::cast_from(centre.alpha) >= RC_MIN_ALPHA {
        let last_x = setup.sgm_width - 1;
        let last_y = setup.sgm_height - 1;
        let px = rx / setup.per;
        let py = ry / setup.per;
        let lu = ((u32::min(py, last_y) * setup.sgm_width + u32::min(px, last_x)) * 2) as usize;
        let mut chosen_depth = sgm[lu];
        let mut chosen_thickness = sgm[lu + 1];
        if comptime!(interpolate) {
            let ru =
                ((u32::min(py, last_y) * setup.sgm_width + u32::min(px + 1, last_x)) * 2) as usize;
            let ld =
                ((u32::min(py + 1, last_y) * setup.sgm_width + u32::min(px, last_x)) * 2) as usize;
            let rd = ((u32::min(py + 1, last_y) * setup.sgm_width + u32::min(px + 1, last_x)) * 2)
                as usize;
            let all = sgm[lu] > 0.0 && sgm[ru] > 0.0 && sgm[ld] > 0.0 && sgm[rd] > 0.0;
            if all {
                let fx = rx as f32 * setup.inverse_per - px as f32;
                let fy = ry as f32 * setup.inverse_per - py as f32;
                let top_depth = sgm[lu] + (sgm[ru] - sgm[lu]) * fx;
                let bottom_depth = sgm[ld] + (sgm[rd] - sgm[ld]) * fx;
                chosen_depth = top_depth + (bottom_depth - top_depth) * fy;
                let top_thickness = sgm[lu + 1] + (sgm[ru + 1] - sgm[lu + 1]) * fx;
                let bottom_thickness = sgm[ld + 1] + (sgm[rd + 1] - sgm[ld + 1]) * fx;
                chosen_thickness = top_thickness + (bottom_thickness - top_thickness) * fy;
            } else {
                // The valid corners, averaged, in upstream's order.
                let mut sum_depth = 0.0f32;
                let mut sum_thickness = 0.0f32;
                let mut count = 0.0f32;
                if sgm[lu] > 0.0 {
                    sum_depth += sgm[lu];
                    sum_thickness += sgm[lu + 1];
                    count += 1.0;
                }
                if sgm[ru] > 0.0 {
                    sum_depth += sgm[ru];
                    sum_thickness += sgm[ru + 1];
                    count += 1.0;
                }
                if sgm[rd] > 0.0 {
                    sum_depth += sgm[rd];
                    sum_thickness += sgm[rd + 1];
                    count += 1.0;
                }
                if sgm[ld] > 0.0 {
                    sum_depth += sgm[ld];
                    sum_thickness += sgm[ld + 1];
                    count += 1.0;
                }
                if count > 0.0 {
                    chosen_depth = sum_depth / count;
                    chosen_thickness = sum_thickness / count;
                } else {
                    chosen_depth = f32::new(-1.0f32);
                    chosen_thickness = setup.half_depths;
                }
            }
        }
        depth = chosen_depth;
        step = chosen_thickness / setup.half_depths;
    }
    out[at] = depth;
    out[at + 1] = step;
}

/// A patch around a 3D point, facing halfway between two cameras.
#[derive(CubeType, Clone, Copy)]
struct Patch {
    centre: Float3,
    /// The size of a pixel at that distance.
    size: f32,
    x: Float3,
    y: Float3,
}

#[cube]
fn sigmoid(zero: f32, end: f32, width: f32, middle: f32, x: f32) -> f32 {
    zero + (end - zero) * (1.0 / (1.0 + ((x - middle) / width * 10.0).exp()))
}

#[cube]
fn sigmoid_rising(zero: f32, end: f32, width: f32, middle: f32, x: f32) -> f32 {
    zero + (end - zero) * (1.0 / (1.0 + ((middle - x) / width * 10.0).exp()))
}

/// The patch at the point of pixel `(x, y)` at `depth`, moved along the ray by `offset` steps.
#[cube]
fn refine_patch(
    rc: &Camera,
    tc: &Camera,
    x: f32,
    y: f32,
    depth: f32,
    offset: f32,
    step: f32,
    moved: bool,
) -> Patch {
    let mut centre = point(rc, x, y, depth);
    if moved {
        let along = normalize(&sub(&centre, &rc.centre));
        let by = scale(&along, offset * step);
        centre.x += by.x;
        centre.y += by.y;
        centre.z += by.z;
    }
    let projected = project(rc, &centre);
    let beside = crate::camera::ray(rc, projected.x + 1.0, projected.y);
    let size = length(&cross(&beside, &sub(&rc.centre, &centre)));

    let to_rc = normalize(&sub(&rc.centre, &centre));
    let to_tc = normalize(&sub(&tc.centre, &centre));
    let y_axis = normalize(&cross(&to_rc, &to_tc));
    let normal = normalize(&Float3 {
        x: to_rc.x + to_tc.x,
        y: to_rc.y + to_tc.y,
        z: to_rc.z + to_tc.z,
    });
    Patch {
        centre,
        size,
        x: normalize(&cross(&y_axis, &normal)),
        y: y_axis,
    }
}

/// Adds to each depth of the volume, half precision, how well the views agree there.
#[cube(launch)]
fn similarity_kernel(
    rc_pixels: &[f16],
    tc_pixels: &[f16],
    upscaled: &[f32],
    volume: &mut [f16],
    rc: Camera,
    tc: Camera,
    rc_image: Image,
    tc_image: Image,
    setup: Setup,
    planes: u32,
    first_plane: u32,
    end_plane: u32,
    // Whether this is the first view, whose values the volume starts with.
    first_view: u32,
    #[comptime] one_level: bool,
) {
    let vx = ABSOLUTE_POS_X;
    let vy = ABSOLUTE_POS_Y;
    let vz = first_plane + ABSOLUTE_POS_Z;
    if vx >= setup.width || vy >= setup.height || vz >= end_plane {
        terminate!();
    }
    let pixel = (vy * setup.width + vx) as usize;
    let at = vz as usize * (setup.width * setup.height) as usize + pixel;
    let middle = (planes - 1) / 2;

    // What this view adds: nothing where it cannot tell.
    let mut added = 0.0f32;
    let depth = upscaled[pixel * 2];
    if depth > 0.0 {
        let x = ((vx + setup.origin_x) * setup.step) as f32;
        let y = ((vy + setup.origin_y) * setup.step) as f32;
        let offset = vz as f32 - middle as f32;
        let patch = refine_patch(
            &rc,
            &tc,
            x,
            y,
            depth,
            offset,
            upscaled[pixel * 2 + 1],
            vz != middle,
        );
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
                let levels =
                    consistent_levels(&rc, &tc, &rp, &tp, &patch.centre, setup.mipmap_level);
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
                        let p = Float3 {
                            x: patch.centre.x
                                + patch.x.x * patch.size * dx as f32
                                + patch.y.x * patch.size * dy as f32,
                            y: patch.centre.y
                                + patch.x.y * patch.size * dx as f32
                                + patch.y.y * patch.size * dy as f32,
                            z: patch.centre.z
                                + patch.x.z * patch.size * dx as f32
                                + patch.y.z * patch.size * dy as f32,
                        };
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
                // Inverted and filtered: 1 is best, and 0 the worst.
                added = sigmoid(0.0, 1.0, 0.7, -0.7, similarity);
            }
        }
    }
    let mut before = 0.0f32;
    if first_view == 0 {
        before = f32::cast_from(volume[at]);
    }
    // Added in single precision, as half precision additions give bad results on some GPUs.
    volume[at] = f16::cast_from(before + added);
}

/// `table[k]` is the weight of a depth `k` samples away.
#[cube(launch)]
fn weights_kernel(table: &mut [f32], count: u32, inverse_two_sigma_squared: f32) {
    let k = ABSOLUTE_POS_X;
    if k >= count {
        terminate!();
    }
    let distance = k as f32;
    table[k as usize] = (-(distance * distance) * inverse_two_sigma_squared).exp();
}

#[derive(CubeType, CubeLaunch, Clone, Copy)]
struct Best {
    width: u32,
    height: u32,
    half_depths: u32,
    subsamples: u32,
}

/// The depth of each pixel: the offset of a sliding Gaussian window over the volume where its
/// sum is lowest, sample by sample, and that sum.
#[cube(launch)]
fn best_depth_kernel(
    volume: &[f16],
    upscaled: &[f32],
    weights: &[f32],
    out: &mut [f32],
    setup: Best,
    #[comptime] planes: u32,
) {
    let vx = ABSOLUTE_POS_X;
    let vy = ABSOLUTE_POS_Y;
    if vx >= setup.width || vy >= setup.height {
        terminate!();
    }
    let pixel = (vy * setup.width + vx) as usize;
    let depth = upscaled[pixel * 2];
    let step = upscaled[pixel * 2 + 1];
    let mut best_depth = depth;
    let mut best_similarity = 1.0f32;
    if depth > 0.0 {
        // The volume holds how good a depth is as a positive number. Lower is better here.
        let mut sums = Array::<f32>::new(planes as usize);
        let pixels = (setup.width * setup.height) as usize;
        for z in 0..planes {
            sums[z as usize] = -f32::cast_from(volume[z as usize * pixels + pixel]);
        }
        let half_samples = (setup.subsamples * setup.half_depths) as i32;
        let mut best_sum = 0.0f32;
        let mut best_offset = 0i32;
        for s in 0..(2 * half_samples + 1) {
            let sample = s - half_samples;
            let mut sum = 0.0f32;
            for z in 0..planes {
                let at = (z as i32 - setup.half_depths as i32) * setup.subsamples as i32;
                let distance = (at - sample).abs();
                sum += sums[z as usize] * weights[distance as usize];
            }
            if sum < best_sum {
                best_offset = sample;
                best_sum = sum;
            }
        }
        best_depth = depth + best_offset as f32 * (step / setup.subsamples as f32);
        best_similarity = best_sum;
    }
    out[pixel * 2] = best_depth;
    out[pixel * 2 + 1] = best_similarity;
}

#[derive(CubeType, CubeLaunch, Clone, Copy)]
struct Surface {
    width: u32,
    height: u32,
    origin_x: u32,
    origin_y: u32,
    step: u32,
    level: f32,
}

/// How much the image varies around each pixel: the length of the gradient of lightness.
#[cube(launch)]
fn variance_kernel(
    rc_pixels: &[f16],
    out: &mut [f32],
    rc_image: Image,
    setup: Surface,
    #[comptime] one_level: bool,
) {
    let rx = ABSOLUTE_POS_X;
    let ry = ABSOLUTE_POS_Y;
    if rx >= setup.width || ry >= setup.height {
        terminate!();
    }
    let x = ((setup.origin_x + rx) * setup.step) as f32;
    let y = ((setup.origin_y + ry) * setup.step) as f32;
    let on = sampling(&rc_image, setup.level);
    let left = sample(rc_pixels, &on, &Pixel { x: x - 1.0, y }, one_level);
    let right = sample(rc_pixels, &on, &Pixel { x: x + 1.0, y }, one_level);
    let above = sample(rc_pixels, &on, &Pixel { x, y: y - 1.0 }, one_level);
    let below = sample(rc_pixels, &on, &Pixel { x, y: y + 1.0 }, one_level);
    let gx = f32::cast_from(left.l) - f32::cast_from(right.l);
    let gy = f32::cast_from(above.l) - f32::cast_from(below.l);
    out[(ry * setup.width + rx) as usize] = (gx * gx + gy * gy).sqrt();
}

/// The angle at `a` between the directions to `b` and `c`, in degrees.
#[cube]
fn angle(a: &Float3, b: &Float3, c: &Float3) -> f32 {
    let v1 = normalize(&sub(b, a));
    let v2 = normalize(&sub(c, a));
    // Rounding can put the dot product of two unit vectors just outside -1 to 1.
    let cosine = clamp(dot(&v1, &v2), -1.0f32, 1.0f32);
    cosine.acos().abs() / 0.017453292f32
}

/// Where the neighbours of a pixel pull its depth, and how bent the surface is there:
/// upstream's `getCellSmoothStepEnergy`. A neighbour outside the map has no depth, where
/// upstream's pixels at the edge are their own neighbours.
#[cube]
fn smooth_step_energy(
    depths: &[f32],
    camera: &Camera,
    setup: &Surface,
    x: u32,
    y: u32,
    d0: f32,
) -> Pixel {
    let mut out = Pixel { x: 0.0, y: 180.0 };
    let width = setup.width;
    let height = setup.height;
    let scale = setup.step as f32;
    let px = (x + setup.origin_x) as f32 * scale;
    let py = (y + setup.origin_y) as f32 * scale;

    // Beside in y, then beside in x.
    let mut d_above = f32::new(-1.0f32);
    let mut d_below = f32::new(-1.0f32);
    let mut d_left = f32::new(-1.0f32);
    let mut d_right = f32::new(-1.0f32);
    if y > 0 {
        d_above = depths[(((y - 1) * width + x) * 2) as usize];
    }
    if y + 1 < height {
        d_below = depths[(((y + 1) * width + x) * 2) as usize];
    }
    if x > 0 {
        d_left = depths[((y * width + x - 1) * 2) as usize];
    }
    if x + 1 < width {
        d_right = depths[((y * width + x + 1) * 2) as usize];
    }
    let p0 = point(camera, px, py, d0);
    let p_above = point(camera, px, py - scale, d_above);
    let p_below = point(camera, px, py + scale, d_below);
    let p_left = point(camera, px - scale, py, d_left);
    let p_right = point(camera, px + scale, py, d_right);

    let mut total = float3(0.0, 0.0, 0.0);
    let mut count = 0.0f32;
    if d_above > 0.0 {
        total.x += p_above.x;
        total.y += p_above.y;
        total.z += p_above.z;
        count += 1.0;
    }
    if d_below > 0.0 {
        total.x += p_below.x;
        total.y += p_below.y;
        total.z += p_below.z;
        count += 1.0;
    }
    if d_left > 0.0 {
        total.x += p_left.x;
        total.y += p_left.y;
        total.z += p_left.z;
        count += 1.0;
    }
    if d_right > 0.0 {
        total.x += p_right.x;
        total.y += p_right.y;
        total.z += p_right.z;
        count += 1.0;
    }
    if count > 1.0 {
        let average = float3(total.x / count, total.y / count, total.z / count);
        let to_camera = normalize(&sub(&camera.centre, &p0));
        // The average, moved along the line from the point to the camera.
        let along = dot(&to_camera, &sub(&average, &p0));
        let projected = float3(
            p0.x + to_camera.x * along,
            p0.y + to_camera.y * along,
            p0.z + to_camera.z * along,
        );
        out.x = length(&sub(&camera.centre, &projected)) - d0;
    }

    let mut energy = 0.0f32;
    let mut pairs = 0.0f32;
    if d_above > 0.0 && d_below > 0.0 {
        energy = f32::max(energy, 180.0 - angle(&p0, &p_above, &p_below));
        pairs += 1.0;
    }
    if d_left > 0.0 && d_right > 0.0 {
        energy = f32::max(energy, 180.0 - angle(&p0, &p_left, &p_right));
        pairs += 1.0;
    }
    if pairs > 0.0 {
        out.y = energy;
    }
    out
}

/// One iteration of the optimisation, reading the depth and similarity of `before` and writing
/// `after`. The first iteration starts from semi-global matching's depths.
#[cube(launch)]
fn optimise_kernel(
    before: &[f32],
    after: &mut [f32],
    upscaled: &[f32],
    fused: &[f32],
    variance: &[f32],
    camera: Camera,
    setup: Surface,
    first: u32,
) {
    let x = ABSOLUTE_POS_X;
    let y = ABSOLUTE_POS_Y;
    if x >= setup.width || y >= setup.height {
        terminate!();
    }
    let pixel = (y * setup.width + x) as usize;
    let rough_depth = upscaled[pixel * 2];
    let rough_size = upscaled[pixel * 2 + 1];
    let fine_depth = fused[pixel * 2];
    let fine_similarity = fused[pixel * 2 + 1];

    let mut depth = before[pixel * 2];
    let mut similarity = before[pixel * 2 + 1];
    if first == 1 {
        depth = rough_depth;
        similarity = fine_similarity;
    }
    if depth > 0.0 {
        let neighbours = smooth_step_energy(before, &camera, &setup, x, y, depth);
        let limit = rough_size / 10.0;
        let to_smooth = clamp(neighbours.x, -limit, limit);
        let energy = neighbours.y;
        let to_fine = clamp(fine_depth - depth, -limit, limit);
        let to_rough = rough_depth - depth;
        let colour_variance = variance[pixel];
        let weighted_variance = sigmoid_rising(5.0, 30.0, 40.0, 20.0, colour_variance);
        let fine_weight = sigmoid(0.0, 1.0, 0.7, -0.7, fine_similarity);
        // Where the surface is bent more than the image varies, the fine depth is noise.
        let flat_weight = sigmoid(0.0, 1.0, 30.0, weighted_variance, energy);
        let rough_weight = 1.0 - sigmoid(0.0, 1.0, 10.0, 17.0, (to_rough / rough_size).abs());
        let change = rough_weight * to_rough
            + (1.0 - rough_weight)
                * (flat_weight * fine_weight * to_fine + (1.0 - flat_weight) * to_smooth);
        similarity = (1.0 - rough_weight)
            * (flat_weight * fine_weight * fine_similarity + (1.0 - flat_weight) * (energy / 20.0));
        depth += change;
    }
    after[pixel * 2] = depth;
    after[pixel * 2 + 1] = similarity;
}

/// Safety: a handle holds as many values as its argument says.
fn arg(handle: &Handle, len: usize) -> BufferArg {
    unsafe { BufferArg::from_raw_parts(handle.clone(), len) }
}

fn upload(client: &Client, values: &[f32]) -> Handle {
    client.create_from_slice(f32::as_bytes(values))
}

fn download(client: &Client, handle: &Handle) -> Vec<f32> {
    f32::from_bytes(&client.read_one_unchecked(handle.clone())).to_vec()
}

fn every(values: &[f32], k: usize) -> Vec<f32> {
    values.iter().skip(k).step_by(2).copied().collect()
}

fn image_of(pyramid: &Pyramid, scale: u32) -> ImageLaunch {
    let (level_width, level_height) = pyramid.level_size(scale);
    ImageLaunch::new(pyramid.width, pyramid.height, level_width, level_height)
}

/// Refines the depth map of semi-global matching of `region` of the reference view, with
/// `others`: the views to compare it with. `None` if a camera's matrices cannot be inverted.
/// `sgm` has a value per `settings.sgm_apart` pixels of the image, its thickness not yet
/// smoothed; the maps returned one per `scale * step`.
pub fn refine(
    client: &Client,
    reference: View,
    others: &[View],
    sgm: &DepthMap,
    region: Region,
    settings: &RefineSettings,
) -> Option<Refined> {
    assert!(settings.scale.is_power_of_two());
    let apart = settings.scale * settings.step;
    let at = region.downscaled(apart);
    let (width, height) = (at.width(), at.height());
    let pixels = width as usize * height as usize;
    let sgm_at = region.downscaled(settings.sgm_apart);
    let sgm_size = (sgm_at.width(), sgm_at.height());
    assert_eq!(sgm.depth.len(), sgm_size.0 as usize * sgm_size.1 as usize);
    assert_eq!(settings.sgm_apart % apart, 0);
    let half_depths = settings.half_depths;
    let planes = 2 * half_depths + 1;
    let level = settings.scale.ilog2() as f32;
    let one_level = !settings.consistent_scale;
    let mut result = Refined::default();

    // Steps cover several of the finer pixels the thickness spans.
    let most_samples = (settings.sgm_apart as f32 / apart as f32).max(2.0);
    let mut thickness = sgm.thickness.clone();
    smooth_thickness(
        &sgm.depth,
        &mut thickness,
        sgm_size,
        half_depths as f32 / most_samples,
        half_depths as f32 / 2.0,
    );
    let coarse: Vec<f32> = sgm
        .depth
        .iter()
        .zip(&thickness)
        .flat_map(|(&d, &t)| [d, t])
        .collect();
    let coarse = upload(client, &coarse);

    let rc_camera = Camera::at_downscale(reference.camera, settings.scale)?;
    let rc_image = || image_of(reference.pyramid, settings.scale);
    let cube_dim = CubeDim::new_2d(8, 8);
    let cube_count = CubeCount::new_2d(width.div_ceil(8), height.div_ceil(8));

    let upscaled = client.empty(pixels * 2 * size_of::<f32>());
    let per = settings.sgm_apart / apart;
    upscale_kernel::launch(
        client,
        cube_count.clone(),
        cube_dim,
        arg(&reference.pyramid.handle, reference.pyramid.len),
        arg(&coarse, sgm.depth.len() * 2),
        arg(&upscaled, pixels * 2),
        rc_image(),
        UpscaleLaunch::new(
            width,
            height,
            sgm_size.0,
            sgm_size.1,
            per,
            1.0 / per as f32,
            settings.step,
            at.left,
            at.top,
            half_depths as f32,
            level,
        ),
        settings.interpolate_middle_depth,
    );
    if settings.keep_intermediate {
        let values = download(client, &upscaled);
        result.upscaled_depth = every(&values, 0);
        result.upscaled_step = every(&values, 1);
    }

    // Refine and fuse: the volume, and the depth from it.
    let fused = if settings.fuse && !others.is_empty() {
        let volume = client.empty(pixels * planes as usize * size_of::<f16>());
        let setup = || {
            SetupLaunch::new(
                settings.step,
                settings.half_window,
                1.0 / settings.gamma_c,
                1.0 / settings.gamma_p,
                at.left,
                at.top,
                width,
                height,
                level,
            )
        };
        let per_dispatch = (THREADS_PER_DISPATCH / pixels.max(1)).max(1) as u32;
        for (index, other) in others.iter().enumerate() {
            let tc_camera = Camera::at_downscale(other.camera, settings.scale)?;
            let mut first = 0;
            while first < planes {
                let end = planes.min(first + per_dispatch);
                similarity_kernel::launch(
                    client,
                    CubeCount::new_3d(width.div_ceil(8), height.div_ceil(8), end - first),
                    CubeDim::new_3d(8, 8, 1),
                    arg(&reference.pyramid.handle, reference.pyramid.len),
                    arg(&other.pyramid.handle, other.pyramid.len),
                    arg(&upscaled, pixels * 2),
                    arg(&volume, pixels * planes as usize),
                    rc_camera.launch(),
                    tc_camera.launch(),
                    rc_image(),
                    image_of(other.pyramid, settings.scale),
                    setup(),
                    planes,
                    first,
                    end,
                    u32::from(index == 0),
                    one_level,
                );
                client.flush().expect("the device runs the kernel");
                first = end;
            }
        }

        let table_len = 2 * settings.subsamples * half_depths * 2 + 1;
        let weights = client.empty(table_len as usize * size_of::<f32>());
        weights_kernel::launch(
            client,
            CubeCount::new_1d(table_len.div_ceil(64)),
            CubeDim::new_1d(64),
            arg(&weights, table_len as usize),
            table_len,
            1.0 / (2.0 * settings.sigma * settings.sigma),
        );
        let best = client.empty(pixels * 2 * size_of::<f32>());
        best_depth_kernel::launch(
            client,
            cube_count.clone(),
            cube_dim,
            arg(&volume, pixels * planes as usize),
            arg(&upscaled, pixels * 2),
            arg(&weights, table_len as usize),
            arg(&best, pixels * 2),
            BestLaunch::new(width, height, half_depths, settings.subsamples),
            planes,
        );
        client.flush().expect("the device runs the kernel");
        best
    } else {
        // Upstream's depths, each with the best similarity.
        let values = download(client, &upscaled);
        let depth_only: Vec<f32> = every(&values, 0)
            .into_iter()
            .flat_map(|depth| [depth, 1.0])
            .collect();
        upload(client, &depth_only)
    };
    if settings.keep_intermediate {
        let values = download(client, &fused);
        result.fused_depth = every(&values, 0);
        result.fused_similarity = every(&values, 1);
    }

    let mut last = fused.clone();
    if settings.iterations > 0 {
        let surface = || SurfaceLaunch::new(width, height, at.left, at.top, settings.step, level);
        let variance = client.empty(pixels * size_of::<f32>());
        variance_kernel::launch(
            client,
            cube_count.clone(),
            cube_dim,
            arg(&reference.pyramid.handle, reference.pyramid.len),
            arg(&variance, pixels),
            rc_image(),
            surface(),
            one_level,
        );
        let buffers = [0, 1].map(|_| client.empty(pixels * 2 * size_of::<f32>()));
        for iteration in 0..settings.iterations {
            let (before, after) = if iteration == 0 {
                (&upscaled, &buffers[0])
            } else {
                let from = (iteration - 1) as usize % 2;
                (&buffers[from], &buffers[1 - from])
            };
            optimise_kernel::launch(
                client,
                cube_count.clone(),
                cube_dim,
                arg(before, pixels * 2),
                arg(after, pixels * 2),
                arg(&upscaled, pixels * 2),
                arg(&fused, pixels * 2),
                arg(&variance, pixels),
                rc_camera.launch(),
                surface(),
                u32::from(iteration == 0),
            );
            // Each iteration is short, but there are many.
            if iteration % 8 == 7 {
                client.flush().expect("the device runs the kernel");
            }
            last = after.clone();
        }
    }
    let values = download(client, &last);
    result.depth = every(&values, 0);
    result.similarity = every(&values, 1);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thickness_is_the_average_distance_to_valid_neighbours() {
        // A plane that is one deeper per column: its neighbours are 1, 2 and 3 away ...
        let depth: Vec<f32> = (0..5 * 5).map(|i| (i % 5) as f32 + 1.0).collect();
        let mut thickness = vec![0.5; 25];
        smooth_thickness(&depth, &mut thickness, (5, 5), 1.0, 10.0);
        // ... in the middle, the eight neighbours are 1 (x4), 1 (x2 above and below) and
        // 1 away again in the rows, so the distance is 1 on two sides and 0 above and below:
        // clamped to at least the thickness, 0.5.
        let middle = thickness[2 * 5 + 2];
        assert!((middle - (6.0 * 1.0 + 2.0 * 0.5) / 8.0).abs() < 1e-6);
    }

    #[test]
    fn a_pixel_with_too_few_neighbours_keeps_its_thickness() {
        let mut depth = vec![-1.0; 9];
        depth[4] = 2.0;
        depth[0] = 2.0;
        depth[1] = 2.0;
        let mut thickness = vec![0.3; 9];
        smooth_thickness(&depth, &mut thickness, (3, 3), 1.0, 2.0);
        assert_eq!(thickness[4], 0.3);
        // And a pixel without a depth is not touched either.
        assert_eq!(thickness[8], 0.3);
    }

    #[test]
    fn thickness_is_clamped_between_the_inflates() {
        let mut depth = vec![1.0; 9];
        depth[3] = 100.0;
        let mut thickness = vec![1.0; 9];
        smooth_thickness(&depth, &mut thickness, (3, 3), 2.0, 3.0);
        // The centre is 1: eight neighbours, seven at no distance (raised to 2), one far
        // (limited to 3).
        assert!((thickness[4] - (7.0 * 2.0 + 3.0) / 8.0).abs() < 1e-6);
    }

    #[test]
    fn the_window_finds_the_depth_the_volume_favours() {
        let device = cubecl::metal::MetalDevice::default();
        let client = cubecl::Device::metal(device).unwrap().client();
        // Two pixels, five depths: the first agrees at the fourth, the second nowhere.
        let (half_depths, subsamples, planes) = (2u32, 3u32, 5usize);
        let mut volume = vec![f16::ZERO; 2 * planes];
        volume[3 * 2] = f16::from_f32(1.0);
        let volume = client.create_from_slice(f16::as_bytes(&volume));
        let upscaled = upload(&client, &[2.0, 0.3, 2.0, 0.3]);
        let table_len = 2 * subsamples * half_depths * 2 + 1;
        let weights = client.empty(table_len as usize * size_of::<f32>());
        let out = client.empty(4 * size_of::<f32>());
        weights_kernel::launch(
            &client,
            CubeCount::new_1d(table_len.div_ceil(64)),
            CubeDim::new_1d(64),
            arg(&weights, table_len as usize),
            table_len,
            1.0 / (2.0 * 4.0f32 * 4.0),
        );
        best_depth_kernel::launch(
            &client,
            CubeCount::new_2d(1, 1),
            CubeDim::new_2d(8, 8),
            arg(&volume, 2 * planes),
            arg(&upscaled, 4),
            arg(&weights, table_len as usize),
            arg(&out, 4),
            BestLaunch::new(2, 1, half_depths, subsamples),
            planes as u32,
        );
        let out = download(&client, &out);
        // One depth further than the middle: a step of 0.3.
        assert!((out[0] - 2.3).abs() < 1e-5, "{out:?}");
        assert!(out[1] < -0.9, "{out:?}");
        // Without any, the depth stays and the similarity is the worst.
        assert_eq!(out[2], 2.0);
        assert_eq!(out[3], 0.0);
    }
}
