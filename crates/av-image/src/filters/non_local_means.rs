//! OpenCV's `fastNlMeansDenoisingColored`.

use rayon::prelude::*;

use super::{Pixel, Size, lab, mirrored};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NonLocalMeans {
    /// How unlike the surroundings of two pixels may be: for the lightness, and the colors.
    pub strength: f32,
    pub color_strength: f32,
    /// The sides of the squares that are compared, and of the one they are looked for in. Odd.
    pub template: usize,
    pub search: usize,
}

/// Removes noise: each pixel becomes the mean of those near it whose surroundings look alike,
/// in lightness and colors separately. The image is reduced to 8 bits for it.
pub fn non_local_means(pixels: &mut [Pixel], size: Size, options: NonLocalMeans) {
    if pixels.is_empty() {
        return;
    }
    let colors: Vec<[u8; 3]> = (pixels.par_iter())
        .map(|&[r, g, b, _]| lab::from_bytes([r, g, b].map(|v| (v * 255.0) as u8)))
        .collect();
    let light: Vec<[u8; 1]> = colors.par_iter().map(|c| [c[0]]).collect();
    let rest: Vec<[u8; 2]> = colors.par_iter().map(|c| [c[1], c[2]]).collect();
    drop(colors);
    let (template, search) = (options.template / 2, options.search / 2);
    let light = denoise(&light, size, options.strength, template, search);
    let rest = denoise(&rest, size, options.color_strength, template, search);
    (pixels.par_iter_mut().zip(light).zip(rest)).for_each(|((p, [l]), [a, b])| {
        for (v, byte) in p.iter_mut().zip(lab::to_bytes([l, a, b])) {
            *v = f32::from(byte) * (1.0 / 255.0);
        }
    });
}

/// The same for pixels of `N` bytes. `template` and `search` are half the sides of the squares.
fn denoise<const N: usize>(
    pixels: &[[u8; N]],
    (width, height): Size,
    strength: f32,
    template: usize,
    search: usize,
) -> Vec<[u8; N]> {
    // The weight of a pixel by how much its surroundings differ, in whole numbers so small
    // that their sums fit 32 bits.
    let side = 2 * template + 1;
    let searched = (2 * search as u64 + 1).pow(2);
    let most = (i32::MAX as u64 / (searched * 255)).max(1) as f64;
    // Instead of dividing by the number of pixels compared, their power of 2 is.
    let shift = (side * side).next_power_of_two().trailing_zeros();
    let unit = f64::from(1u32 << shift) / (side * side) as f64;
    let farthest = 255 * 255 * N as i32;
    let weights: Vec<u32> = (0..(f64::from(farthest) / unit + 1.0) as i32)
        .map(|distance| {
            let distance = f64::from(distance) * unit;
            let weight = (-distance / f64::from(strength * strength * N as f32)).exp();
            // Without strength, only the same counts.
            let weight = if weight.is_nan() { 1.0 } else { weight };
            let weight = (most * weight).round_ties_even();
            if weight < 0.001 * most {
                0
            } else {
                weight as u32
            }
        })
        .collect();

    // The image with a border.
    let border = template + search;
    let stride = width + 2 * border;
    let columns: Vec<usize> = (0..stride)
        .map(|x| mirrored(x as isize - border as isize, width))
        .collect();
    let bordered: Vec<[u8; N]> = (0..height + 2 * border)
        .into_par_iter()
        .flat_map_iter(|y| {
            let y = mirrored(y as isize - border as isize, height);
            columns.iter().map(move |&x| pixels[y * width + x])
        })
        .collect();
    let row = |y: usize| &bordered[y * stride..][..stride];

    // Band by band, each shift of the image against itself is compared at once: the sums of
    // the differences over a square follow from those next to it.
    const BAND: usize = 64;
    let mut out = vec![[0u8; N]; pixels.len()];
    (out.par_chunks_mut(BAND * width).enumerate()).for_each(|(band, out)| {
        let first = band * BAND;
        let rows = out.len() / width;
        let mut sums = vec![[0u32; N]; out.len()];
        let mut totals = vec![0u32; out.len()];
        // Of each column of the square, for all places in a row.
        let mut column_sums = vec![0i32; width + 2 * template];
        for dy in 0..=2 * search {
            for dx in 0..=2 * search {
                column_sums.fill(0);
                // `y` is a row of the square, from the top of the band's first one.
                let differences = |y: usize| {
                    let here = &row(first + search + y)[search..];
                    let there = &row(first + dy + y)[dx..];
                    here.iter().zip(there).map(|(a, b)| {
                        let mut sum = 0;
                        for (&a, &b) in a.iter().zip(b) {
                            let difference = i32::from(a) - i32::from(b);
                            sum += difference * difference;
                        }
                        sum
                    })
                };
                for y in 0..side - 1 {
                    (column_sums.iter_mut().zip(differences(y))).for_each(|(s, d)| *s += d);
                }
                for y in 0..rows {
                    let added = differences(y + side - 1);
                    (column_sums.iter_mut().zip(added)).for_each(|(s, d)| *s += d);

                    let there = &row(first + dy + template + y)[dx + template..];
                    let sums = &mut sums[y * width..][..width];
                    let totals = &mut totals[y * width..][..width];
                    let mut square: i32 = column_sums[..side - 1].iter().sum();
                    for x in 0..width {
                        square += column_sums[x + side - 1];
                        let weight = weights[(square >> shift) as usize];
                        totals[x] += weight;
                        for (sum, &v) in sums[x].iter_mut().zip(&there[x]) {
                            *sum += weight * u32::from(v);
                        }
                        square -= column_sums[x];
                    }

                    let removed = differences(y);
                    (column_sums.iter_mut().zip(removed)).for_each(|(s, d)| *s -= d);
                }
            }
        }
        for ((out, sums), total) in out.iter_mut().zip(sums).zip(totals) {
            *out = sums.map(|sum| ((sum + total / 2) / total).min(255) as u8);
        }
    });
    out
}
