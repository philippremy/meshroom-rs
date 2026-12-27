//! Putting the composed parts of a panorama together, filling what no image shows, and making
//! smaller versions. Ports what upstream's `panoramaMerging` and `panoramaPostProcessing` do.
//!
//! All of it works on a few rows at a time, for a panorama can be larger than the memory.

use std::ops::Range;

use av_image::{Error, StripReader, fill_holes};
use rayon::prelude::*;

use crate::raster::{Raster, Region};

/// The side of the squares the panorama is worked on in.
const TILE: usize = 256;
/// How often a tile is halved until it is a pixel.
const HALVINGS: usize = TILE.trailing_zeros() as usize;

type Pixel = [f32; 4];

/// A composed part of the panorama.
pub struct Part {
    pub region: Region,
    pub image: StripReader,
}

/// Puts the parts together, and gives `sink` the rows of the panorama from the top.
///
/// Where one part has all of a tile, the tile is taken from it. Elsewhere later parts go over
/// earlier ones until nothing is missing.
pub fn assemble(
    parts: &[Part],
    (width, height): (usize, usize),
    mut sink: impl FnMut(Vec<Pixel>) -> Result<(), Error>,
) -> Result<(), Error> {
    let round = width as i64;
    for top in (0..height).step_by(TILE) {
        let rows = top..(top + TILE).min(height);
        let mut near: Vec<(Region, Raster<Pixel>)> = Vec::new();
        for part in parts {
            let region = part.region;
            let first = (rows.start as i64).max(region.top);
            let last = (rows.end as i64).min(region.bottom());
            if first < last {
                let read = (first - region.top) as usize..(last - region.top) as usize;
                let count = read.len();
                let pixels = Raster::new(part.image.width, count, part.image.read(read)?);
                let region = Region {
                    left: region.left.rem_euclid(round),
                    top: first,
                    height: count as i64,
                    ..region
                };
                near.push((region, pixels));
            }
        }
        let columns: Vec<Range<usize>> = (0..width)
            .step_by(TILE)
            .map(|left| left..(left + TILE).min(width))
            .collect();
        let tiles: Vec<Vec<Pixel>> = columns
            .par_iter()
            .map(|columns| tile(&near, columns.clone(), rows.clone(), round))
            .collect();
        let mut strip = vec![[0.0; 4]; rows.len() * width];
        for (columns, tile) in columns.iter().zip(tiles) {
            for (row, pixels) in tile.chunks(columns.len()).enumerate() {
                strip[row * width..][columns.clone()].copy_from_slice(pixels);
            }
        }
        sink(strip)?;
    }
    Ok(())
}

fn tile(
    parts: &[(Region, Raster<Pixel>)],
    columns: Range<usize>,
    rows: Range<usize>,
    round: i64,
) -> Vec<Pixel> {
    let mut pixels = vec![[0.0f32; 4]; columns.len() * rows.len()];
    let mut missing = pixels.len();
    let whole = |region: &Region| {
        let start = (columns.start as i64 - region.left).rem_euclid(round);
        start + columns.len() as i64 <= region.width && region.height == rows.len() as i64
    };
    let parts = match parts.iter().position(|(region, _)| whole(region)) {
        Some(k) => &parts[k..=k],
        None => parts,
    };
    for (region, image) in parts {
        for (k, pixel) in pixels.iter_mut().enumerate() {
            let x = (columns.start + k % columns.len()) as i64;
            let y = (rows.start + k / columns.len()) as i64;
            let (x, y) = ((x - region.left).rem_euclid(round), y - region.top);
            if x >= region.width || y < 0 || y >= region.height {
                continue;
            }
            let [r, g, b, a] = image.at(x as usize, y as usize);
            if a > 0.9 {
                missing -= usize::from(pixel[3] < 0.1);
                *pixel = [r, g, b, 1.0];
            }
        }
        if missing == 0 {
            break;
        }
    }
    pixels
}

/// The panorama around one row of tiles, with a tile more on each side, at ever smaller
/// scales until each tile is a pixel.
struct Surroundings {
    levels: Vec<Raster<Pixel>>,
}

/// Rows of the panorama, of which the last few are kept.
struct Window<'a> {
    image: &'a StripReader,
    held: Vec<(usize, Vec<Pixel>)>,
}

