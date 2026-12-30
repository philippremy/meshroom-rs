//! Corners of squares, wherever they are in the image.

use std::f64::consts::TAU;

use av_image::{Filter, RgbImage, resize_with};
use nalgebra::{Matrix2, SMatrix, SVector, Vector2};
use rayon::prelude::*;

use super::Corner;

/// Two finds this close, in pixels, are the same corner.
const SAME_FIND: f64 = 5.0;
/// The same after fitting.
const SAME_CORNER: f64 = 2.0;
/// How much weaker than the strongest a response may be.
const WEAKEST: f32 = 0.1;

type Matrix6 = SMatrix<f64, 6, 6>;
type Vector6 = SVector<f64, 6>;

/// A gray image. Positions in it are of the middle of pixels.
pub(super) struct Gray {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl Gray {
    pub(super) fn of(image: &RgbImage) -> Self {
        let gray = |&[r, g, b]: &[u8; 3]| {
            let [r, g, b] = [r, g, b].map(f64::from);
            // In whole steps, as upstream's.
            f32::from((0.299 * r + 0.587 * g + 0.114 * b) as u8)
        };
        Self {
            width: image.width,
            height: image.height,
            values: image.pixels.iter().map(gray).collect(),
        }
    }

    fn largest(&self) -> f32 {
        self.values
            .iter()
            .copied()
            .fold(f32::MIN_POSITIVE, f32::max)
    }

    /// The image from 0 to 1.
    fn normalized(&self) -> Self {
        let max = self.largest();
        let min = self.values.iter().copied().fold(f32::MAX, f32::min);
        self.with(
            self.values
                .iter()
                .map(|v| (v - min) / (max - min))
                .collect(),
        )
    }

    fn with(&self, values: Vec<f32>) -> Self {
        Self {
            width: self.width,
            height: self.height,
            values,
        }
    }

    fn resized(&self, scale: f64) -> Self {
        let width = (self.width as f64 * scale) as usize;
        let height = (self.height as f64 * scale) as usize;
        let (w, h) = (self.width, self.height);
        Self {
            width,
            height,
            values: resize_with(&self.values, w, h, 1, width, height, Filter::Lanczos3),
        }
    }

    /// An image made row by row: `row` is given the row's number and the values to fill.
    fn by_rows(&self, row: impl Fn(usize, &mut [f32]) + Sync) -> Self {
        let mut values = vec![0.0; self.values.len()];
        (values.par_chunks_mut(self.width.max(1)).enumerate()).for_each(|(y, out)| row(y, out));
        self.with(values)
    }

    fn row(&self, y: usize) -> &[f32] {
        &self.values[y * self.width..][..self.width]
    }

    /// Half the difference of the pixels left and right.
    fn x_derivative(&self) -> Self {
        self.by_rows(|y, out| {
            let row = self.row(y);
            let last = row.len() - 1;
            for (x, out) in out.iter_mut().enumerate() {
                *out = (row[(x + 1).min(last)] - row[x.saturating_sub(1)]) * 0.5;
            }
        })
    }

    /// Half the difference of the pixels above and below.
    fn y_derivative(&self) -> Self {
        self.by_rows(|y, out| {
            let above = self.row(y.saturating_sub(1));
            let below = self.row((y + 1).min(self.height - 1));
            for ((out, below), above) in out.iter_mut().zip(below).zip(above) {
                *out = (below - above) * 0.5;
            }
        })
    }

    /// Smoothed by a Gaussian of 1.5 pixels cut at twice that, the image mirrored at its borders.
    fn smoothed(&self) -> Self {
        const RADIUS: usize = 3;
        let kernel: [f64; 2 * RADIUS + 1] = std::array::from_fn(|i| {
            let distance = i as f64 - RADIUS as f64;
            (-distance * distance / (2.0 * 1.5 * 1.5)).exp()
        });
        let sum: f64 = kernel.iter().sum();
        let kernel = kernel.map(|k| (k / sum) as f32);
        let mirrored = |i: usize, size: usize| {
            let last = size as isize - 1;
            let i = (i as isize - RADIUS as isize).abs();
            (if i > last { 2 * last - i } else { i }).clamp(0, last) as usize
        };
        let columns = self.by_rows(|y, out| {
            for (i, k) in kernel.iter().enumerate() {
                let row = self.row(mirrored(y + i, self.height));
                for (out, v) in out.iter_mut().zip(row) {
                    *out += k * v;
                }
            }
        });
        columns.by_rows(|y, out| {
            let row = columns.row(y);
            for (x, out) in out.iter_mut().enumerate() {
                *out = (kernel.iter().enumerate())
                    .map(|(i, k)| k * row[mirrored(x + i, row.len())])
                    .sum();
            }
        })
    }

