//! An image and its downscaled copies, and how the kernels sample them.
//!
//! Upstream has no hardware textures in its SYCL backend either: its kernels interpolate
//! themselves, as these do. Upstream holds texels in half precision and interpolates in it,
//! so these do too: the results are then the same far more often.

use cubecl::prelude::*;
use cubecl::server::Handle;
use half::f16;
use rayon::prelude::*;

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

/// The radius of the Gaussian filter that halves a level: it covers 5x5 pixels.
const RADIUS: u32 = 2;

impl Pyramid {
    /// Builds the levels of an image of linear red, green, blue and alpha: the image itself in
    /// CIELAB, then `levels - 1` halvings of it.
    pub fn build(client: &Client, linear: &[f32], width: u32, height: u32, levels: u32) -> Self {
        assert_eq!(linear.len(), (width * height * 4) as usize);
        let mut pixels: Vec<f16> = linear.par_chunks_exact(4).flat_map_iter(cielab).collect();
        let sizes: Vec<(u32, u32)> = std::iter::successors(Some((width, height)), |&(w, h)| {
            Some((w.div_ceil(2), h.div_ceil(2)))
        })
        .take(levels as usize)
        .collect();
        let len = sizes.iter().map(|&(w, h)| (w * h) as usize).sum::<usize>() * 4;
        pixels.resize(len, f16::ZERO);
        let handle = client.create_from_slice(f16::as_bytes(&pixels));
        // Added up in the order the kernel adds the colors.
        let total = gauss_square(RADIUS).iter().sum::<f32>();
        for (level, &(w, h)) in sizes.iter().enumerate().skip(1) {
            // The kernel reads the level before and writes this one, which do not overlap, so
            // the buffer can be both its input and its output.
            unsafe {
                halve_kernel::launch(
                    client,
                    CubeCount::new_2d(w.div_ceil(8), h.div_ceil(8)),
                    CubeDim::new_2d(8, 8),
                    BufferArg::from_raw_parts(handle.clone(), len),
                    BufferArg::from_raw_parts(handle.clone(), len),
                    width,
                    height,
                    level as u32,
                    total,
                    RADIUS,
                );
            }
        }
        Self {
            handle,
            len,
            width,
            height,
        }
    }

    /// All levels, one after the other.
    pub fn read(&self, client: &Client) -> Vec<f16> {
        let bytes = client.read_one_unchecked(self.handle.clone());
        f16::from_bytes(&bytes).to_vec()
    }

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

/// The level after `level`. Kernels take this step from a level they already have, and do not
/// look both up with [`level_info`]: Metal's compiler merged the two loops of that into one that
/// gave the second level a wrong offset.
#[cube]
pub(crate) fn next_level(level: &Level) -> Level {
    Level {
        offset: level.offset + level.width * level.height,
        width: level.width.div_ceil(2),
        height: level.height.div_ceil(2),
    }
}

/// A half-precision product that stays one. CubeCL fuses every `a * b + c` into a single
/// rounding, whatever the math mode, and upstream's sums round the product first. The product of
/// two half values is exact in single precision, so rounding it from there is the same.
#[cube]
fn product(a: f16, b: f16) -> f16 {
    f16::cast_from(f32::cast_from(a) * f32::cast_from(b))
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
        l: x.l + product(y.l - x.l, weight),
        a: x.a + product(y.a - x.a, weight),
        b: x.b + product(y.b - x.b, weight),
        alpha: x.alpha + product(y.alpha - x.alpha, weight),
    }
}

