//! Images of a few numbers per pixel, parts of the panorama, and the filter that image
//! pyramids are made with.

use rayon::prelude::*;

/// Values row by row from the top.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raster<T> {
    pub width: usize,
    pub height: usize,
    pub values: Vec<T>,
}

/// Red, green and blue.
pub type Rgb = [f32; 3];

impl<T: Copy + Send + Sync> Raster<T> {
    pub fn filled(width: usize, height: usize, value: T) -> Self {
        Self {
            width,
            height,
            values: vec![value; width * height],
        }
    }

    pub fn new(width: usize, height: usize, values: Vec<T>) -> Self {
        assert_eq!(values.len(), width * height);
        Self {
            width,
            height,
            values,
        }
    }

    /// Made from a function of the column and row.
    pub fn from_fn(width: usize, height: usize, value: impl Fn(usize, usize) -> T + Sync) -> Self
    where
        T: Default,
    {
        let mut made = Self::filled(width, height, T::default());
        made.rows_mut().enumerate().for_each(|(y, row)| {
            for (x, v) in row.iter_mut().enumerate() {
                *v = value(x, y);
            }
        });
        made
    }

    pub fn at(&self, x: usize, y: usize) -> T {
        self.values[y * self.width + x]
    }

    pub fn row(&self, y: usize) -> &[T] {
        &self.values[y * self.width..(y + 1) * self.width]
    }

    pub fn rows_mut(&mut self) -> impl IndexedParallelIterator<Item = &mut [T]> {
        self.values.par_chunks_mut(self.width.max(1))
    }

    /// The part of the image at a place, of a size.
    pub fn cut(&self, left: usize, top: usize, width: usize, height: usize) -> Self {
        let mut values = Vec::with_capacity(width * height);
        for y in top..top + height {
            values.extend_from_slice(&self.row(y)[left..left + width]);
        }
        Self::new(width, height, values)
    }

    /// Every second pixel of every second row. The size is that of the new image.
    pub fn halved(&self, width: usize, height: usize) -> Self
    where
        T: Default,
    {
        Self::from_fn(width, height, |x, y| self.at(2 * x, 2 * y))
    }
}

impl<const N: usize> Raster<[f32; N]>
where
    [f32; N]: Default,
{
    /// The pixels spread out over an image of about twice the size, with zeros between them.
    pub fn doubled(&self, width: usize, height: usize) -> Self {
        Self::from_fn(width, height, |x, y| {
            if x % 2 == 0 && y % 2 == 0 && x / 2 < self.width && y / 2 < self.height {
                self.at(x / 2, y / 2)
            } else {
                [0.0; N]
            }
        })
    }

    /// Smoothed by the weights 1, 4, 6, 4, 1 in both directions. The image goes on mirrored
    /// past its borders.
    pub fn smoothed(&self) -> Self {
        const KERNEL: [f32; 5] = [1.0 / 16.0, 0.25, 0.375, 0.25, 1.0 / 16.0];
        let (width, height) = (self.width, self.height);
        let mut across = Self::filled(width, height, [0.0; N]);
        across.rows_mut().enumerate().for_each(|(y, row)| {
            let source = self.row(y);
            for (x, out) in row.iter_mut().enumerate() {
                if x >= 2 && x + 2 < width {
                    for (k, value) in source[x - 2..x + 3].iter().enumerate() {
                        add(out, value, KERNEL[k]);
                    }
                } else {
                    for (k, &weight) in KERNEL.iter().enumerate() {
                        add(out, &source[mirrored(x + k, width)], weight);
                    }
                }
            }
        });
        let mut down = Self::filled(width, height, [0.0; N]);
        down.rows_mut().enumerate().for_each(|(y, row)| {
            for (k, &weight) in KERNEL.iter().enumerate() {
                let source = across.row(mirrored(y + k, height));
                for (out, value) in row.iter_mut().zip(source) {
                    add(out, value, weight);
                }
            }
        });
        down
    }
}

fn add<const N: usize>(sum: &mut [f32; N], value: &[f32; N], weight: f32) {
    for (s, v) in sum.iter_mut().zip(value) {
        *s += weight * v;
    }
}

/// The place two before `shifted`, turned back at the borders of `size`.
fn mirrored(shifted: usize, size: usize) -> usize {
    let at = shifted.abs_diff(2);
    if at < size {
        at
    } else {
        (2 * size).saturating_sub(2 + at).min(size - 1)
    }
}

/// A part of the panorama. As the panorama goes round, it can start before its left border or
/// end after the right one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Region {
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
}

impl Region {
    /// The column after the last.
    pub fn right(&self) -> i64 {
        self.left + self.width
    }

    /// The row after the last.
    pub fn bottom(&self) -> i64 {
        self.top + self.height
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    fn between(left: i64, top: i64, right: i64, bottom: i64) -> Self {
        Self {
            left,
            top,
            width: right - left,
            height: bottom - top,
        }
    }

    pub fn moved(self, by: i64) -> Self {
        Self {
            left: self.left + by,
            ..self
        }
    }

    pub fn common(&self, other: &Self) -> Self {
        Self::between(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right().min(other.right()),
            self.bottom().min(other.bottom()),
        )
    }

    /// The smallest region that holds both.
    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Self::between(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right().max(other.right()),
            self.bottom().max(other.bottom()),
        )
    }

    /// The region that starts and ends at multiples of `step`, and `border` steps more on
    /// each side.
    pub fn widened(&self, step: i64, border: i64) -> Self {
        let down = |v: i64| (v.div_euclid(step) - border) * step;
        let up = |v: i64| (-(-v).div_euclid(step) + border) * step;
        Self::between(
            down(self.left),
            down(self.top),
            up(self.right()),
            up(self.bottom()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothing_mirrors_at_the_borders() {
        let ramp = Raster::from_fn(6, 5, |x, y| [x as f32 + 10.0 * y as f32]);
        let smooth = ramp.smoothed();
        assert!((smooth.at(3, 2)[0] - 23.0).abs() < 1e-5);
        // 2 1 0 1 2 weighted 1 4 6 4 1.
        assert!((smooth.at(0, 2)[0] - 20.75).abs() < 1e-5);
        assert!((smooth.at(5, 2)[0] - 24.25).abs() < 1e-5);
        assert!((smooth.at(3, 4)[0] - 35.5).abs() < 1e-5);
        let flat = Raster::filled(9, 7, [0.5; 3]);
        assert_eq!(flat.smoothed(), flat);
        assert_eq!(flat.halved(5, 4).doubled(9, 7).at(4, 2), [0.5; 3]);
        assert_eq!(flat.halved(5, 4).doubled(9, 7).at(3, 2), [0.0; 3]);
    }

    #[test]
    fn regions_widen_to_whole_steps() {
        let region = Region {
            left: -3,
            top: 8,
            width: 12,
            height: 8,
        };
        let wide = region.widened(8, 1);
        assert_eq!((wide.left, wide.right()), (-16, 24));
        assert_eq!((wide.top, wide.bottom()), (0, 24));
        assert_eq!(region.union(&Region::default()), region);
        assert!(region.common(&region.moved(12)).is_empty());
    }
}
