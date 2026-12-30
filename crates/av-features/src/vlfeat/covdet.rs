//! `covdet.c`, as far as the DSP-SIFT describer uses it: the Difference of Gaussians
//! detector, feature orientations and the extraction of normalized patches. Affine
//! shape adaptation and the other detectors are not ported.

use std::f64::consts::PI;

use rayon::prelude::*;

use super::Buffers;
use super::imopv::{self, Gradient};
use super::math;
use super::parallel::{PARALLEL_PIXELS, collect_rows, for_rows};
use super::scalespace::{Geometry, ScaleSpace};

/// The smoothing of the first level, before the factor of one level step.
const BASE_SIGMA: f64 = 1.6;
/// The size of the smallest octave.
const MIN_OCTAVE_SIZE: f64 = 16.0;
/// Features closer than this fraction of their scale suppress each other.
const SUPPRESSION: f64 = 0.5;

const ORIENTATION_RESOLUTION: usize = 20;
const ORIENTATION_SIDE: usize = 2 * ORIENTATION_RESOLUTION + 1;
const ORIENTATION_EXTENT: f64 = 9.0;
const ORIENTATION_SIGMA: f64 = 1.0;
const ORIENTATION_BINS: usize = 36;
const MAX_ORIENTATIONS: usize = 4;

/// A feature's frame: its center, and the matrix (by columns `a11 a21`, `a12 a22`)
/// that maps the unit circle to its shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub a11: f32,
    pub a12: f32,
    pub a21: f32,
    pub a22: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feature {
    pub frame: Frame,
    /// The detection scale.
    pub sigma: f32,
    pub peak_score: f32,
    pub edge_score: f32,
    pub orientation_score: f32,
}

pub struct Options {
    pub first_octave: i32,
    /// Levels per octave.
    pub octave_resolution: usize,
    pub peak_threshold: f64,
    pub edge_threshold: f64,
}

/// An orientation of a feature, `vl_covdet_extract_orientations_for_frame`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Orientation {
    pub angle: f64,
    pub score: f64,
}

/// The detector with the scale space of one image.
pub struct Detector {
    scales: ScaleSpace,
    peak_threshold: f64,
    edge_threshold: f64,
    /// Gaussian weights of the orientation patch.
    mask: Vec<f32>,
}

impl Detector {
    /// `None` if the image is too small for a single octave.
    pub fn new(
        image: &[f32],
        width: usize,
        height: usize,
        options: &Options,
        buffers: &mut Buffers,
    ) -> Option<Detector> {
        let smaller = width.min(height) as f64 - 1.0;
        let last_octave = (smaller / (MIN_OCTAVE_SIZE - 1.0)).log2().floor();
        let first_octave = options.first_octave;
        if !(last_octave >= f64::from(first_octave) && last_octave >= 0.0) {
            return None;
        }
        let resolution = options.octave_resolution;
        let geometry = Geometry {
            width,
            height,
            first_octave,
            last_octave: last_octave as i32,
            resolution,
            first_level: -1,
            last_level: resolution as i32 + 1,
            base_sigma: BASE_SIGMA * (1.0 / resolution as f64).exp2(),
        };
        Some(Detector {
            scales: ScaleSpace::new(geometry, image, buffers),
            peak_threshold: options.peak_threshold,
            edge_threshold: options.edge_threshold,
            mask: orientation_mask(),
        })
    }

    /// Gives the buffers back, for the next image.
    pub fn recycle(self, buffers: &mut Buffers) {
        buffers.octaves = self.scales.into_octaves();
    }

