//! `sift.c`: Lowe's SIFT, one octave at a time.

use std::f64::consts::PI;

use super::covdet::{histogram_peaks, smooth_circular};
use super::imopv::{self, Gradient};
use super::math;
use super::parallel::{PARALLEL_PIXELS, collect_rows};
use super::{Buffers, Descriptor};

/// Orientation bins of a descriptor.
const NBO: usize = 8;
/// Spatial bins of a descriptor along each axis.
const NBP: i32 = 4;
const ORIENTATION_BINS: usize = 36;
/// The size of a descriptor bin in units of the keypoint scale.
const MAGNIFICATION: f64 = 3.0;
/// The standard deviation of the descriptor's window, in bins.
const WINDOW_SIGMA: f32 = 2.0;
/// Scales below the first of an octave.
const FIRST_LEVEL: i32 = -1;
/// The smoothing the input image is assumed to have already.
const NOMINAL_SIGMA: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keypoint {
    pub octave: i32,
    /// The sample the keypoint was found at.
    pub ix: usize,
    pub iy: usize,
    pub is: i32,
    /// Refined position and scale, in pixels of the input image.
    pub x: f32,
    pub y: f32,
    pub s: f32,
    pub sigma: f32,
    pub peak_value: f32,
}

/// The filter for one image. Start with [`Sift::first_octave`], then continue with
/// [`Sift::next_octave`] while it returns `true`.
pub struct Sift {
    width: usize,
    height: usize,
    octaves: i32,
    /// Scales per octave.
    levels: i32,
    first_octave: i32,
    pub peak_threshold: f64,
    pub edge_threshold: f64,

    octave: i32,
    octave_width: usize,
    octave_height: usize,
    /// The Gaussian levels `-1..=levels + 1` of the current octave.
    gaussians: Vec<f32>,
    /// Of the levels `0..levels`, filled when the octave has keypoints.
    gradients: Vec<Gradient>,
    /// For the convolutions.
    columns: Vec<f32>,
}

impl Sift {
    /// `levels` is the number of scales per octave. The buffers are taken until
    /// [`Sift::recycle`].
    pub fn new(
        width: usize,
        height: usize,
        levels: usize,
        first_octave: i32,
        buffers: &mut Buffers,
    ) -> Sift {
        let log2 = (width.min(height) as f64).log2();
        let octaves = (log2 - f64::from(first_octave) - 3.0).floor().max(1.0) as i32;
        Sift {
            width,
            height,
            octaves,
            levels: levels as i32,
            first_octave,
            peak_threshold: 0.0,
            edge_threshold: 10.0,
            octave: first_octave,
            octave_width: 0,
            octave_height: 0,
            gaussians: std::mem::take(&mut buffers.gaussians),
            gradients: std::mem::take(&mut buffers.gradients),
            columns: std::mem::take(&mut buffers.columns),
        }
    }

    /// Gives the buffers back, for the next image.
    pub fn recycle(self, buffers: &mut Buffers) {
        buffers.gaussians = self.gaussians;
        buffers.gradients = self.gradients;
        buffers.columns = self.columns;
    }

    fn last_level(&self) -> i32 {
        self.levels + 1
    }

    fn scale_ratio(&self) -> f64 {
        (1.0 / f64::from(self.levels)).exp2()
    }

    fn base_sigma(&self) -> f64 {
        1.6 * self.scale_ratio()
    }

    fn set_octave(&mut self, octave: i32) {
        let scaled = |n: usize| {
            if octave >= 0 {
                n >> octave
            } else {
                n << -octave
            }
        };
        self.octave = octave;
        self.octave_width = scaled(self.width);
        self.octave_height = scaled(self.height);
        self.gradients.clear();
    }

    fn level(&self, s: i32) -> &[f32] {
        let size = self.octave_width * self.octave_height;
        &self.gaussians[(s - FIRST_LEVEL) as usize * size..][..size]
    }