impl Window<'_> {
    /// Around the row of tiles `row`.
    fn surroundings(&mut self, row: usize) -> Result<Surroundings, Error> {
        let (width, height) = (self.image.width, self.image.height);
        let across = (width.div_ceil(TILE) + 2) * TILE;
        self.held.retain(|(r, _)| r + 1 >= row);
        for r in row.saturating_sub(1)..row + 2 {
            if r * TILE < height && self.held.iter().all(|h| h.0 != r) {
                let rows = r * TILE..((r + 1) * TILE).min(height);
                self.held.push((r, self.image.read(rows)?));
            }
        }
        let mut region = Raster::filled(across, 3 * TILE, [0.0f32; 4]);
        for (r, pixels) in &self.held {
            let first = (r + 1 - row) * TILE;
            for (y, line) in pixels.chunks(width).enumerate() {
                let to = &mut region.values[(first + y) * across..][..across];
                for (x, pixel) in to.iter_mut().enumerate() {
                    // Round the panorama.
                    let x = (x as i64 - TILE as i64).rem_euclid(width as i64);
                    *pixel = line[x as usize];
                }
            }
        }
        let mut levels = vec![region];
        while levels.len() <= HALVINGS
            && let Some(last) = levels.last()
        {
            levels.push(halve(last));
        }
        Ok(Surroundings { levels })
    }
}

/// Every second pixel, each the mean of those around it that there are.
fn halve(image: &Raster<Pixel>) -> Raster<Pixel> {
    // The pixels before and after, turned back at the borders.
    let beside = |at: usize, size: usize| {
        let before = if at == 0 { 1 } else { at - 1 };
        let after = if at + 1 >= size { before } else { at + 1 };
        [(before, 0.25f32), (at, 0.5), (after, 0.25)]
    };
    Raster::from_fn(image.width / 2, image.height / 2, |x, y| {
        let mut sum = [0.0f32; 4];
        for (x, weight_x) in beside(2 * x, image.width) {
            let mut column = [0.0f32; 4];
            for (y, weight_y) in beside(2 * y, image.height) {
                let pixel = image.at(x, y);
                (0..4).for_each(|k| column[k] += pixel[k] * weight_y);
            }
            (0..4).for_each(|k| sum[k] += column[k] * weight_x);
        }
        let [r, g, b, a] = sum;
        if a > 0.0 {
            [r / a, g / a, b / a, 1.0]
        } else {
            sum
        }
    })
}

impl Surroundings {
    /// Fills what is missing at each scale from the next, starting with `coarsest`.
    fn fill(&mut self, coarsest: Raster<Pixel>) {
        if let Some(last) = self.levels.last_mut() {
            *last = coarsest;
        }
        for k in (1..self.levels.len()).rev() {
            let (finer, coarser) = self.levels.split_at_mut(k);
            let (Some(fine), Some(coarse)) = (finer.last_mut(), coarser.first()) else {
                return;
            };
            fine.rows_mut().enumerate().for_each(|(y, row)| {
                // The nearest of the coarser pixels, and the next nearest.
                let near_y = y / 2;
                let next_y = if y % 2 == 0 {
                    if near_y == 0 { 1 } else { near_y - 1 }
                } else {
                    (near_y + 1).min(coarse.height - 1)
                };
                for (x, pixel) in row.iter_mut().enumerate() {
                    if pixel[3] == 1.0 {
                        continue;
                    }
                    let near_x = x / 2;
                    let next_x = if x % 2 == 0 {
                        if near_x == 0 { 1 } else { near_x - 1 }
                    } else {
                        (near_x + 1).min(coarse.width - 1)
                    };
                    let line = |y: usize| {
                        let (near, next) = (coarse.at(near_x, y), coarse.at(next_x, y));
                        [0, 1, 2, 3].map(|k| near[k] * 0.75 + next[k] * 0.25)
                    };
                    let (near, next) = (line(near_y), line(next_y));
                    let mixed = [0, 1, 2, 3].map(|k| next[k] * 0.25 + near[k] * 0.75);
                    if mixed[3] > 0.0 {
                        *pixel = mixed.map(|v| v / mixed[3]);
                    }
                }
            });
        }
    }

    /// The row of tiles itself, at one of the scales.
    fn row(&self, level: usize, width: usize) -> Vec<Pixel> {
        let side = TILE >> level;
        self.levels[level]
            .cut(side, side, width >> level, side)
            .values
    }
}

