//! Sampling images at fractional positions, as upstream's `Sampler2d<SamplerLinear>` and
//! `remapInter` do it, for images of red, green, blue and alpha.

use rayon::prelude::*;

/// Whether the position is in the image, as upstream tests it: the coordinates are cut to
/// integers first, so the pixel row and column -1 up to (not including) 0 count as inside.
pub fn contains(width: usize, height: usize, y: f64, x: f64) -> bool {
    let (x, y) = (x as i32, y as i32);
    0 <= x && (x as usize) < width && 0 <= y && (y as usize) < height
}

/// The bilinear interpolation of the pixels around a position. Pixels outside the image
/// count for nothing and the others are scaled up for it; where hardly any are left, the
/// nearest pixel is taken. The position is a single-precision number, as upstream passes it.
pub fn sample_linear(source: &[[f32; 4]], width: usize, height: usize, y: f32, x: f32) -> [f32; 4] {
    let (floor_x, floor_y) = (x.floor(), y.floor());
    let dx = f64::from(x) - f64::from(floor_x);
    let dy = f64::from(y) - f64::from(floor_y);
    let (weights_x, weights_y) = ([1.0 - dx, dx], [1.0 - dy, dy]);
    let (grid_x, grid_y) = (floor_x as i32, floor_y as i32);

    let mut sum = [0.0f64; 4];
    let mut total = 0.0f64;
    for (i, weight_y) in weights_y.iter().enumerate() {
        let row = grid_y + i as i32;
        if row < 0 || row as usize >= height {
            continue;
        }
        for (j, weight_x) in weights_x.iter().enumerate() {
            let column = grid_x + j as i32;
            if column < 0 || column as usize >= width {
                continue;
            }
            let weight = weight_x * weight_y;
            let pixel = &source[row as usize * width + column as usize];
            for (s, &v) in sum.iter_mut().zip(pixel) {
                let weighted = f64::from(v) * weight;
                *s += weighted;
            }
            total += weight;
        }
    }
    if total <= 0.2 {
        let row = (floor_y as i32).clamp(0, height as i32 - 1) as usize;
        let column = (floor_x as i32).clamp(0, width as i32 - 1) as usize;
        return source[row * width + column];
    }
    if total != 1.0 {
        sum.iter_mut().for_each(|s| *s /= total);
    }
    sum.map(|s| s as f32)
}

/// The image that each pixel of `map` says where to take its value from, as `(x, y)` in the
/// source: sampled bilinearly, or, where the map shrinks the image in both directions, as the
/// mean of the source pixels it covers. Where the position is outside the source the pixel is
/// `fill`.
pub fn remap(
    source: &[[f32; 4]],
    source_size: (usize, usize),
    map: &[[f64; 2]],
    map_size @ (map_width, map_height): (usize, usize),
    fill: [f32; 4],
) -> Vec<[f32; 4]> {
    assert_eq!(map.len(), map_width * map_height);
    remap_by(source, source_size, map_size, fill, |i, j| {
        map[i * map_width + j]
    })
}

/// [`remap`] for a map that is computed where it is wanted, not held: the rows are done in
/// bands, each with the map of its rows and the rows next to them.
pub fn remap_by(
    source: &[[f32; 4]],
    (width, height): (usize, usize),
    (map_width, map_height): (usize, usize),
    fill: [f32; 4],
    map: impl Fn(usize, usize) -> [f64; 2] + Sync,
) -> Vec<[f32; 4]> {
    const BAND: usize = 32;
    let mut output = vec![fill; map_width * map_height];
    output
        .par_chunks_mut((BAND * map_width).max(1))
        .enumerate()
        .for_each(|(band, rows)| {
            let first = band * BAND;
            let count = rows.len() / map_width.max(1);
            // The map from the row above the band to the row below it.
            let before = usize::from(first > 0);
            let after = usize::from(first + count < map_height);
            let held: Vec<[f64; 2]> = (first - before..first + count + after)
                .flat_map(|i| (0..map_width).map(move |j| (i, j)))
                .map(|(i, j)| map(i, j))
                .collect();
            let at = |i: usize, j: usize| held[(i - (first - before)) * map_width + j];
            for (k, row) in rows.chunks_mut(map_width.max(1)).enumerate() {
                let i = first + k;
                for (j, out) in row.iter_mut().enumerate() {
                    let [x, y] = at(i, j);
                    // How far the map moves between the neighbours, in the source's pixels.
                    let step = |before: Option<f64>, after: Option<f64>, here: f64| match (
                        before, after,
                    ) {
                        (Some(b), Some(a)) => (a - b).abs() * 0.5,
                        (None, Some(a)) => (a - here).abs(),
                        (Some(b), None) => (here - b).abs(),
                        (None, None) => 1.0,
                    };
                    let scale_x = step(
                        (j > 0).then(|| at(i, j - 1)[0]),
                        (j + 1 < map_width).then(|| at(i, j + 1)[0]),
                        x,
                    );
                    let scale_y = step(
                        (i > 0).then(|| at(i - 1, j)[1]),
                        (i + 1 < map_height).then(|| at(i + 1, j)[1]),
                        y,
                    );
                    *out = if scale_x > 1.0 && scale_y > 1.0 {
                        area_mean(source, width, height, [x, y], [scale_x, scale_y])
                    } else if contains(width, height, y, x) {
                        sample_linear(source, width, height, y as f32, x as f32)
                    } else {
                        fill
                    };
                }
            }
        });
    output
}