    /// Computes the first octave of `image`. Returns `false` if it is empty.
    pub fn first_octave(&mut self, image: &[f32]) -> bool {
        self.set_octave(self.first_octave);
        let image = &image[..self.width * self.height];
        if !self.size_octave() {
            return false;
        }
        let size = self.octave_width * self.octave_height;
        let level = &mut self.gaussians[..size];
        if self.first_octave < 0 {
            // Only for more than one doubling does this need memory of its own.
            let mut smaller = Vec::new();
            for o in 0..-self.first_octave - 1 {
                let mut larger = vec![0.0; (4 * self.width * self.height) << (2 * o)];
                let source = if o == 0 { image } else { &smaller };
                upsample(source, self.width << o, self.height << o, &mut larger);
                smaller = larger;
            }
            let o = -self.first_octave - 1;
            let source = if o == 0 { image } else { &smaller };
            upsample(source, self.width << o, self.height << o, level);
        } else {
            downsample(
                image,
                self.width,
                self.height,
                1 << self.first_octave,
                level,
            );
        }
        let sigma = self.base_sigma() * self.scale_ratio().powf(f64::from(FIRST_LEVEL));
        let nominal = NOMINAL_SIGMA * f64::from(-self.first_octave).exp2();
        self.fill_octave(sigma, nominal);
        true
    }

    /// Computes the octave after the current one, if there is one.
    pub fn next_octave(&mut self) -> bool {
        if self.octave == self.first_octave + self.octaves - 1 {
            return false;
        }
        let best = (FIRST_LEVEL + self.levels).min(self.last_level());
        let (width, height) = (self.octave_width, self.octave_height);
        let from = (best - FIRST_LEVEL) as usize * width * height;
        // In single precision, as upstream has it.
        let ratio = self.scale_ratio() as f32;
        let sa = self.base_sigma() * f64::from(ratio.powf(FIRST_LEVEL as f32));
        let sb = self.base_sigma() * f64::from(ratio.powf((best - self.levels) as f32));
        self.set_octave(self.octave + 1);
        if self.octave_width * self.octave_height == 0 {
            return false;
        }
        // The new first level lies before the level it is taken from.
        let (before, after) = self.gaussians.split_at_mut(from);
        downsample(&after[..width * height], width, height, 2, before);
        self.size_octave();
        self.fill_octave(sa, sb);
        true
    }

    /// Makes room for the levels of the current octave. `false` if it is empty.
    fn size_octave(&mut self) -> bool {
        let size = self.octave_width * self.octave_height;
        let count = (self.last_level() - FIRST_LEVEL + 1) as usize;
        // Each octave is smaller than the one before, so this keeps the memory.
        self.gaussians.resize(size * count, 0.0);
        size > 0
    }

    /// Smooths the first level from `from` to `to`, then computes the other levels.
    fn fill_octave(&mut self, to: f64, from: f64) {
        let (width, height) = (self.octave_width, self.octave_height);
        let size = width * height;
        let ratio = self.scale_ratio();
        let delta0 = self.base_sigma() * (1.0 - 1.0 / (ratio * ratio)).sqrt();
        if to > from {
            smooth(
                &mut self.gaussians[..size],
                width,
                height,
                to.mul_add(to, -(from * from)).sqrt(),
                &mut self.columns,
            );
        }
        for (index, s) in (FIRST_LEVEL + 1..=self.last_level()).enumerate() {
            let (done, rest) = self.gaussians.split_at_mut((index + 1) * size);
            let level = &mut rest[..size];
            level.copy_from_slice(&done[index * size..]);
            smooth(
                level,
                width,
                height,
                delta0 * ratio.powf(f64::from(s)),
                &mut self.columns,
            );
        }
    }

    /// The gradients of the levels `0..levels`.
    fn update_gradients(&mut self) {
        let (width, height) = (self.octave_width, self.octave_height);
        let size = width * height;
        let mut gradients = std::mem::take(&mut self.gradients);
        gradients.resize(size * self.levels as usize, [0.0; 2]);
        for (s, out) in gradients.chunks_exact_mut(size).enumerate() {
            imopv::polar_gradient(self.level(s as i32), width, height, out);
        }
        self.gradients = gradients;
    }