/// Reads a panorama and gives `sink` its rows from the top, with those of as many smaller
/// versions as asked for, each half as large as the one before: the version's number, from 0
/// for the panorama itself, and its rows. The last rows can be past the end of the image. With
/// `fill`, what no image shows gets the colours around it.
pub fn finish(
    image: &StripReader,
    fill: bool,
    smaller: usize,
    mut sink: impl FnMut(usize, Vec<Pixel>) -> Result<(), Error>,
) -> Result<(), Error> {
    let (width, height) = (image.width, image.height);
    let (across, down) = (width.div_ceil(TILE), height.div_ceil(TILE));
    let window = || Window {
        image,
        held: Vec::new(),
    };

    // A pixel for each tile, all of them filled.
    let mut filled = None;
    if fill {
        let mut small = Vec::with_capacity(across * down);
        let mut window = window();
        for row in 0..down {
            let around = window.surroundings(row)?;
            let line = around.levels[HALVINGS].row(1);
            small.extend_from_slice(&line[1..=across]);
        }
        let mut colors: Vec<f32> = small.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
        let alpha: Vec<f32> = small.iter().map(|p| p[3]).collect();
        if alpha.iter().any(|&a| a > 0.0) {
            fill_holes(across, down, &mut colors, &alpha);
            let pixels = colors.as_chunks::<3>().0.iter();
            let pixels = pixels.map(|&[r, g, b]| [r, g, b, 1.0]).collect();
            filled = Some(Raster::new(across, down, pixels));
        }
    }

    let mut window = window();
    for row in 0..down {
        let mut around = window.surroundings(row)?;
        if let Some(filled) = &filled {
            around.fill(Raster::from_fn(across + 2, 3, |x, y| {
                let y = (row + y).wrapping_sub(1);
                if y >= down {
                    return [0.0; 4];
                }
                filled.at((x + across - 1) % across, y)
            }));
        }
        for level in 0..=smaller.min(HALVINGS) {
            sink(level, around.row(level, width))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use av_image::{Packing, Storage, StripWriter};
    use std::path::{Path, PathBuf};

    fn folder(name: &str) -> PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp")
            .join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn write(path: &Path, image: &Raster<Pixel>) -> StripReader {
        let size = (image.width, image.height);
        let none = Default::default();
        let mut writer = StripWriter::create(path, size, Storage::Float, Packing::Zip, &none);
        writer.write(image.values.clone()).unwrap();
        writer.finish().unwrap();
        StripReader::open(path).unwrap()
    }

    fn light(x: i64) -> f32 {
        1.0 + (x as f32 / 700.0 * std::f32::consts::TAU).sin()
    }

    #[test]
    fn parts_make_the_whole() {
        let folder = folder("test-assemble");
        let (width, height) = (700, 300);
        let parts: Vec<Part> = [(0i64, 0i64, 400, 300), (-350, 0, 380, 280)]
            .into_iter()
            .enumerate()
            .map(|(k, (left, top, w, h))| Part {
                region: Region {
                    left,
                    top,
                    width: w,
                    height: h,
                },
                image: write(
                    &folder.join(format!("{k}.exr")),
                    &Raster::from_fn(w as usize, h as usize, |x, y| {
                        [light(x as i64 + left), y as f32, 0.0, 1.0]
                    }),
                ),
            })
            .collect();
        let mut rows = Vec::new();
        assemble(&parts, (width, height), |strip| {
            rows.extend(strip);
            Ok(())
        })
        .unwrap();
        let whole = Raster::new(width, height, rows);
        for y in 0..height {
            for x in 0..width {
                let [r, g, _, a] = whole.at(x, y);
                let shown = x < 400 || y < 280;
                assert_eq!(a, f32::from(shown), "{x} {y}");
                if shown {
                    assert!((r - light(x as i64)).abs() < 1e-5 && g == y as f32);
                }
            }
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn holes_are_filled_and_smaller_versions_made() {
        let folder = folder("test-finish");
        let (width, height) = (700, 600);
        let image = Raster::from_fn(width, height, |x, y| {
            // A hole across the border, and nothing at the bottom.
            let hole = !(30..=670).contains(&x) && (200..260).contains(&y) || y > 500;
            if hole {
                [0.0; 4]
            } else {
                [light(x as i64), 1.0, 0.5, 1.0]
            }
        });
        let reader = write(&folder.join("image.exr"), &image);
        for fill in [false, true] {
            let mut versions = vec![Vec::new(); 3];
            finish(&reader, fill, 2, |k, rows| {
                versions[k].extend(rows);
                Ok(())
            })
            .unwrap();
            for (k, pixels) in versions.into_iter().enumerate() {
                let (w, h) = (width >> k, height >> k);
                let version = Raster::new(w, pixels.len() / w, pixels);
                assert!(version.height >= h);
                for y in 0..h {
                    for x in 0..w {
                        let [r, g, b, a] = version.at(x, y);
                        if fill || k == 0 {
                            let shown = image.at(x << k, y << k)[3] > 0.0;
                            assert!(!fill || a == 1.0, "{k} {x} {y}");
                            assert!(fill || (a == 1.0) == shown);
                            // Far from any image, the mean of much of it.
                            let near = if shown { 0.02 } else { 0.8 };
                            if a > 0.0 {
                                assert!((r - light((x << k) as i64)).abs() < near, "{x} {y} {r}");
                                assert!((g - 1.0).abs() < 1e-4 && (b - 0.5).abs() < 1e-4);
                            }
                        }
                    }
                }
            }
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
