//! An image and its downscaled copies, and how the kernels sample them.
//!
//! Upstream has no hardware textures in its SYCL backend either: its kernels interpolate
//! themselves, as these do. Upstream holds texels in half precision and interpolates in it,
//! so these do too: the results are then the same far more often.

use cubecl::prelude::*;
use cubecl::server::Handle;
use half::f16;

/// CIELAB and alpha, scaled to 0..255.
#[derive(CubeType, Clone, Copy)]
pub(crate) struct Color {
    pub l: f16,
    pub a: f16,
    pub b: f16,
    pub alpha: f16,
}

/// Where a level starts in the buffer, in pixels, and its size.
#[derive(CubeType, Clone, Copy)]
pub(crate) struct Level {
    pub offset: u32,
    pub width: u32,
    pub height: u32,
}

/// Levels one after the other, each half the size of the one before, rounded up.
pub struct Pyramid {
    pub(crate) handle: Handle,
    pub(crate) len: usize,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Pyramid {
    /// `pixels` holds four values per pixel, level by level, the first `width` by `height`.
    pub fn new(client: &Client, pixels: &[f16], width: u32, height: u32) -> Self {
        Self {
            handle: client.create_from_slice(f16::as_bytes(pixels)),
            len: pixels.len(),
            width,
            height,
        }
    }

    /// The size of the level `downscale` times smaller than the first.
    pub(crate) fn level_size(&self, downscale: u32) -> (u32, u32) {
        (
            self.width.div_ceil(downscale),
            self.height.div_ceil(downscale),
        )
    }
}

#[cube]
pub(crate) fn level_info(width: u32, height: u32, level: u32) -> Level {
    let mut offset = 0u32;
    let mut w = width;
    let mut h = height;
    for _ in 0..level {
        offset += w * h;
        w = w.div_ceil(2);
        h = h.div_ceil(2);
    }
    Level {
        offset,
        width: w,
        height: h,
    }
}

#[cube]
fn texel(pixels: &[f16], at: u32) -> Color {
    let i = at as usize * 4;
    Color {
        l: pixels[i],
        a: pixels[i + 1],
        b: pixels[i + 2],
        alpha: pixels[i + 3],
    }
}

#[cube]
fn mix(x: &Color, y: &Color, weight: f16) -> Color {
    Color {
        l: x.l + (y.l - x.l) * weight,
        a: x.a + (y.a - x.a) * weight,
        b: x.b + (y.b - x.b) * weight,
        alpha: x.alpha + (y.alpha - x.alpha) * weight,
    }
}

/// `(u, v)` in `0..1` of a level; `(0, 0)` is the first pixel's centre.
#[cube]
fn bilinear(pixels: &[f16], level: &Level, u: f32, v: f32) -> Color {
    let x = clamp(
        u * level.width as f32,
        0.0f32,
        (level.width - 1) as f32 - 0.0001f32,
    );
    let y = clamp(
        v * level.height as f32,
        0.0f32,
        (level.height - 1) as f32 - 0.0001f32,
    );
    let x0 = x.floor();
    let y0 = y.floor();
    let below = level.offset + y0 as u32 * level.width + x0 as u32;
    let above = below + level.width;
    mix(
        &mix(
            &texel(pixels, below),
            &texel(pixels, below + 1),
            f16::cast_from(x - x0),
        ),
        &mix(
            &texel(pixels, above),
            &texel(pixels, above + 1),
            f16::cast_from(x - x0),
        ),
        f16::cast_from(y - y0),
    )
}

/// Interpolates between two neighbouring levels, the finer one's `fine` and its `fraction`.
#[cube]
pub(crate) fn trilinear(
    pixels: &[f16],
    fine: &Level,
    coarse: &Level,
    fraction: f32,
    u: f32,
    v: f32,
) -> Color {
    mix(
        &bilinear(pixels, fine, u, v),
        &bilinear(pixels, coarse, u, v),
        f16::cast_from(fraction),
    )
}