    /// The extrema of the Difference of Gaussians, without those that have a stronger
    /// neighbour. They have no orientation yet.
    pub fn detect(&self, buffers: &mut Buffers) -> Vec<Feature> {
        let geometry = &self.scales.geometry;
        let resolution = geometry.resolution;
        let mut features = Vec::new();
        for o in geometry.first_octave..=geometry.last_octave {
            let (width, height) = geometry.octave_size(o);
            let size = width * height;
            if size == 0 {
                continue;
            }
            let step = f64::from(o).exp2();
            let depth = resolution + 2;
            let dog = &mut buffers.differences;
            dog.resize(size * depth, 0.0);
            for (s, out) in dog.chunks_exact_mut(size).enumerate() {
                let s = s as i32 + geometry.first_level;
                let upper = self.scales.level(o, s + 1);
                let lower = self.scales.level(o, s);
                for_rows(
                    out,
                    width,
                    || (),
                    |(), y, out| {
                        let range = y * width..(y + 1) * width;
                        let levels = upper[range.clone()].iter().zip(&lower[range]);
                        for (out, (&upper, &lower)) in out.iter_mut().zip(levels) {
                            // The other way around than in sift.c.
                            *out = lower - upper;
                        }
                    },
                );
            }
            let cube = Cube {
                values: dog,
                width,
                height,
                depth,
            };
            let neighbours = cube.neighbours();
            let threshold = 0.8 * self.peak_threshold;
            // Rows of all levels, in storage order.
            let rows = (depth - 2) * height.saturating_sub(2);
            collect_rows(
                &mut features,
                rows,
                size >= PARALLEL_PIXELS,
                |row, found| {
                    let z = 1 + row / (height - 2);
                    let y = 1 + row % (height - 2);
                    cube.extrema_in_row(&neighbours, threshold, y, z, |x| {
                        let Some(refined) = cube.refine(x, y, z) else {
                            return;
                        };
                        if f64::from(refined.peak_score.abs()) > self.peak_threshold
                            && f64::from(refined.edge_score) < self.edge_threshold
                        {
                            // In single precision, as upstream's types have it.
                            let level = refined.z + geometry.first_level as f32;
                            let exponent = o as f32 + level / resolution as f32;
                            let sigma = (geometry.base_sigma * f64::from(exponent).exp2()) as f32;
                            found.push(Feature {
                                frame: Frame {
                                    x: (f64::from(refined.x) * step) as f32,
                                    y: (f64::from(refined.y) * step) as f32,
                                    a11: sigma,
                                    a12: 0.0,
                                    a21: 0.0,
                                    a22: sigma,
                                },
                                sigma,
                                peak_score: refined.peak_score,
                                edge_score: refined.edge_score,
                                orientation_score: 0.0,
                            });
                        }
                    });
                },
            );
        }
        suppress_non_extrema(&mut features);
        features
    }

    /// Whether the square of half side `margin` in the frame's coordinates lies inside
    /// the image (`vl_covdet_drop_features_outside`).
    pub fn is_inside(&self, frame: &Frame, margin: f64) -> bool {
        let geometry = &self.scales.geometry;
        let [x0, x1, y0, y1] = bounding_box(
            affine(frame),
            [f64::from(frame.x), f64::from(frame.y)],
            margin,
        );
        0.0 <= x0
            && x1 <= (geometry.width - 1) as f64
            && 0.0 <= y0
            && y1 <= (geometry.height - 1) as f64
    }

    /// Gives every feature its dominant orientation, and appends a copy for each
    /// further one (`vl_covdet_extract_orientations`).
    pub fn orient(&self, features: &mut Vec<Feature>) {
        let found: Vec<Vec<Orientation>> = features
            .par_iter()
            .map(|feature| self.orientations(&feature.frame))
            .collect();
        for (i, orientations) in found.iter().enumerate() {
            let feature = features[i];
            for (j, orientation) in orientations.iter().enumerate() {
                let [a11, a21, a12, a22] = affine(&feature.frame);
                let (r2, r1) = (orientation.angle.sin(), orientation.angle.cos());
                let mut oriented = feature;
                oriented.orientation_score = orientation.score as f32;
                oriented.frame.a11 = a11.mul_add(r1, a12 * r2) as f32;
                oriented.frame.a21 = a21.mul_add(r1, a22 * r2) as f32;
                oriented.frame.a12 = (-a11).mul_add(r2, a12 * r1) as f32;
                oriented.frame.a22 = (-a21).mul_add(r2, a22 * r1) as f32;
                if j == 0 {
                    features[i] = oriented;
                } else {
                    features.push(oriented);
                }
            }
        }
    }

