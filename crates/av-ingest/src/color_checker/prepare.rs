//! What is done to an image before outlines are looked for in it, with OpenCV's arithmetic on
//! 8 bits.

use rayon::prelude::*;

/// The shorter side of an image that is searched, at least: smaller images are enlarged.
const SMALLEST: usize = 1000;

/// An image of 8 bits, and how much larger it is than the original.
pub(super) struct Prepared {
    pub width: usize,
    pub height: usize,
    pub scale: f64,
    pub colors: Vec<[u8; 3]>,
    /// Gray, without the noise and what is small and bright.
    pub gray: Vec<u8>,
}

pub(super) fn prepare(pixels: &[[f32; 4]], (width, height): (usize, usize)) -> Prepared {
    let colors: Vec<[u8; 3]> = (pixels.par_iter())
        .map(|p| [p[0], p[1], p[2]].map(|v| (v * 255.0).clamp(0.0, 255.0) as u8))
        .collect();
    let shorter = width.min(height);
    let (colors, width, height, scale) = if shorter < SMALLEST {
        let scale = SMALLEST as f32 / shorter as f32;
        let new = |side: usize| (side as f32 * scale) as usize;
        let size = (new(width), new(height));
        let colors = enlarge(&colors, (width, height), size);
        (colors, size.0, size.1, f64::from(scale))
    } else {
        (colors, width, height, 1.0)
    };
    let gray: Vec<u8> = (colors.par_iter())
        .map(|&[r, g, b]| {
            let sum = u32::from(r) * 9798 + u32::from(g) * 19235 + u32::from(b) * 3735;
            ((sum + (1 << 14)) >> 15) as u8
        })
        .collect();
    let gray = without_noise(&gray, width);
    // What is darker spreads by two pixels, then what is brighter.
    let gray = extreme(&gray, width, u8::min);
    let gray = extreme(&gray, width, u8::max);
    Prepared {
        width,
        height,
        scale,
        colors,
        gray,
    }
}

/// Interpolates between the pixels, with weights in 256 steps.
fn enlarge(colors: &[[u8; 3]], from: (usize, usize), to: (usize, usize)) -> Vec<[u8; 3]> {
    let weights = |from: usize, to: usize| -> Vec<(usize, usize, u32)> {
        let step = from as f64 / to as f64;
        (0..to)
            .map(|k| {
                let at = (k as f64 + 0.5) * step - 0.5;
                if at < 0.0 {
                    return (0, 0, 0);
                }
                let first = at.floor() as usize;
                if first + 1 >= from {
                    return (from - 1, from - 1, 0);
                }
                let weight = ((at - first as f64) * 256.0).round_ties_even() as u32;
                (first, first + 1, weight)
            })
            .collect()
    };
    let (columns, rows) = (weights(from.0, to.0), weights(from.1, to.1));
    let mut out = vec![[0; 3]; to.0 * to.1];
    (out.par_chunks_exact_mut(to.0).zip(&rows)).for_each(|(line, &(top, bottom, down))| {
        let row = |y: usize| &colors[y * from.0..][..from.0];
        let (top, bottom) = (row(top), row(bottom));
        for (out, &(left, right, aside)) in line.iter_mut().zip(&columns) {
            *out = std::array::from_fn(|c| {
                let mix = |row: &[[u8; 3]]| {
                    u32::from(row[left][c]) * (256 - aside) + u32::from(row[right][c]) * aside
                };
                ((mix(top) * (256 - down) + mix(bottom) * down + (1 << 15)) >> 16) as u8
            });
        }
    });
    out
}

/// How values beyond the image are made up.
#[derive(Clone, Copy)]
enum Border {
    /// Those as far inside.
    Mirror,
    /// The last ones.
    Repeat,
}

impl Border {
    fn index(self, at: isize, size: usize) -> usize {
        let last = size as isize - 1;
        match self {
            Self::Mirror if last > 0 => {
                let at = at.rem_euclid(2 * last);
                at.min(2 * last - at) as usize
            }
            _ => at.clamp(0, last) as usize,
        }
    }
}