    fn gradients(&self, s: i32) -> &[Gradient] {
        let size = self.octave_width * self.octave_height;
        &self.gradients[s as usize * size..][..size]
    }

    /// The keypoints of the current octave. Their orientations and descriptors can then
    /// be computed, from several threads if wanted.
    pub fn detect(&mut self) -> Vec<Keypoint> {
        let (width, height) = (self.octave_width, self.octave_height);
        let neighbours: Vec<(isize, isize)> = (-1..=1)
            .flat_map(|s| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| (x, y, s))))
            .filter(|&offset| offset != (0, 0, 0))
            .map(|(x, y, s)| (x + y * width as isize, s))
            .collect();
        let threshold = 0.8 * self.peak_threshold;

        let mut keypoints = Vec::new();
        // The levels that have a difference below and above them.
        for level in FIRST_LEVEL + 1..=self.last_level() - 2 {
            let dog = self.difference_of_gaussians(level);
            let parallel = width * height >= PARALLEL_PIXELS;
            let rows = height.saturating_sub(2);
            collect_rows(&mut keypoints, rows, parallel, |row, found| {
                let y = 1 + row;
                for x in 1..width.saturating_sub(1) {
                    let index = y * width + x;
                    let value = dog.at(index, 0);
                    let others = || {
                        neighbours
                            .iter()
                            .map(|&(offset, ds)| dog.at(index.wrapping_add_signed(offset), ds))
                    };
                    if (f64::from(value) >= threshold && others().all(|other| value > other))
                        || (f64::from(value) <= -threshold && others().all(|other| value < other))
                    {
                        found.extend(self.refine(&dog, x, y, level));
                    }
                }
            });
        }
        if !keypoints.is_empty() {
            self.update_gradients();
        }
        keypoints
    }

    fn difference_of_gaussians(&self, s: i32) -> Differences<'_> {
        Differences {
            levels: std::array::from_fn(|i| self.level(s - 1 + i as i32)),
        }
    }

    /// Fits a quadratic around an extremum and applies the thresholds.
    fn refine(&self, dog: &Differences, mut x: usize, mut y: usize, s: i32) -> Option<Keypoint> {
        let (width, height) = (self.octave_width, self.octave_height);
        let yo = width as isize;
        let (mut dx, mut dy) = (0isize, 0isize);
        let mut iteration = 0;
        loop {
            x = x.wrapping_add_signed(dx);
            y = y.wrapping_add_signed(dy);
            let index = y * width + x;
            let at = |dx: isize, dy: isize, ds: isize| {
                dog.at(index.wrapping_add_signed(dx + dy * yo), ds)
            };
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
            let dss = second(at(0, 0, 1), at(0, 0, -1));
            let dxy = cross(at(1, 1, 0), at(-1, -1, 0), at(-1, 1, 0), at(1, -1, 0));
            let dxs = cross(at(1, 0, 1), at(-1, 0, -1), at(-1, 0, 1), at(1, 0, -1));
            let dys = cross(at(0, 1, 1), at(0, -1, -1), at(0, -1, 1), at(0, 1, -1));
            let hessian = [[dxx, dxy, dxs], [dxy, dyy, dys], [dxs, dys, dss]];
            let b =
                math::solve(hessian, gradient.map(|d| -d), f64::from(1e-10f32)).unwrap_or_default();

            let toward = |b: f64, position: usize, size: usize| {
                isize::from(b > 0.6 && position + 2 < size) - isize::from(b < -0.6 && position > 1)
            };
            dx = toward(b[0], x, width);
            dy = toward(b[1], y, height);
            iteration += 1;
            if (dx != 0 || dy != 0) && iteration < 5 {
                continue;
            }

            let [gx, gy, gs] = gradient;
            let slope = gs.mul_add(b[2], gx.mul_add(b[0], gy * b[1]));
            let value = slope.mul_add(0.5, f64::from(at(0, 0, 0)));
            let score = (dxx + dyy) * (dxx + dyy) / dxx.mul_add(dyy, -(dxy * dxy));
            let xn = x as f64 + b[0];
            let yn = y as f64 + b[1];
            let sn = f64::from(s) + b[2];
            let edge = self.edge_threshold;
            let good = value.abs() > self.peak_threshold
                && score < (edge + 1.0) * (edge + 1.0) / edge
                && score >= 0.0
                && b.iter().all(|b| b.abs() < 1.5)
                && xn >= 0.0
                && xn <= (width - 1) as f64
                && yn >= 0.0
                && yn <= (height - 1) as f64
                && sn >= f64::from(FIRST_LEVEL)
                && sn <= f64::from(self.last_level());
            let pixel = f64::from(self.octave).exp2();
            return good.then(|| Keypoint {
                octave: self.octave,
                ix: x,
                iy: y,
                is: s,
                x: (xn * pixel) as f32,
                y: (yn * pixel) as f32,
                s: sn as f32,
                sigma: (self.base_sigma() * (sn / f64::from(self.levels)).exp2() * pixel) as f32,
                peak_value: value.abs() as f32,
            });
        }
    }

    /// Position and scale of a keypoint in samples of the current octave, if the
    /// keypoint belongs to it and lies where gradients are known.
    fn locate(&self, k: &Keypoint) -> Option<(f64, f64, f64, i32, i32)> {
        let pixel = f64::from(self.octave).exp2();
        let x = f64::from(k.x) / pixel;
        let y = f64::from(k.y) / pixel;
        let sigma = f64::from(k.sigma) / pixel;
        let xi = (x + 0.5) as i32;
        let yi = (y + 0.5) as i32;
        let known = k.octave == self.octave
            && xi >= 0
            && xi < self.octave_width as i32
            && yi >= 0
            && yi < self.octave_height as i32
            && k.is > FIRST_LEVEL
            && k.is <= self.last_level() - 2;
        known.then_some((x, y, sigma, xi, yi))
    }

    /// Up to four dominant orientations of a keypoint of the current octave.
    pub fn orientations(&self, k: &Keypoint) -> Vec<f64> {
        let Some((x, y, sigma, xi, yi)) = self.locate(k) else {
            return Vec::new();
        };
        let (width, height) = (self.octave_width as i32, self.octave_height as i32);
        let window = 1.5 * sigma;
        let radius = (3.0 * window).floor().max(1.0) as i32;
        let gradients = self.gradients(k.is);

        let bins = ORIENTATION_BINS;
        let mut histogram = [0.0f64; ORIENTATION_BINS];
        for ys in (-radius).max(-yi)..=radius.min(height - 1 - yi) {
            for xs in (-radius).max(-xi)..=radius.min(width - 1 - xi) {
                let dx = f64::from(xi + xs) - x;
                let dy = f64::from(yi + ys) - y;
                let r2 = dx.mul_add(dx, dy * dy);
                if r2 >= f64::from(radius * radius) + 0.6 {
                    continue;
                }
                let weight = math::fast_expn(r2 / (2.0 * window * window));
                let [modulus, angle] = gradients[((yi + ys) * width + xi + xs) as usize];
                let bin_position = bins as f64 * f64::from(angle) / (2.0 * PI);
                let bin = (bin_position - 0.5).floor() as i32;
                let fraction = bin_position - f64::from(bin) - 0.5;
                for (offset, share) in [(0, 1.0 - fraction), (1, fraction)] {
                    let i = (bin + offset + bins as i32) as usize % bins;
                    histogram[i] = (share * f64::from(modulus)).mul_add(weight, histogram[i]);
                }
            }
        }
        smooth_circular(&mut histogram);
        histogram_peaks(&histogram)
            .map(|(i, offset, _)| 2.0 * PI * (i as f64 + offset + 0.5) / bins as f64)
            .take(4)
            .collect()
    }

    /// The descriptor of a keypoint of the current octave at an orientation.
    pub fn descriptor(&self, k: &Keypoint, angle: f64) -> Option<Descriptor> {
        let (x, y, sigma, xi, yi) = self.locate(k)?;
        let (width, height) = (self.octave_width as i32, self.octave_height as i32);
        if yi >= height - 1 {
            return None;
        }
        let gradients = self.gradients(k.is);
        Some(describe(
            gradients,
            width,
            [x, y],
            [xi, yi],
            sigma,
            angle,
            // The border pixels, with one-sided gradients, are left out.
            |radius| (-radius).max(1 - xi)..=radius.min(width - xi - 2),
            |radius| (-radius).max(1 - yi)..=radius.min(height - yi - 2),
        ))
    }
}