    /// Smoothed by a cone of `CONE` pixels, which leaves a saddle at each corner.
    fn coned(&self) -> Self {
        let mut kernel = Vec::new();
        for y in -CONE..=CONE {
            for x in -CONE..=CONE {
                let distance = f64::from(x * x + y * y).sqrt();
                kernel.push((f64::from(CONE + 1) - distance).max(0.0));
            }
        }
        let sum: f64 = kernel.iter().sum();
        let kernel: Vec<f32> = kernel.iter().map(|k| (k / sum) as f32).collect();
        let size = (2 * CONE + 1) as usize;
        self.by_rows(|y, out| {
            let last = self.width - 1;
            for (i, weights) in kernel.chunks_exact(size).enumerate() {
                let y = (y + i).saturating_sub(CONE as usize).min(self.height - 1);
                let row = self.row(y);
                for (x, out) in out.iter_mut().enumerate() {
                    for (j, k) in weights.iter().enumerate() {
                        *out += k * row[(x + j).saturating_sub(CONE as usize).min(last)];
                    }
                }
            }
        })
    }

    /// The value between pixels. The position must be in the image.
    fn sample(&self, p: Vector2<f64>) -> f64 {
        let limit = |v: f64, size: usize| v.clamp(0.0, size as f64 - 1.0);
        let (x, y) = (limit(p.x, self.width), limit(p.y, self.height));
        let (left, top) = (x as usize, y as usize);
        let (dx, dy) = (x - left as f64, y - top as f64);
        let (right, bottom) = (
            (left + 1).min(self.width - 1),
            (top + 1).min(self.height - 1),
        );
        let at = |x: usize, y: usize| f64::from(self.values[y * self.width + x]);
        let above = at(left, top) * (1.0 - dx) + at(right, top) * dx;
        let below = at(left, bottom) * (1.0 - dx) + at(right, bottom) * dx;
        above * (1.0 - dy) + below * dy
    }

    /// Whether a position is at least this far from the outermost pixels.
    fn is_inside(&self, p: Vector2<f64>, margin: f64) -> bool {
        p.x >= margin
            && p.y >= margin
            && p.x < self.width as f64 - margin
            && p.y < self.height as f64 - margin
    }
}

/// The corners of an image, found at its full size, at three quarters, and at `levels - 1`
/// halves of halves.
pub(super) fn find(image: &Gray, levels: usize, peak_radius: usize) -> Vec<Corner> {
    let halves = (1..levels).map(|level| 0.5f64.powi(level as i32));
    let mut found: Vec<(Vector2<f64>, f64)> = Vec::new();
    for scale in [1.0, 0.75].into_iter().chain(halves) {
        for p in find_at(image, scale, peak_radius) {
            // The larger image, which comes first, has the better position.
            if found
                .iter()
                .all(|(other, _)| (other - p).norm() >= SAME_FIND)
            {
                found.push((p, scale));
            }
        }
    }

    let smooth = image.normalized().coned();
    let fitted: Vec<Corner> = (found.par_iter())
        .filter_map(|&(p, scale)| {
            let position = fit(&smooth, p)?;
            Some(Corner {
                // From the middle of the pixel to the image's corner.
                position: position.add_scalar(0.5),
                directions: directions(&smooth, position).unwrap_or_default(),
                scale,
            })
        })
        .collect();
    (fitted.iter().enumerate())
        .filter(|(i, corner)| {
            fitted[i + 1..]
                .iter()
                .all(|other| (other.position - corner.position).norm() >= SAME_CORNER)
        })
        .map(|(_, corner)| *corner)
        .collect()
}

/// Corners in the image made smaller, as positions in the full one.
fn find_at(image: &Gray, scale: f64, peak_radius: usize) -> Vec<Vector2<f64>> {
    let image = if scale == 1.0 {
        image.normalized()
    } else {
        let resized = image.resized(scale);
        if resized.values.is_empty() {
            return Vec::new();
        }
        resized.normalized()
    };
    let peaks = peaks(&response(&image), peak_radius);
    (refine(&image, &peaks).into_iter())
        .filter(|&p| is_crossing(&image, p))
        .map(|p| (p.add_scalar(0.5) / scale).add_scalar(-0.5))
        .collect()
}

/// How strongly the image bends up in one direction and down in the one across, as at a corner of
/// squares, at any angle. For upright squares it is half of upstream's response, which vanishes
/// for those turned by 45 degrees.
fn response(image: &Gray) -> Gray {
    let smooth = image.smoothed();
    let (gx, gy) = (smooth.x_derivative(), smooth.y_derivative());
    let (gxx, gxy, gyy) = (gx.x_derivative(), gy.x_derivative(), gy.y_derivative());
    gxx.by_rows(|y, out| {
        let rows = gxx.row(y).iter().zip(gxy.row(y)).zip(gyy.row(y));
        for (out, ((xx, xy), yy)) in out.iter_mut().zip(rows) {
            *out = (xy * xy - xx * yy).max(0.0).sqrt();
        }
    })
}

/// The pixels with the strongest response around.
fn peaks(response: &Gray, radius: usize) -> Vec<Vector2<f64>> {
    let threshold = response.largest() * WEAKEST;
    let (width, height) = (response.width, response.height);
    (radius..height.saturating_sub(radius))
        .into_par_iter()
        .flat_map_iter(|y| {
            (radius..width.saturating_sub(radius)).filter_map(move |x| {
                let value = response.row(y)[x];
                let is_peak = value > threshold
                    && (y - radius..=y + radius).all(|y| {
                        (response.row(y)[x - radius..=x + radius].iter()).all(|&v| v <= value)
                    });
                is_peak.then(|| Vector2::new(x as f64, y as f64))
            })
        })
        .collect()
}

/// Moves each corner to the point that the gradients around it are at right angles to the way to.
fn refine(image: &Gray, corners: &[Vector2<f64>]) -> Vec<Vector2<f64>> {
    const RADIUS: i32 = 5;
    let (gx, gy) = (image.x_derivative(), image.y_derivative());
    (corners.iter())
        .filter(|&&p| image.is_inside(p, f64::from(RADIUS)))
        .filter_map(|&p| {
            let mut a = Matrix2::zeros();
            let mut b = Vector2::zeros();
            for dy in -RADIUS..=RADIUS {
                for dx in -RADIUS..=RADIUS {
                    if (dx, dy) == (0, 0) {
                        continue;
                    }
                    let q = p + Vector2::new(f64::from(dx), f64::from(dy));
                    let index = q.y as usize * image.width + q.x as usize;
                    let gradient =
                        Vector2::new(f64::from(gx.values[index]), f64::from(gy.values[index]));
                    let norm = gradient.norm();
                    if norm < 0.01 {
                        continue;
                    }
                    let direction = gradient / norm;
                    let outer = direction * direction.transpose();
                    a += outer;
                    b += outer * q;
                }
            }
            let moved = a.try_inverse()? * b;
            ((moved - p).norm() <= f64::from(RADIUS)).then_some(moved)
        })
        .collect()
}

/// Whether bright and dark alternate twice on a circle around a point.
fn is_crossing(image: &Gray, p: Vector2<f64>) -> bool {
    const SAMPLES: usize = 50;
    let values: [f64; SAMPLES] = std::array::from_fn(|i| {
        let (sin, cos) = (TAU * i as f64 / SAMPLES as f64).sin_cos();
        image.sample(p + Vector2::new(cos, sin) * 5.0)
    });
    let min = values.iter().copied().fold(f64::MAX, f64::min);
    let max = values.iter().copied().fold(f64::MIN, f64::max);
    let middle = 0.5 * (min + max);
    let changes = (0..SAMPLES)
        .filter(|&i| (values[i] - middle) * (values[(i + 1) % SAMPLES] - middle) < 0.0)
        .count();
    changes == 4
}

/// Half the size of the patches corners are fitted to.
const CONE: i32 = 4;

/// The offsets in a patch, with the values there.
fn patch(image: &Gray, center: Vector2<f64>) -> impl Iterator<Item = (f64, f64, f64)> + '_ {
    (-CONE..=CONE).flat_map(move |y| {
        (-CONE..=CONE).map(move |x| {
            let (x, y) = (f64::from(x), f64::from(y));
            (x, y, image.sample(center + Vector2::new(x, y)))
        })
    })
}

