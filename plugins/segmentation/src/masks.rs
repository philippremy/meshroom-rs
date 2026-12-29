//! Masks at the size of the image, made from what SAM 3 found.

use rayon::prelude::*;

/// A part of an image: columns and rows from the first up to, not with, the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Region {
    x: (usize, usize),
    y: (usize, usize),
}

impl Region {
    /// Larger by `margin` on every side, within an image of this size.
    fn grown(self, margin: usize, (width, height): (usize, usize)) -> Self {
        let grow = |(a, b): (usize, usize), size: usize| {
            (a.saturating_sub(margin), (b + margin).min(size))
        };
        Self {
            x: grow(self.x, width),
            y: grow(self.y, height),
        }
    }

    /// Where the pixels of an image of rows of `width` are that `on` holds for.
    fn of<T: Sync>(pixels: &[T], width: usize, on: impl Fn(&T) -> bool + Sync) -> Option<Self> {
        let rows = pixels.par_chunks(width).enumerate().filter_map(|(y, row)| {
            let first = row.iter().position(&on)?;
            let last = row.iter().rposition(&on)?;
            Some(Self {
                x: (first, last + 1),
                y: (y, y + 1),
            })
        });
        rows.reduce_with(|a, b| Self {
            x: (a.x.0.min(b.x.0), a.x.1.max(b.x.1)),
            y: (a.y.0.min(b.y.0), a.y.1.max(b.y.1)),
        })
    }

    fn width(self) -> usize {
        self.x.1 - self.x.0
    }

    fn height(self) -> usize {
        self.y.1 - self.y.0
    }
}

/// A mask that is empty outside of a region.
struct Part {
    region: Region,
    pixels: Vec<bool>,
}

impl Part {
    /// The pixels of `mask`, an image of rows of `width`, in the region.
    fn cut(mask: &[bool], width: usize, region: Region) -> Self {
        let pixels = (region.y.0..region.y.1)
            .flat_map(|y| &mask[y * width + region.x.0..y * width + region.x.1])
            .copied()
            .collect();
        Self { region, pixels }
    }

    /// Calls `each` with every pixel that is on and its place in an image of rows of `width`.
    fn on(&self, width: usize, mut each: impl FnMut(usize)) {
        for (y, row) in self.pixels.chunks(self.region.width()).enumerate() {
            let start = (self.region.y.0 + y) * width + self.region.x.0;
            for (x, _) in row.iter().enumerate().filter(|(_, on)| **on) {
                each(start + x);
            }
        }
    }
}

/// OpenCV's `MORPH_ELLIPSE` of this size: the pixels it has in each row, as the first and the
/// one after the last, from its centre.
fn ellipse(size: usize) -> Vec<(isize, isize)> {
    let radius = (size / 2) as f64;
    let centre = (size / 2) as isize;
    let inverse = if radius > 0.0 {
        1.0 / (radius * radius)
    } else {
        0.0
    };
    (0..size)
        .map(|row| {
            let dy = row as f64 - radius;
            let dx = radius * ((radius * radius - dy * dy) * inverse).max(0.0).sqrt();
            let dx = dx.round_ties_even() as isize;
            let last = (centre + dx + 1).min(size as isize);
            ((centre - dx).max(0) - centre, last - centre)
        })
        .collect()
}

/// Which pixels have one that is `wanted` under the kernel: OpenCV's `dilate` for `true`; what
/// is not under it for `false` is its `erode`. What is outside does not count.
fn touches(mask: &[bool], width: usize, size: usize, wanted: bool) -> Vec<bool> {
    let height = mask.len() / width;
    // How many there are in a row before each pixel.
    let mut before = vec![0u32; (width + 1) * height];
    before
        .par_chunks_mut(width + 1)
        .zip(mask.par_chunks(width))
        .for_each(|(sums, row)| {
            for x in 0..width {
                sums[x + 1] = sums[x] + u32::from(row[x] == wanted);
            }
        });
    let kernel = ellipse(size);
    let centre = (size / 2) as isize;
    let mut out = vec![false; mask.len()];
    out.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        for (i, &(first, last)) in kernel.iter().enumerate() {
            let line = y as isize + i as isize - centre;
            if line < 0 || line >= height as isize {
                continue;
            }
            let sums = &before[line as usize * (width + 1)..][..width + 1];
            if sums[width] == 0 {
                continue;
            }
            for (x, on) in row.iter_mut().enumerate() {
                let at = |d: isize| (x as isize + d).clamp(0, width as isize) as usize;
                *on |= sums[at(last)] > sums[at(first)];
            }
        }
    });
    out
}

fn dilate(mask: &[bool], width: usize, size: usize) -> Vec<bool> {
    touches(mask, width, size, true)
}

/// OpenCV's `MORPH_CLOSE`.
fn close(mask: &[bool], width: usize, size: usize) -> Vec<bool> {
    let mut out = touches(&dilate(mask, width, size), width, size, false);
    out.iter_mut().for_each(|on| *on = !*on);
    out
}

/// Where between which two of `side` values each of `size` pixels lies, as PyTorch's bilinear
/// interpolation has it (`align_corners=False`).
fn between(side: usize, size: usize) -> Vec<(usize, usize, f32)> {
    let scale = side as f32 / size as f32;
    (0..size)
        .map(|i| {
            let at = ((i as f32 + 0.5) * scale - 0.5).max(0.0);
            let first = (at as usize).min(side - 1);
            (first, (first + 1).min(side - 1), at - first as f32)
        })
        .collect()
}