    /// Up to four dominant gradient orientations around the frame, strongest first.
    pub fn orientations(&self, frame: &Frame) -> Vec<Orientation> {
        let svd = math::svd2(affine(frame));
        let [u11, u21, u12, u22] = svd.u;
        let [major, minor] = svd.s;
        let shape = [u11 * major, u21 * major, u12 * minor, u22 * minor];
        let theta0 = svd.v[1].atan2(svd.v[0]);

        let side = ORIENTATION_SIDE;
        let mut patch = vec![0.0f32; side * side];
        let [sigma1, sigma2] = self.extract(
            &mut patch,
            ORIENTATION_RESOLUTION,
            ORIENTATION_EXTENT,
            ORIENTATION_SIGMA,
            shape,
            [f64::from(frame.x), f64::from(frame.y)],
            svd.s,
        );
        // What is missing to the smoothing wanted. Upstream's compiler rounds the
        // square on its own here, since the other one is the constant 1.
        let missing = |sigma: f64| {
            (ORIENTATION_SIGMA * ORIENTATION_SIGMA - sigma * sigma)
                .max(0.0)
                .sqrt()
        };
        let stephat = ORIENTATION_EXTENT / ORIENTATION_RESOLUTION as f64;
        imopv::smooth(
            &mut patch,
            side,
            side,
            missing(sigma1) / stephat,
            missing(sigma2) / stephat,
            &mut Vec::new(),
        );
        let mut gradient = vec![Gradient::default(); side * side];
        imopv::polar_gradient(&patch, side, side, &mut gradient);

        let bins = ORIENTATION_BINS;
        let bin_extent = 2.0 * PI / bins as f64;
        let mut histogram = [0.0f64; ORIENTATION_BINS];
        for (&[modulus, angle], &weight) in gradient.iter().zip(&self.mask) {
            let x = f64::from(angle) / bin_extent;
            let bin = x.floor() as usize;
            let w2 = x - bin as f64;
            let w1 = 1.0 - w2;
            let value = f64::from(modulus) * f64::from(weight);
            histogram[bin % bins] = w1.mul_add(value, histogram[bin % bins]);
            histogram[(bin + 1) % bins] = w2.mul_add(value, histogram[(bin + 1) % bins]);
        }
        smooth_circular(&mut histogram);

        let mut found: Vec<Orientation> = histogram_peaks(&histogram)
            .map(|(i, offset, score)| Orientation {
                angle: bin_extent.mul_add(i as f64 + offset, theta0),
                score,
            })
            .take(MAX_ORIENTATIONS)
            .collect();
        // Stable, as the C library's qsort is for so few elements.
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        found
    }

    /// The image around `frame`, warped so that the frame becomes the unit circle
    /// (`vl_covdet_extract_patch_for_frame`): `2·resolution + 1` samples per side over
    /// `-extent..=extent`, taken from the level that suits the smoothing `sigma`.
    ///
    /// `patch` must hold a side squared.
    pub fn patch(
        &self,
        patch: &mut [f32],
        resolution: usize,
        extent: f64,
        sigma: f64,
        frame: &Frame,
    ) {
        let a = affine(frame);
        let svd = math::svd2(a);
        self.extract(
            patch,
            resolution,
            extent,
            sigma,
            a,
            [f64::from(frame.x), f64::from(frame.y)],
            svd.s,
        );
    }

    /// `vl_covdet_extract_patch_helper`: returns the smoothing of the patch along the
    /// two axes, given the singular values of `a`.
    #[allow(clippy::too_many_arguments)]
    fn extract(
        &self,
        patch: &mut [f32],
        resolution: usize,
        extent: f64,
        sigma: f64,
        a: [f64; 4],
        t: [f64; 2],
        [d1, d2]: [f64; 2],
    ) -> [f64; 2] {
        let geometry = &self.scales.geometry;
        let factor = 1.0 / if d1 < d2 { d1 } else { d2 };
        let level_for = |o: i32| {
            let s = ((sigma / (factor * geometry.base_sigma)).log2() - f64::from(o)).floor() as i32;
            let s = s.clamp(geometry.first_level, geometry.last_level);
            (s, geometry.sigma(o, s))
        };
        let o = (geometry.first_octave + 1..=geometry.last_octave)
            .find(|&o| factor * level_for(o).1 > sigma)
            .map_or(geometry.last_octave, |o| o - 1);
        let (s, level_sigma) = level_for(o);

        let level = self.scales.level(o, s);
        let (width, height) = geometry.octave_size(o);
        let step = f64::from(o).exp2();
        let a = a.map(|value| value / step);
        let mut t = t.map(|value| value / step);

        let [x0, x1, y0, y1] = bounding_box(a, t, extent);
        let x0i = (x0.floor() - 1.0) as isize;
        let y0i = (y0.floor() - 1.0) as isize;
        let x1i = (x1.ceil() + 1.0) as isize;
        let y1i = (y1.ceil() + 1.0) as isize;

        let (w, h) = (width as isize, height as isize);
        let padded;
        let (level, width) = if x0i < 0 || x1i > w - 1 || y0i < 0 || y1i > h - 1 {
            t[0] -= x0i as f64;
            t[1] -= y0i as f64;
            padded = pad(level, width, height, [x0i, x1i, y0i, y1i]);
            (&padded[..], (x1i - x0i + 1) as usize)
        } else {
            (level, width)
        };

        sample(patch, level, width, resolution, extent, a, t);
        [level_sigma / d1, level_sigma / d2]
    }
}