/// The quadric in x and y with the least squares to values.
fn least_squares(rows: impl Iterator<Item = (Vector6, f64)>) -> Option<Vector6> {
    let mut a = Matrix6::zeros();
    let mut b = Vector6::zeros();
    for (row, value) in rows {
        a += row * row.transpose();
        b += row * value;
    }
    Some(a.cholesky()?.solve(&b))
}

/// The saddle point next to `p`, if there is one.
fn fit(smooth: &Gray, mut p: Vector2<f64>) -> Option<Vector2<f64>> {
    for _ in 0..20 {
        let quadric = least_squares(
            patch(smooth, p)
                .map(|(x, y, value)| (Vector6::new(x * x, x * y, y * y, x, y, 1.0), value)),
        )?;
        let hessian = Matrix2::new(2.0 * quadric[0], quadric[1], quadric[1], 2.0 * quadric[2]);
        // A saddle bends up one way and down the other.
        if hessian.determinant() > -1e-6 {
            return None;
        }
        let step = -(hessian.try_inverse()? * Vector2::new(quadric[3], quadric[4]));
        p += step;
        if !smooth.is_inside(p, f64::from(CONE)) {
            return None;
        }
        if step.norm() < 1e-5 {
            break;
        }
    }
    Some(p)
}

/// The two directions in which a saddle is level: those of the edges.
fn directions(smooth: &Gray, p: Vector2<f64>) -> Option<[Vector2<f64>; 2]> {
    let quadric = least_squares(
        patch(smooth, p)
            // Upstream leaves this diagonal out.
            .filter(|(x, y, _)| x != y)
            .map(|(x, y, value)| {
                let row = Vector6::new(1.0, x, y, 2.0 * x * y, x * x - y * y, x * x + y * y);
                (row, 2.0 * value - 1.0)
            }),
    )?;
    let (sine, cosine, bowl) = (quadric[3], quadric[4], quadric[5]);
    let strength = sine.hypot(cosine);
    let half_opening = (-bowl / strength).acos() * 0.5;
    let axis = sine.atan2(cosine) * 0.5;
    let direction = |angle: f64| Vector2::new(angle.cos(), angle.sin());
    (half_opening.is_finite()).then(|| {
        [
            direction(axis - half_opening),
            direction(axis + half_opening),
        ]
    })
}