/// `(u, v)` in `0..1` of a level; `(0, 0)` is the first pixel's centre.
#[cube]
pub(crate) fn bilinear(pixels: &[f16], level: &Level, u: f32, v: f32) -> Color {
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

/// One pixel of linear color in CIELAB, scaled as the kernels expect it: by 2.55, so that
/// lightness spans 0..255, and alpha by 255.
// The matrix keeps upstream's digits.
#[allow(clippy::excessive_precision)]
fn cielab(pixel: &[f32]) -> [f16; 4] {
    let [r, g, b, alpha] = [pixel[0], pixel[1], pixel[2], pixel[3]];
    // To CIE XYZ with sRGB's primaries, relative to the D65 white point.
    // Each sum is fused as upstream's compiler fuses it: the results are then the same bit for
    // bit.
    let x = 0.1804375f32.mul_add(b, 0.4124564f32.mul_add(r, 0.3575761 * g)) * (1.0 / 0.95047);
    let y = 0.0721750f32.mul_add(b, 0.2126729f32.mul_add(r, 0.7151522 * g));
    let z = 0.9503041f32.mul_add(b, 0.0193339f32.mul_add(r, 0.1191920 * g)) * (1.0 / 1.08883);
    let [fx, fy, fz] = [x, y, z].map(|v: f32| {
        if v > 216.0 / 24389.0 {
            v.cbrt()
        } else {
            v.mul_add(24389.0 / 27.0, 16.0) / 116.0
        }
    });
    [
        116.0f32.mul_add(fy, -16.0) * 2.55,
        500.0 * (fx - fy) * 2.55,
        200.0 * (fy - fz) * 2.55,
        alpha * 255.0,
    ]
    .map(f16::from_f32)
}

/// The weight of a pixel `offset` pixels from the centre, along one axis.
fn gauss(offset: i32) -> f32 {
    (-((offset * offset) as f32) / 2.0).exp()
}

/// Every weight of the filter's square, row by row.
fn gauss_square(radius: u32) -> Vec<f32> {
    let r = radius as i32;
    (-r..=r)
        .flat_map(|j| (-r..=r).map(move |i| gauss(i) * gauss(j)))
        .collect()
}

/// Makes level `level` from the one before with a Gaussian filter.
#[cube(launch)]
fn halve_kernel(
    pixels: &[f16],
    out: &mut [f16],
    width: u32,
    height: u32,
    level: u32,
    // The filter's total weight. It comes from the host, although it is known when the kernel is
    // compiled: Metal does not round a half-precision division by a constant correctly.
    total: f32,
    #[comptime] radius: u32,
) {
    let source = level_info(width, height, level - 1);
    let target = next_level(&source);
    let x = ABSOLUTE_POS_X;
    let y = ABSOLUTE_POS_Y;
    if x >= target.width || y >= target.height {
        terminate!();
    }
    let inverse_width = 1.0f32 / target.width as f32;
    let inverse_height = 1.0f32 / target.height as f32;

    let mut l = f16::cast_from(0.0f32);
    let mut a = f16::cast_from(0.0f32);
    let mut b = f16::cast_from(0.0f32);
    let mut alpha = f16::cast_from(0.0f32);
    let side = comptime!(2 * radius + 1);
    #[unroll]
    for row in 0..side {
        #[unroll]
        for column in 0..side {
            let factor =
                comptime!(gauss_square(radius)[(row * (2 * radius + 1) + column) as usize]);
            let u = (x as i32 + column as i32 - radius as i32) as f32 * inverse_width;
            let v = (y as i32 + row as i32 - radius as i32) as f32 * inverse_height;
            let color = bilinear(pixels, &source, u, v);
            let weight = f16::cast_from(factor);
            l += product(color.l, weight);
            a += product(color.a, weight);
            b += product(color.b, weight);
            alpha += product(color.alpha, weight);
        }
    }
    let total = f16::cast_from(total);
    let at = (target.offset + y * target.width + x) as usize * 4;
    out[at] = l / total;
    out[at + 1] = a / total;
    out[at + 2] = b / total;
    out[at + 3] = alpha / total;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kernel's arithmetic, done on the CPU: every operation in half precision, rounded once.
    fn halved(source: &[f16], width: usize, height: usize) -> Vec<f16> {
        let (new_width, new_height) = (width.div_ceil(2), height.div_ceil(2));
        let mix = |x: f16, y: f16, w: f16| x + (y - x) * w;
        let sample = |u: f32, v: f32, channel: usize| {
            let x = (u * width as f32).clamp(0.0, (width - 1) as f32 - 0.0001);
            let y = (v * height as f32).clamp(0.0, (height - 1) as f32 - 0.0001);
            let (x0, y0) = (x.floor(), y.floor());
            let (fx, fy) = (f16::from_f32(x - x0), f16::from_f32(y - y0));
            let at = |dx, dy| source[((y0 as usize + dy) * width + x0 as usize + dx) * 4 + channel];
            mix(mix(at(0, 0), at(1, 0), fx), mix(at(0, 1), at(1, 1), fx), fy)
        };
        let weights = gauss_square(RADIUS);
        let total = f16::from_f32(weights.iter().sum());
        let mut out = Vec::new();
        for y in 0..new_height as i32 {
            for x in 0..new_width as i32 {
                for channel in 0..4 {
                    let mut sum = f16::ZERO;
                    for (k, &weight) in weights.iter().enumerate() {
                        let u = (x + k as i32 % 5 - 2) as f32 * (1.0 / new_width as f32);
                        let v = (y + k as i32 / 5 - 2) as f32 * (1.0 / new_height as f32);
                        sum += sample(u, v, channel) * f16::from_f32(weight);
                    }
                    out.push(sum / total);
                }
            }
        }
        out
    }

    #[test]
    fn levels_match_the_same_filter_on_the_cpu() {
        let client = crate::backend::test_client();
        let (mut width, mut height) = (37usize, 22usize);
        // Values that differ from pixel to pixel, so that rounding has something to do.
        let linear: Vec<f32> = (0..width * height * 4)
            .map(|i| ((i * 7919) % 1009) as f32 / 1009.0)
            .collect();
        let pyramid = Pyramid::build(&client, &linear, width as u32, height as u32, 4);
        let got = pyramid.read(&client);
        let mut level: Vec<f16> = linear
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| cielab(p))
            .collect();
        let mut offset = 0;
        for number in 0..4 {
            let got_level = &got[offset..offset + level.len()];
            let worst = got_level
                .iter()
                .zip(&level)
                .map(|(a, b)| (a.to_f32() - b.to_f32()).abs())
                .fold(0.0f32, f32::max);
            // Metal rounds every half-precision operation as upstream's CPU does. Vulkan is
            // not known to, and does not: values move by a few half-precision steps on the
            // 0..255 scale (measured up to 0.5 on KosmicKrisp, cause not found).
            let allowed = if client.name().contains("metal") {
                0.0
            } else {
                1.0
            };
            assert!(
                worst <= allowed,
                "level {number}: values differ by up to {worst}, {allowed} is allowed"
            );
            offset += level.len();
            level = halved(&level, width, height);
            (width, height) = (width.div_ceil(2), height.div_ceil(2));
        }
        assert_eq!(offset, got.len());
    }
}