/// The Differences of Gaussians around one level. They are computed as they are read:
/// storing them would take five more images of the octave's size.
struct Differences<'a> {
    /// The Gaussian levels `s - 1..=s + 2`.
    levels: [&'a [f32]; 4],
}

impl Differences<'_> {
    /// The difference at level `s + ds`, for `ds` in `-1..=1`.
    fn at(&self, index: usize, ds: isize) -> f32 {
        let below = (ds + 1) as usize;
        self.levels[below + 1][index] - self.levels[below][index]
    }
}

/// The descriptor of the point (`x`, `y`) of a gradient image
/// (`vl_sift_calc_raw_descriptor`). `None` if the point is outside of it.
pub fn raw_descriptor(
    gradients: &[Gradient],
    width: usize,
    height: usize,
    [x, y]: [f64; 2],
    sigma: f64,
    angle: f64,
) -> Option<Descriptor> {
    let (width, height) = (width as i32, height as i32);
    let xi = (x + 0.5) as i32;
    let yi = (y + 0.5) as i32;
    if xi < 0 || xi >= width || yi < 0 || yi >= height - 1 {
        return None;
    }
    Some(describe(
        gradients,
        width,
        [x, y],
        [xi, yi],
        sigma,
        angle,
        |radius| (-radius).max(-xi)..=radius.min(width - xi - 1),
        |radius| (-radius).max(-yi)..=radius.min(height - yi - 1),
    ))
}