/// `frame`'s matrix by columns.
fn affine(frame: &Frame) -> [f64; 4] {
    [frame.a11, frame.a21, frame.a12, frame.a22].map(f64::from)
}

/// `[x0, x1, y0, y1]` around the image of the square `[-extent, extent]²`.
fn bounding_box(a: [f64; 4], t: [f64; 2], extent: f64) -> [f64; 4] {
    let mut bounds = [f64::INFINITY, -f64::INFINITY, f64::INFINITY, -f64::INFINITY];
    for (bx, by) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let (bx, by) = (bx * extent, by * extent);
        let x = a[0].mul_add(bx, a[2] * by) + t[0];
        let y = a[1].mul_add(bx, a[3] * by) + t[1];
        bounds[0] = if bounds[0] < x { bounds[0] } else { x };
        bounds[1] = if bounds[1] > x { bounds[1] } else { x };
        bounds[2] = if bounds[2] < y { bounds[2] } else { y };
        bounds[3] = if bounds[3] > y { bounds[3] } else { y };
    }
    bounds
}

/// The pixels `x0..=x1`, `y0..=y1` of a level, repeating its border outside of it.
///
/// Upstream stops copying a column early on the right: a patch that reaches past the
/// right border repeats the last column but one. Reproduced, see `docs/agents/upstream-quirks.md`.
fn pad(level: &[f32], width: usize, height: usize, [x0, x1, y0, y1]: [isize; 4]) -> Vec<f32> {
    let (w, h) = (width as isize, height as isize);
    let patch_width = (x1 - x0 + 1) as usize;
    let patch_height = (y1 - y0 + 1) as usize;
    let mut out = vec![0.0; patch_width * patch_height];
    // Entirely above or below the image: zeros.
    if (-y0).max(0) >= patch_height as isize - (y1 - (h - 1)).max(0) {
        return out;
    }
    let first = x0.clamp(0, w - 1);
    let last = (x1.min(w - 1) - 1).max(first);
    for (y, out) in (y0..).zip(out.chunks_exact_mut(patch_width)) {
        let row = &level[y.clamp(0, h - 1) as usize * width..][..width];
        for (x, out) in (x0..).zip(out) {
            *out = row[x.clamp(first, last) as usize];
        }
    }
    out
}

/// Bilinear samples of `level` under the affine map.
fn sample(
    patch: &mut [f32],
    level: &[f32],
    width: usize,
    resolution: usize,
    extent: f64,
    a: [f64; 4],
    t: [f64; 2],
) {
    let side = 2 * resolution + 1;
    let step = extent / resolution as f64;
    let mut yhat = -extent;
    for row in patch[..side * side].chunks_exact_mut(side) {
        let rx = a[2].mul_add(yhat, t[0]);
        let ry = a[3].mul_add(yhat, t[1]);
        let mut xhat = -extent;
        for out in row {
            let x = a[0].mul_add(xhat, rx);
            let y = a[1].mul_add(xhat, ry);
            let (xi, yi) = (x.floor() as usize, y.floor() as usize);
            let at = |dx: usize, dy: usize| f64::from(level[(yi + dy) * width + xi + dx]);
            let wx = x - xi as f64;
            let wy = y - yi as f64;
            let top = (1.0 - wx).mul_add(at(0, 0), wx * at(1, 0));
            let bottom = (1.0 - wx).mul_add(at(0, 1), wx * at(1, 1));
            *out = (1.0 - wy).mul_add(top, wy * bottom) as f32;
            xhat += step;
        }
        yhat += step;
    }
}

