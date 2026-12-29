//! OpenCV's `CLAHE` for 16 bits, on the lightness of an image.

use rayon::prelude::*;

use super::{Pixel, Size, lab, mirrored};

/// As many levels as 16 bits have.
const LEVELS: usize = 1 << 16;

/// Raises the contrast of an image in each part of it (contrast limited adaptive histogram
/// equalization): the image is divided into `grid` by `grid` tiles, and each pixel gets the
/// lightness it has by the histograms of the four tiles nearest to it. In these no level counts
/// for more than `limit` times the mean one, without a limit if that is 0. Colors outside 0 to
/// 1 are cut.
pub fn equalize_histogram(pixels: &mut [Pixel], (width, height): Size, grid: usize, limit: f64) {
    if pixels.is_empty() {
        return;
    }
    let grid = grid.max(1);
    let mut colors: Vec<[f32; 3]> = (pixels.par_iter())
        .map(|&[r, g, b, _]| lab::from_rgb([r, g, b]))
        .collect();
    let light: Vec<u16> = (colors.par_iter())
        .map(|c| (c[0] / 100.0 * 65535.0).round_ties_even() as u16)
        .collect();

    // The tiles are all as large; past the image it is mirrored.
    let (across, down) = (width.div_ceil(grid), height.div_ceil(grid));
    let area = across * down;
    let limit = (limit > 0.0).then(|| ((limit * area as f64 / LEVELS as f64) as u32).max(1));
    // What each level becomes in a row of tiles.
    let row_of_tiles = |ty: usize| -> Vec<Vec<u16>> {
        (0..grid)
            .into_par_iter()
            .map(|tx| {
                let mut histogram = vec![0u32; LEVELS];
                for y in ty * down..(ty + 1) * down {
                    let row = &light[mirrored(y as isize, height) * width..][..width];
                    for x in tx * across..(tx + 1) * across {
                        histogram[usize::from(row[mirrored(x as isize, width)])] += 1;
                    }
                }
                if let Some(limit) = limit {
                    cut(&mut histogram, limit);
                }
                let scale = (LEVELS - 1) as f32 / area as f32;
                let mut sum = 0;
                (histogram.iter())
                    .map(|&count| {
                        sum += count;
                        (sum as f32 * scale).round_ties_even() as u16
                    })
                    .collect()
            })
            .collect()
    };

    // The tile before a place, the one after it, and how far it is on the way from one to the
    // other.
    let between = |at: usize, side: usize| {
        let place = at as f32 * (1.0 / side as f32) - 0.5;
        let before = place.floor();
        let fraction = place - before;
        let before = before as isize;
        let clamped = |tile: isize| tile.clamp(0, grid as isize - 1) as usize;
        (clamped(before), clamped(before + 1), fraction)
    };
    let columns: Vec<_> = (0..width).map(|x| between(x, across)).collect();
    let mut tiles: Vec<(usize, Vec<Vec<u16>>)> = Vec::new();
    let mut y = 0;
    while y < height {
        // The rows between the same tiles.
        let (above, below, _) = between(y, down);
        let count = (y..height)
            .take_while(|&y| {
                let (a, b, _) = between(y, down);
                (a, b) == (above, below)
            })
            .count();
        tiles.retain(|(ty, _)| *ty == above || *ty == below);
        for ty in [above, below] {
            if tiles.iter().all(|(known, _)| *known != ty) {
                tiles.push((ty, row_of_tiles(ty)));
            }
        }
        let of = |ty| {
            &(tiles
                .iter()
                .find(|(known, _)| *known == ty)
                .expect("just made"))
            .1
        };
        let (top, bottom) = (of(above), of(below));
        (colors[y * width..][..count * width].par_chunks_mut(width))
            .zip(light[y * width..].par_chunks(width))
            .enumerate()
            .for_each(|(row, (colors, light))| {
                let (_, _, fy) = between(y + row, down);
                for ((color, &level), &(left, right, fx)) in
                    colors.iter_mut().zip(light).zip(&columns)
                {
                    let level = usize::from(level);
                    let along = |tiles: &[Vec<u16>]| {
                        f32::from(tiles[left][level]) * (1.0 - fx)
                            + f32::from(tiles[right][level]) * fx
                    };
                    let new = along(top) * (1.0 - fy) + along(bottom) * fy;
                    color[0] = new.round_ties_even() * (1.0 / 65535.0) * 100.0;
                }
            });
        y += count;
    }
    (pixels.par_iter_mut().zip(&colors)).for_each(|(p, &color)| {
        p[..3].copy_from_slice(&lab::to_rgb(color));
    });
}

/// Cuts a histogram at a limit and gives what is above to all levels alike.
fn cut(histogram: &mut [u32], limit: u32) {
    let mut above = 0;
    for count in histogram.iter_mut() {
        above += count.saturating_sub(limit);
        *count = (*count).min(limit);
    }
    let levels = histogram.len();
    let (each, rest) = (above / levels as u32, above as usize % levels);
    histogram.iter_mut().for_each(|count| *count += each);
    if let Some(step) = levels.checked_div(rest) {
        (histogram.iter_mut().step_by(step).take(rest)).for_each(|count| *count += 1);
    }
}