/// Bins the gradients around a point. `columns` and `rows` give the offsets from the
/// sample (`xi`, `yi`) to visit for a window of some radius.
#[allow(clippy::too_many_arguments)]
fn describe(
    gradients: &[Gradient],
    width: i32,
    [x, y]: [f64; 2],
    [xi, yi]: [i32; 2],
    sigma: f64,
    angle0: f64,
    columns: impl Fn(i32) -> std::ops::RangeInclusive<i32>,
    rows: impl Fn(i32) -> std::ops::RangeInclusive<i32>,
) -> Descriptor {
    let sin = angle0.sin();
    let cos = angle0.cos();
    let bin_size = MAGNIFICATION.mul_add(sigma, f64::EPSILON);
    let radius = (2.0f64.sqrt() * bin_size * f64::from(NBP + 1) / 2.0 + 0.5).floor() as i32;
    let window = f64::from(WINDOW_SIGMA);

    let mut descriptor = [0.0f32; 128];
    for dyi in rows(radius) {
        for dxi in columns(radius) {
            let [modulus, angle] = gradients[((yi + dyi) * width + xi + dxi) as usize];
            let theta = math::mod_2pi((f64::from(angle) - angle0) as f32);
            let dx = f64::from((f64::from(xi + dxi) - x) as f32);
            let dy = f64::from((f64::from(yi + dyi) - y) as f32);
            // In the keypoint's frame, in bins.
            let nx = (cos.mul_add(dx, sin * dy) / bin_size) as f32;
            let ny = ((-sin).mul_add(dx, cos * dy) / bin_size) as f32;
            let nt = (f64::from(NBO as f32 * theta) / (2.0 * PI)) as f32;
            let weight =
                math::fast_expn(f64::from(nx.mul_add(nx, ny * ny)) / (2.0 * window * window))
                    as f32;

            let binx = (nx - 0.5).floor() as i32;
            let biny = (ny - 0.5).floor() as i32;
            let bint = nt.floor() as i32;
            let rbinx = (f64::from(nx) - (f64::from(binx) + 0.5)) as f32;
            let rbiny = (f64::from(ny) - (f64::from(biny) + 0.5)) as f32;
            let rbint = nt - bint as f32;

            // Trilinear interpolation over the eight surrounding bins.
            let inside = -(NBP / 2)..NBP / 2;
            for dbinx in 0..2 {
                for dbiny in 0..2 {
                    for dbint in 0..2 {
                        let (bx, by) = (binx + dbinx, biny + dbiny);
                        if inside.contains(&bx) && inside.contains(&by) {
                            let value = weight
                                * modulus
                                * ((1 - dbinx) as f32 - rbinx).abs()
                                * ((1 - dbiny) as f32 - rbiny).abs()
                                * ((1 - dbint) as f32 - rbint).abs();
                            let spatial = ((by + NBP / 2) * NBP + bx + NBP / 2) as usize;
                            descriptor[spatial * NBO + (bint + dbint) as usize % NBO] += value;
                        }
                    }
                }
            }
        }
    }

    // Lowe's normalization: clamp large values and normalize again.
    normalize(&mut descriptor);
    for value in &mut descriptor {
        if f64::from(*value) > 0.2 {
            *value = 0.2;
        }
    }
    normalize(&mut descriptor);
    descriptor
}