fn orientation_mask() -> Vec<f32> {
    let radius = ORIENTATION_RESOLUTION as i32;
    let step = (2.0 * ORIENTATION_EXTENT) / ORIENTATION_SIDE as f64;
    let coordinate = |i: i32| f64::from(i) * step / 3.0;
    (-radius..=radius)
        .flat_map(|j| {
            (-radius..=radius).map(move |i| {
                let (dx, dy) = (coordinate(i), coordinate(j));
                // Not fused: upstream's compiler folds dx² to a constant.
                (-0.5 * (dx * dx + dy * dy)).exp() as f32
            })
        })
        .collect()
}

/// Six passes of a box filter of width 3 over a circular histogram.
pub(super) fn smooth_circular<const N: usize>(histogram: &mut [f64; N]) {
    for _ in 0..6 {
        let mut previous = histogram[N - 1];
        let first = histogram[0];
        for i in 0..N - 1 {
            let smoothed = (previous + histogram[i] + histogram[i + 1]) / 3.0;
            previous = histogram[i];
            histogram[i] = smoothed;
        }
        histogram[N - 1] = (previous + histogram[N - 1] + first) / 3.0;
    }
}

/// The local maxima of a circular histogram that reach 0.8 of the largest value: bin,
/// offset of the parabola's vertex from it, and height.
pub(super) fn histogram_peaks<const N: usize>(
    histogram: &[f64; N],
) -> impl Iterator<Item = (usize, f64, f64)> {
    let largest = histogram.iter().fold(0.0f64, |a, &b| a.max(b));
    (0..N).filter_map(move |i| {
        let h0 = histogram[i];
        let before = histogram[(i + N - 1) % N];
        let after = histogram[(i + 1) % N];
        (h0 > 0.8 * largest && h0 > before && h0 > after).then(|| {
            let offset = -0.5 * (after - before) / (after + before - 2.0 * h0);
            (i, offset, h0)
        })
    })
}

/// Drops every feature that is close to a stronger one of a similar scale, going
/// through them in order.
fn suppress_non_extrema(features: &mut Vec<Feature>) {
    // Sorted by x, to look only at the neighbours. Upstream compares all pairs.
    let mut by_x: Vec<u32> = (0..features.len() as u32).collect();
    by_x.sort_unstable_by(|&i, &j| {
        features[i as usize]
            .frame
            .x
            .total_cmp(&features[j as usize].frame.x)
    });
    let tolerance = SUPPRESSION;
    for i in 0..features.len() {
        let feature = features[i];
        let x = f64::from(feature.frame.x);
        let y = f64::from(feature.frame.y);
        let sigma = f64::from(feature.frame.a11);
        let score = f64::from(feature.peak_score).abs();
        let reach = tolerance * sigma;
        let start =
            by_x.partition_point(|&j| f64::from(features[j as usize].frame.x) - x <= -reach);
        for &j in &by_x[start..] {
            let other = &mut features[j as usize];
            if f64::from(other.frame.x) - x >= reach {
                break;
            }
            let other_sigma = f64::from(other.frame.a11);
            if other.peak_score != 0.0
                && sigma < (1.0 + tolerance) * other_sigma
                && other_sigma < (1.0 + tolerance) * sigma
                && (f64::from(other.frame.y) - y).abs() < reach
                && score > f64::from(other.peak_score).abs()
            {
                other.peak_score = 0.0;
            }
        }
    }
    features.retain(|feature| feature.peak_score != 0.0);
}

/// The levels of one octave of the Difference of Gaussians.
struct Cube<'a> {
    values: &'a [f32],
    width: usize,
    height: usize,
    depth: usize,
}

struct Refined {
    x: f32,
    y: f32,
    z: f32,
    peak_score: f32,
    edge_score: f32,
}