/// Calls `each` with every pixel's index and the mean, rounded, of the square around it that
/// reaches `radius` far, and keeps what it returns.
fn with_means<T: Send + Clone + Default>(
    image: &[u8],
    width: usize,
    radius: usize,
    border: Border,
    each: impl Fn(usize, u8) -> T + Sync,
) -> Vec<T> {
    let height = image.len() / width;
    let radius = radius as isize;
    let count = (2 * radius + 1).pow(2) as u32;
    let columns: Vec<usize> = (-radius..width as isize + radius)
        .map(|x| border.index(x, width))
        .collect();
    let row = |y: isize| &image[border.index(y, height) * width..][..width];
    let mut out = vec![T::default(); image.len()];
    const ROWS: usize = 64;
    (out.par_chunks_mut(width * ROWS).enumerate()).for_each(|(part, out)| {
        let first = (part * ROWS) as isize;
        // The sums of each column over the rows of the square.
        let mut sums = vec![0u32; width];
        for y in first - radius..first + radius {
            for (sum, &v) in sums.iter_mut().zip(row(y)) {
                *sum += u32::from(v);
            }
        }
        for (k, line) in out.chunks_exact_mut(width).enumerate() {
            let y = first + k as isize;
            for (sum, &v) in sums.iter_mut().zip(row(y + radius)) {
                *sum += u32::from(v);
            }
            let side = 2 * radius as usize;
            let mut sum: u32 = columns[..side].iter().map(|&x| sums[x]).sum();
            for (x, out) in line.iter_mut().enumerate() {
                sum += sums[columns[x + side]];
                *out = each(y as usize * width + x, ((sum + count / 2) / count) as u8);
                sum -= sums[columns[x]];
            }
            for (sum, &v) in sums.iter_mut().zip(row(y - radius)) {
                *sum -= u32::from(v);
            }
        }
    });
    out
}

/// A Wiener filter, of which 8 bits leave this: a pixel darker than those around it gets their
/// mean, and any other, too, where they differ little.
fn without_noise(gray: &[u8], width: usize) -> Vec<u8> {
    let mean = with_means(gray, width, 2, Border::Mirror, |_, mean| mean);
    let square = |v: &u8| (u32::from(*v) * u32::from(*v)).min(255) as u8;
    let squares: Vec<u8> = gray.par_iter().map(square).collect();
    let variance = with_means(&squares, width, 2, Border::Mirror, |k, squares| {
        squares.saturating_sub(square(&mean[k]))
    });
    let total: u64 = variance.par_iter().map(|&v| u64::from(v)).sum();
    let noise = (total as f64 / variance.len() as f64) as f32;
    let byte = |v: f32| v.round_ties_even() as u8;
    (gray.par_iter().zip(&mean).zip(&variance))
        .map(|((&v, &mean), &variance)| {
            let variance = f32::from(variance);
            let above = f32::from(byte(variance - noise));
            let most = f32::from(byte(variance.max(noise)));
            // 0 or 1, as whole numbers have no more between them.
            let part = if most > 0.0 { byte(above / most) } else { 0 };
            (part * v.saturating_sub(mean)).saturating_add(mean)
        })
        .collect()
}

/// The least or greatest value of the 5 by 5 pixels around each.
fn extreme(gray: &[u8], width: usize, of: fn(u8, u8) -> u8) -> Vec<u8> {
    let height = gray.len() / width;
    let around = |at: usize, size: usize| at.saturating_sub(2)..(at + 3).min(size);
    let mut across = vec![0; gray.len()];
    (across
        .par_chunks_exact_mut(width)
        .zip(gray.par_chunks_exact(width)))
    .for_each(|(out, row)| {
        for (x, out) in out.iter_mut().enumerate() {
            *out = row[around(x, width)].iter().copied().fold(row[x], of);
        }
    });
    let mut out = across.clone();
    (out.par_chunks_exact_mut(width).enumerate()).for_each(|(y, out)| {
        for y in around(y, height) {
            for (out, &v) in out.iter_mut().zip(&across[y * width..][..width]) {
                *out = of(*out, v);
            }
        }
    });
    out
}

/// Where the image is darker by 7 than the mean of a square of this side.
pub(super) fn dark(gray: &[u8], width: usize, side: usize) -> Vec<bool> {
    with_means(gray, width, side / 2, Border::Repeat, |k, mean| {
        i32::from(gray[k]) - i32::from(mean) <= -7
    })
}