/// Where a square image of `side` rows, stretched to the size of the image, is positive.
fn enlarge(logits: &[f32], side: usize, (width, height): (usize, usize)) -> Option<Part> {
    let small = Region::of(logits, side, |&v| v > 0.0)?.grown(1, (side, side));
    let (columns, rows) = (between(side, width), between(side, height));
    let within = |places: &[(usize, usize, f32)], (first, last): (usize, usize)| {
        let inside = |p: &(usize, usize, f32)| p.1 >= first && p.0 < last;
        let start = places.iter().position(inside)?;
        Some((start, places.iter().rposition(inside)? + 1))
    };
    let region = Region {
        x: within(&columns, small.x)?,
        y: within(&rows, small.y)?,
    };
    let mut pixels = vec![false; region.width() * region.height()];
    pixels
        .par_chunks_mut(region.width())
        .zip(&rows[region.y.0..region.y.1])
        .for_each(|(row, &(above, below, v))| {
            for (on, &(left, right, u)) in row.iter_mut().zip(&columns[region.x.0..region.x.1]) {
                let along = |line: usize| {
                    let line = &logits[line * side..];
                    line[left] * (1.0 - u) + line[right] * u
                };
                *on = along(above) * (1.0 - v) + along(below) * v > 0.0;
            }
        });
    Some(Part { region, pixels })
}

/// Adds what one prompt found to `mask`, the image's. Each instance is a square of `side` rows,
/// positive where it is.
///
/// Where instances touch, gaps between them are closed with a kernel of `bonding` pixels, if
/// that is not 0: upstream's `bond_masks`.
pub fn add(
    mask: &mut [bool],
    size: (usize, usize),
    instances: &[Vec<f32>],
    side: usize,
    bonding: usize,
) {
    let (width, height) = size;
    let parts: Vec<Part> = (instances.iter())
        .filter_map(|logits| enlarge(logits, side, size))
        .collect();
    if instances.len() < 2 || bonding == 0 {
        for part in &parts {
            part.on(width, |i| mask[i] = true);
        }
        return;
    }
    let mut all = vec![false; width * height];
    let mut touching = vec![0u16; width * height];
    for part in &parts {
        part.on(width, |i| all[i] = true);
        let region = part.region.grown(bonding, size);
        let mut around = Part {
            region,
            pixels: vec![false; region.width() * region.height()],
        };
        part.on(width, |i| {
            let (x, y) = (i % width - region.x.0, i / width - region.y.0);
            around.pixels[y * region.width() + x] = true;
        });
        around.pixels = dilate(&around.pixels, region.width(), bonding);
        around.on(width, |i| touching[i] += 1);
    }
    let conflict: Vec<bool> = touching.iter().map(|&n| n > 1).collect();
    drop(touching);
    if let Some(region) = Region::of(&conflict, width, |&on| on) {
        let region = region.grown(3 * bonding, size);
        let near = Part::cut(&conflict, width, region);
        let near = dilate(&near.pixels, region.width(), bonding);
        let mut closed = Part::cut(&all, width, region);
        closed.pixels = close(&closed.pixels, region.width(), bonding);
        for (on, near) in closed.pixels.iter_mut().zip(near) {
            *on &= near;
        }
        // Closing only adds pixels.
        closed.on(width, |i| all[i] = true);
    }
    for (on, found) in mask.iter_mut().zip(all) {
        *on |= found;
    }
}

/// Gives an image's pixels `color` where an instance is, a square of `side` rows that is
/// positive there.
pub fn paint(
    image: &mut [[f32; 3]],
    size: (usize, usize),
    instance: &[f32],
    side: usize,
    color: [f32; 3],
) {
    if let Some(part) = enlarge(instance, side, size) {
        part.on(size.0, |i| image[i] = color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernels_are_opencvs() {
        // cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5)) and (3, 3).
        assert_eq!(ellipse(5), [(0, 1), (-2, 3), (-2, 3), (-2, 3), (0, 1)]);
        assert_eq!(ellipse(3), [(0, 1), (-1, 2), (0, 1)]);
        assert_eq!(ellipse(1), [(0, 1)]);
    }

    /// A square of 8 values a side that is positive in some columns.
    fn columns(on: std::ops::Range<usize>) -> Vec<f32> {
        (0..64)
            .map(|i| if on.contains(&(i % 8)) { 1.0 } else { -1.0 })
            .collect()
    }

    #[test]
    fn instances_are_enlarged() {
        let mut mask = vec![false; 32 * 16];
        add(&mut mask, (32, 16), &[columns(2..4)], 8, 11);
        // Four pixels for a value; the edge is halfway between two values.
        let expected: Vec<bool> = (0..32 * 16).map(|i| (8..16).contains(&(i % 32))).collect();
        assert_eq!(mask, expected);
        add(&mut mask, (32, 16), &[vec![-1.0; 64]], 8, 11);
        assert_eq!(mask, expected);
    }

    #[test]
    fn gaps_between_instances_are_closed() {
        let size = (32, 32);
        let two = [columns(0..3), columns(4..8)];
        let filled = |bonding| {
            let mut mask = vec![false; 32 * 32];
            add(&mut mask, size, &two, 8, bonding);
            mask.iter().filter(|&&on| on).count()
        };
        assert_eq!(filled(0), 32 * 28);
        assert_eq!(filled(3), 32 * 28);
        assert_eq!(filled(11), 32 * 32);
    }
}