fn normalize(values: &mut Descriptor) {
    // Not fused: upstream's compiler vectorizes this sum.
    let squares = values.iter().fold(0.0f32, |sum, &v| sum + v * v);
    let norm = math::fast_sqrt(squares) + f32::EPSILON;
    for value in values {
        *value /= norm;
    }
}

/// The smoothing of `sift.c`, with its own Gaussian.
fn smooth(image: &mut [f32], width: usize, height: usize, sigma: f64, columns: &mut Vec<f32>) {
    let radius = (4.0 * sigma).ceil().max(1.0) as usize;
    let mut filter: Vec<f32> = (0..2 * radius + 1)
        .map(|j| {
            let d = (j as isize - radius as isize) as f32 / sigma as f32;
            (-0.5 * f64::from(d * d)).exp() as f32
        })
        .collect();
    let sum = filter.iter().fold(0.0f32, |sum, &v| sum + v);
    for value in &mut filter {
        *value /= sum;
    }
    imopv::convolve(image, width, height, &filter, &filter, columns);
}

/// Doubles the size: first along the rows, then along the columns.
fn upsample(source: &[f32], width: usize, height: usize, out: &mut [f32]) {
    for (row, out) in source
        .chunks_exact(width)
        .zip(out.chunks_exact_mut(4 * width))
    {
        for x in 0..width {
            out[2 * x] = row[x];
            out[2 * x + 1] = 0.5 * (row[x] + row[(x + 1).min(width - 1)]);
        }
    }
    for y in 0..height {
        let below = (y + 1).min(height - 1);
        for x in 0..2 * width {
            let value = out[4 * width * y + x];
            out[4 * width * y + 2 * width + x] = 0.5 * (value + out[4 * width * below + x]);
        }
    }
}

/// Keeps every `step`-th pixel of every `step`-th row.
fn downsample(source: &[f32], width: usize, height: usize, step: usize, out: &mut [f32]) {
    let (columns, rows) = (width / step, height / step);
    if columns == 0 {
        return;
    }
    for (y, out) in out.chunks_exact_mut(columns).take(rows).enumerate() {
        let row = &source[y * step * width..][..width];
        for (x, out) in out.iter_mut().enumerate() {
            *out = row[x * step];
        }
    }
}