impl Cube<'_> {
    /// The offsets of the 26 samples around one.
    fn neighbours(&self) -> Vec<isize> {
        let (width, layer) = (self.width as isize, (self.width * self.height) as isize);
        (-1..=1)
            .flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| (x, y, z))))
            .filter(|&offset| offset != (0, 0, 0))
            .map(|(x, y, z)| x + y * width + z * layer)
            .collect()
    }

    /// Calls `found` for every value of an inner row beyond `threshold` or `-threshold`
    /// that is strictly larger or smaller than its neighbours, from left to right.
    fn extrema_in_row(
        &self,
        neighbours: &[isize],
        threshold: f64,
        y: usize,
        z: usize,
        mut found: impl FnMut(usize),
    ) {
        for x in 1..self.width.saturating_sub(1) {
            let index = (z * self.height + y) * self.width + x;
            let value = self.values[index];
            let others = || {
                neighbours
                    .iter()
                    .map(|&offset| self.values[index.wrapping_add_signed(offset)])
            };
            if (f64::from(value) >= threshold && others().all(|other| value > other))
                || (f64::from(value) <= -threshold && others().all(|other| value < other))
            {
                found(x);
            }
        }
    }

    /// Fits a quadratic around an extremum, moving to a neighbour while the fitted
    /// vertex is closer to it (`vl_refine_local_extreum_3`).
    fn refine(&self, mut x: usize, mut y: usize, z: usize) -> Option<Refined> {
        let (width, height) = (self.width, self.height);
        let (yo, zo) = (width as isize, (width * height) as isize);
        let (mut dx, mut dy) = (0isize, 0isize);
        let mut iteration = 0;
        loop {
            x = x.wrapping_add_signed(dx);
            y = y.wrapping_add_signed(dy);
            let index = z * width * height + y * width + x;
            let at = |dx: isize, dy: isize, dz: isize| {
                self.values[index.wrapping_add_signed(dx + dy * yo + dz * zo)]
            };
            // Sums of pixels are in single precision, the rest in double.
            let first = |a: f32, b: f32| 0.5 * f64::from(a - b);
            let second = |a: f32, b: f32| f64::from(a + b) - 2.0 * f64::from(at(0, 0, 0));
            let cross = |a: f32, b: f32, c: f32, d: f32| 0.25 * f64::from(a + b - c - d);
            let gradient = [
                first(at(1, 0, 0), at(-1, 0, 0)),
                first(at(0, 1, 0), at(0, -1, 0)),
                first(at(0, 0, 1), at(0, 0, -1)),
            ];
            let dxx = second(at(1, 0, 0), at(-1, 0, 0));
            let dyy = second(at(0, 1, 0), at(0, -1, 0));
            let dzz = second(at(0, 0, 1), at(0, 0, -1));
            let dxy = cross(at(1, 1, 0), at(-1, -1, 0), at(-1, 1, 0), at(1, -1, 0));
            let dxz = cross(at(1, 0, 1), at(-1, 0, -1), at(-1, 0, 1), at(1, 0, -1));
            let dyz = cross(at(0, 1, 1), at(0, -1, -1), at(0, -1, 1), at(0, 1, -1));
            let hessian = [[dxx, dxy, dxz], [dxy, dyy, dyz], [dxz, dyz, dzz]];
            let solution = math::solve(hessian, gradient.map(|d| -d), 1e-10);
            let b = solution.unwrap_or_default();

            if solution.is_some() {
                let toward = |b: f64, position: usize, size: usize| {
                    isize::from(b > 0.6 && position + 2 < size)
                        - isize::from(b < -0.6 && position > 1)
                };
                dx = toward(b[0], x, width);
                dy = toward(b[1], y, height);
                iteration += 1;
                if (dx != 0 || dy != 0) && iteration < 5 {
                    continue;
                }
            }

            let [gx, gy, gz] = gradient;
            let slope = gz.mul_add(b[2], gx.mul_add(b[0], gy * b[1]));
            let peak_score = slope.mul_add(0.5, f64::from(at(0, 0, 0))) as f32;
            let alpha = (dxx + dyy) * (dxx + dyy) / dxx.mul_add(dyy, -(dxy * dxy));
            let edge_score = if alpha < 0.0 {
                f64::INFINITY
            } else {
                let radicand = 0.25 * alpha - 1.0;
                let radicand = if radicand > 0.0 { radicand } else { 0.0 };
                (0.5 * alpha - 1.0) + (radicand * alpha).sqrt()
            } as f32;

            let refined = Refined {
                x: (x as f64 + b[0]) as f32,
                y: (y as f64 + b[1]) as f32,
                z: (z as f64 + b[2]) as f32,
                peak_score,
                edge_score,
            };
            let inside = |v: f32, size: usize| 0.0 <= v && v <= (size - 1) as f32;
            return (solution.is_some()
                && b.iter().all(|b| b.abs() < 1.5)
                && inside(refined.x, width)
                && inside(refined.y, height)
                && inside(refined.z, self.depth))
            .then_some(refined);
        }
    }
}