/// The mean of the source pixels that a box of the given size around a position covers, each
/// weighted by the part of it inside the box.
fn area_mean(
    source: &[[f32; 4]],
    width: usize,
    height: usize,
    [x, y]: [f64; 2],
    [scale_x, scale_y]: [f64; 2],
) -> [f32; 4] {
    let (half_width, half_height) = (scale_x * 0.5, scale_y * 0.5);
    let (x1, x2) = (x - half_width, x + half_width);
    let (y1, y2) = (y - half_height, y + half_height);
    let (first_x, last_x) = (x1 as i32, x2.ceil() as i32);
    let (first_y, last_y) = (y1 as i32, y2.ceil() as i32);

    let mut sum = [0.0f32; 4];
    let mut weights = 0.0f64;
    for by in first_y..last_y {
        if by < 0 || by as usize >= height {
            continue;
        }
        let occupied_y = (f64::from(by + 1).min(y2) - f64::from(by).max(y1)).max(0.0);
        for bx in first_x..last_x {
            if bx < 0 || bx as usize >= width {
                continue;
            }
            let occupied_x = (f64::from(bx + 1).min(x2) - f64::from(bx).max(x1)).max(0.0);
            let weight = occupied_y * occupied_x;
            let pixel = &source[by as usize * width + bx as usize];
            for (s, &v) in sum.iter_mut().zip(pixel) {
                // The product is taken in double precision and the sum in single.
                *s += (f64::from(v) * weight) as f32;
            }
            weights += weight;
        }
    }
    if weights > 0.0 {
        sum.iter_mut().for_each(|s| *s /= weights as f32);
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> Vec<[f32; 4]> {
        // 4x3 image whose red value is the column and green the row.
        (0..12)
            .map(|k| [(k % 4) as f32, (k / 4) as f32, 0.0, 1.0])
            .collect()
    }

    #[test]
    fn a_pixel_centre_gives_the_pixel() {
        let image = ramp();
        assert_eq!(sample_linear(&image, 4, 3, 2.0, 3.0), [3.0, 2.0, 0.0, 1.0]);
    }

    #[test]
    fn between_pixels_the_values_are_interpolated() {
        let image = ramp();
        let got = sample_linear(&image, 4, 3, 0.25, 1.5);
        assert!((got[0] - 1.5).abs() < 1e-6 && (got[1] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn the_edge_takes_the_pixels_that_are_left() {
        let image = ramp();
        // Half a pixel past the last column: only that column's pixels remain, scaled up.
        let got = sample_linear(&image, 4, 3, 1.0, 3.5);
        assert!((got[0] - 3.0).abs() < 1e-6);
        // Positions just before the first column count as inside; further out they do not.
        assert!(contains(4, 3, 1.0, -0.5));
        assert!(!contains(4, 3, 1.0, -1.5));
        assert!(!contains(4, 3, 1.0, 4.0));
    }

    #[test]
    fn a_map_that_shrinks_the_image_averages() {
        // Every second source pixel in both directions, over a 4x4 white and black pattern.
        let source: Vec<[f32; 4]> = (0..16)
            .map(|k| {
                let v = if (k % 4 + k / 4) % 2 == 0 { 1.0 } else { 0.0 };
                [v, v, v, 1.0]
            })
            .collect();
        let map: Vec<[f64; 2]> = (0..4)
            .map(|k| [f64::from(k % 2) * 2.0 + 1.0, f64::from(k / 2) * 2.0 + 1.0])
            .collect();
        let got = remap(&source, (4, 4), &map, (2, 2), [0.0; 4]);
        // Each output pixel is the mean of a box two pixels wide: neither black nor white.
        assert!(got.iter().all(|p| p[0] > 0.2 && p[0] < 0.8), "{got:?}");
    }

    #[test]
    fn a_position_outside_gets_the_fill() {
        let image = ramp();
        let got = remap(&image, (4, 3), &[[10.0, 1.0]], (1, 1), [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(got[0], [0.0; 4]);
    }
}
