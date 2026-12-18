//! `scalespace.c`: a Gaussian scale space.

use super::{Buffers, imopv};

/// The smoothing the input image is assumed to have already.
const NOMINAL_SIGMA: f64 = 0.5;

pub(super) struct Geometry {
    pub width: usize,
    pub height: usize,
    pub first_octave: i32,
    pub last_octave: i32,
    /// Levels per octave.
    pub resolution: usize,
    pub first_level: i32,
    pub last_level: i32,
    pub base_sigma: f64,
}

impl Geometry {
    /// Width and height of the levels of octave `o`.
    pub fn octave_size(&self, o: i32) -> (usize, usize) {
        let scaled = |n: usize| if o >= 0 { n >> o } else { n << -o };
        (scaled(self.width), scaled(self.height))
    }

    pub fn sigma(&self, o: i32, s: i32) -> f64 {
        self.base_sigma * (f64::from(o) + f64::from(s) / self.resolution as f64).exp2()
    }

    fn levels(&self) -> usize {
        (self.last_level - self.first_level + 1) as usize
    }
}

pub(super) struct ScaleSpace {
    pub geometry: Geometry,
    /// The levels of each octave, one after the other.
    octaves: Vec<Vec<f32>>,
}

impl ScaleSpace {
    /// Builds the scale space of `image`. The geometry has at least one octave, and
    /// octave 0 if it starts below it.
    pub fn new(geometry: Geometry, image: &[f32], buffers: &mut Buffers) -> ScaleSpace {
        let mut octaves = std::mem::take(&mut buffers.octaves);
        let count = (geometry.last_octave - geometry.first_octave + 1) as usize;
        octaves.resize_with(count, Vec::new);
        let mut space = ScaleSpace { octaves, geometry };
        for o in space.geometry.first_octave..=space.geometry.last_octave {
            let index = (o - space.geometry.first_octave) as usize;
            let mut octave = std::mem::take(&mut space.octaves[index]);
            let (width, height) = space.geometry.octave_size(o);
            let size = width * height;
            octave.resize(size * space.geometry.levels(), 0.0);
            if o == space.geometry.first_octave {
                space.first_base(image, &mut octave[..size], &mut buffers.columns);
            } else {
                space.next_base(o, &mut octave[..size], &mut buffers.columns);
            }
            space.fill_octave(o, &mut octave, &mut buffers.columns);
            space.octaves[index] = octave;
        }
        space
    }

    pub fn into_octaves(self) -> Vec<Vec<f32>> {
        self.octaves
    }

    pub fn level(&self, o: i32, s: i32) -> &[f32] {
        let (width, height) = self.geometry.octave_size(o);
        let size = width * height;
        let index = (s - self.geometry.first_level) as usize;
        &self.octaves[(o - self.geometry.first_octave) as usize][index * size..][..size]
    }

    /// The first level of the first octave, from the input image.
    fn first_base(&self, image: &[f32], level: &mut [f32], columns: &mut Vec<f32>) {
        let geometry = &self.geometry;
        let o = geometry.first_octave;
        let image = &image[..geometry.width * geometry.height];
        if o > 0 {
            downsample(image, geometry.width, geometry.height, 1 << o, level);
        } else if o == 0 {
            level.copy_from_slice(image);
        } else {
            // Only for more than one doubling does this need memory of its own.
            let mut smaller = Vec::new();
            for op in (o + 1..0).rev() {
                let (width, height) = geometry.octave_size(op + 1);
                let mut larger = vec![0.0; 4 * width * height];
                let source = if smaller.is_empty() { image } else { &smaller };
                upsample(source, width, height, &mut larger);
                smaller = larger;
            }
            let (width, height) = geometry.octave_size(o + 1);
            let source = if smaller.is_empty() { image } else { &smaller };
            upsample(source, width, height, level);
        }
        let sigma = geometry.sigma(o, geometry.first_level);
        self.smooth_to(level, o, sigma, NOMINAL_SIGMA, columns);
    }

    /// The first level of octave `o`, from the octave before it.
    fn next_base(&self, o: i32, level: &mut [f32], columns: &mut Vec<f32>) {
        let geometry = &self.geometry;
        let previous = (geometry.first_level + geometry.resolution as i32).min(geometry.last_level);
        let (width, height) = geometry.octave_size(o - 1);
        downsample(self.level(o - 1, previous), width, height, 2, level);
        let sigma = geometry.sigma(o, geometry.first_level);
        let previous_sigma = geometry.sigma(o - 1, previous);
        self.smooth_to(level, o, sigma, previous_sigma, columns);
    }

    /// Smooths a level of octave `o` that has smoothing `from` up to `to`.
    fn smooth_to(&self, level: &mut [f32], o: i32, to: f64, from: f64, columns: &mut Vec<f32>) {
        if to > from {
            let delta = to.mul_add(to, -(from * from)).sqrt() / f64::from(o).exp2();
            let (width, height) = self.geometry.octave_size(o);
            imopv::smooth(level, width, height, delta, delta, columns);
        }
    }

    /// Computes the other levels of an octave from its first one.
    fn fill_octave(&self, o: i32, octave: &mut [f32], columns: &mut Vec<f32>) {
        let geometry = &self.geometry;
        let (width, height) = geometry.octave_size(o);
        let size = width * height;
        let step = f64::from(o).exp2();
        for (index, s) in (geometry.first_level + 1..=geometry.last_level).enumerate() {
            let sigma = geometry.sigma(o, s);
            let previous = geometry.sigma(o, s - 1);
            // Upstream takes this root in single precision.
            let delta = f64::from((sigma.mul_add(sigma, -(previous * previous)) as f32).sqrt());
            let (done, rest) = octave.split_at_mut((index + 1) * size);
            let level = &mut rest[..size];
            level.copy_from_slice(&done[index * size..]);
            imopv::smooth(level, width, height, delta / step, delta / step, columns);
        }
    }
}

/// Doubles the size by linear interpolation, repeating the last row and column.
fn upsample(source: &[f32], width: usize, height: usize, out: &mut [f32]) {
    for (y, rows) in out.chunks_exact_mut(4 * width).enumerate() {
        let row = &source[y * width..][..width];
        let below = &source[(y + 1).min(height - 1) * width..][..width];
        let (even, odd) = rows.split_at_mut(2 * width);
        for x in 0..width {
            let right = (x + 1).min(width - 1);
            let (v00, v10) = (row[x], row[right]);
            let (v01, v11) = (below[x], below[right]);
            even[2 * x] = v00;
            even[2 * x + 1] = 0.5 * (v00 + v10);
            odd[2 * x] = 0.5 * (v00 + v01);
            odd[2 * x + 1] = 0.25 * (v00 + v01 + v10 + v11);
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
