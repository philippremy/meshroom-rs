//! Choosing the pixels the camera response is calibrated with: upstream's `sampling.cpp`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

use av_core::IndexT;
use av_numeric::random::Mt19937;
use rayon::prelude::*;

use crate::{Error, Pixels};

/// How `extract` samples.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The images are looked at in blocks of this size, which only changes the rounding.
    pub block_size: usize,
    /// Around a sample, the values have to be even up to this many pixels away.
    pub radius: usize,
    /// How many samples to take at most for each exposure, channel and quantized value.
    pub max_count: usize,
    /// How many different values a channel is taken to have.
    pub quantization: usize,
    pub seed: u32,
    /// Take pixels from a coarse grid instead, all the same for how even or bright they are:
    /// for images whose values are linear, which need no calibration.
    pub grid: bool,
}

/// What one of a group's images has at a sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Description {
    pub view: IndexT,
    pub exposure: f32,
    pub color: [f32; 3],
    pub variance: [f32; 3],
}

/// A pixel, and what it is in the images where it can be used, by exposure.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub x: u64,
    pub y: u64,
    pub descriptions: Vec<Description>,
}

/// One of the images of a group.
#[derive(Clone, Copy)]
pub struct Bracket<'a> {
    pub view: IndexT,
    pub exposure: f64,
    pub pixels: &'a Pixels,
}

/// The number of a channel's quantized value, if the value is within the range.
fn quantized(value: f32, quantization: usize) -> Option<u32> {
    let number = (value * (quantization - 1) as f32).round();
    (number >= 0.0 && number < quantization as f32).then_some(number as u32)
}

/// The sums of an image's block from its corner to each pixel.
struct Integral {
    width: usize,
    sums: Vec<[f64; 3]>,
    squares: Vec<[f64; 3]>,
}

impl Integral {
    fn new(pixels: &Pixels, image_width: usize, at: (usize, usize), size: (usize, usize)) -> Self {
        let (width, height) = size;
        let mut sums = vec![[0.0; 3]; width * height];
        let mut squares = sums.clone();
        for y in 0..height {
            let row = &pixels[(at.1 + y) * image_width + at.0..][..width];
            for (x, color) in row.iter().enumerate() {
                let i = y * width + x;
                for c in 0..3 {
                    let add = |sums: &mut [[f64; 3]], value: f64| {
                        // In upstream's order, for the rounding.
                        sums[i][c] = match (x, y) {
                            (0, 0) => value,
                            (_, 0) => sums[i - 1][c] + value,
                            (0, _) => sums[i - width][c] + value,
                            _ => {
                                sums[i - 1][c] - sums[i - width - 1][c] + sums[i - width][c] + value
                            }
                        };
                    };
                    add(&mut sums, f64::from(color[c]));
                    add(&mut squares, f64::from(color[c] * color[c]));
                }
            }
        }
        Self {
            width,
            sums,
            squares,
        }
    }

    /// The variance within `radius` of a pixel that is farther than that from the first row and
    /// column.
    fn variance(&self, x: usize, y: usize, radius: usize) -> [f32; 3] {
        let area = ((2 * radius + 1) * (2 * radius + 1)) as f64;
        let (left, right) = (x - radius - 1, x + radius);
        let (top, bottom) = (y - radius - 1, y + radius);
        std::array::from_fn(|c| {
            let total = |sums: &[[f64; 3]]| {
                let at = |y: usize, x: usize| sums[y * self.width + x][c];
                at(bottom, right) + at(top, left) - at(bottom, left) - at(top, right)
            };
            let (sum, squares) = (total(&self.sums), total(&self.squares));
            ((squares - (sum * sum) / area) / area) as f32
        })
    }
}

/// The blocks of an image. The usable pixels of neighbours lie side by side.
struct Blocks {
    width: usize,
    height: usize,
    size: usize,
    radius: usize,
}

impl Blocks {
    fn step(&self) -> usize {
        self.size - (2 * self.radius + 1)
    }

    /// The first pixel and the size of a block.
    fn place(&self, column: usize, row: usize) -> ((usize, usize), (usize, usize)) {
        let at = (column * self.step(), row * self.step());
        let size = (
            self.size.min(self.width - at.0),
            self.size.min(self.height - at.1),
        );
        (at, size)
    }

    /// The block a pixel is a usable one of.
    fn of(&self, x: usize, y: usize) -> (usize, usize) {
        let block = |v: usize| (v - self.radius - 1) / self.step();
        (block(x), block(y))
    }
}

/// Which of a pixel's `values`, by exposure, can be used: a run of them where the pixel gets
/// brighter without changing its color, before it saturates. The first and the one after the
/// last; the same if there are none.
fn usable_run(values: impl Fn(usize) -> [f32; 3], count: usize) -> [u16; 2] {
    let norm = |c: [f32; 3]| (c[0] * c[0] + (c[1] * c[1] + c[2] * c[2])).sqrt();
    let mut run: Option<(usize, usize)> = None;
    for k in 1..count {
        let (before, now) = (values(k - 1), values(k));
        if now.iter().any(|&v| v > 0.99) {
            continue;
        }
        let mut valid =
            (0..3).any(|c| now[c] > 1.004 * before[c]) && !(0..3).any(|c| now[c] < before[c]);
        // The hue can only be told where there is some light.
        if norm(before) > 0.1 {
            let dot = before[0] * now[0] + (before[1] * now[1] + before[2] * now[2]);
            if dot / (norm(before) * norm(now)) < 0.95 {
                valid = false;
            }
        }
        if valid {
            run = Some((run.map_or(k - 1, |r| r.0), k));
        } else if run.is_some() {
            break;
        }
    }
    run.map_or([0, 0], |(first, last)| [first as u16, last as u16 + 1])
}

/// The usable images of every pixel, for sampling even spots.
fn even_runs(brackets: &[Bracket], blocks: &Blocks) -> Vec<[u16; 2]> {
    let (width, height, radius) = (blocks.width, blocks.height, blocks.radius);
    let mut runs = vec![[0u16; 2]; width * height];
    let first = ((radius + 1) * width).min(runs.len());
    runs[first..]
        .par_chunks_mut(blocks.step() * width)
        .enumerate()
        .for_each(|(row, runs)| {
            for column in 0..width.div_ceil(blocks.step()) {
                let (at, size) = blocks.place(column, row);
                if size.0 <= 2 * radius + 1 || size.1 <= 2 * radius + 1 {
                    continue;
                }
                let integrals: Vec<Integral> = brackets
                    .iter()
                    .map(|b| Integral::new(b.pixels, width, at, size))
                    .collect();
                for y in radius + 1..size.1 - radius {
                    for x in radius + 1..size.0 - radius {
                        let even = integrals
                            .iter()
                            .all(|i| !i.variance(x, y, radius).iter().any(|&v| v > 0.05));
                        if even {
                            let pixel = (at.1 + y) * width + at.0 + x;
                            runs[(y - radius - 1) * width + at.0 + x] =
                                usable_run(|k| brackets[k].pixels[pixel], brackets.len());
                        }
                    }
                }
            }
        });
    runs
}

/// Calls `visit` with the pixels of a grid over a square that stands on its corner in the middle
/// of the image, as wide as the image's shorter side is long: it suits fisheye images as well.
pub fn for_grid(width: usize, height: usize, mut visit: impl FnMut(usize, usize)) {
    const STEP: usize = 16;
    let (w, h) = (width as i64, height as i64);
    let (half_w, half_h) = (w / 2, h / 2);
    let landscape = h <= w;
    let rows = if landscape {
        0..h
    } else {
        (h - w) / 2..(h + w) / 2
    };
    for y in rows.step_by(STEP) {
        let (first, end) = match (landscape, y < half_h) {
            (true, true) => (half_w - y, half_w + y),
            (true, false) => (y - (h - half_w), half_w + h - y),
            (false, true) => (half_h - y, w - half_h + y),
            (false, false) => (y - half_h, w + half_h - y),
        };
        for x in (first.max(0)..end.min(w)).step_by(STEP) {
            visit(x as usize, y as usize);
        }
    }
}

/// Samples a group of images of the same view, given by rising exposure.
pub fn extract(
    brackets: &[Bracket],
    (width, height): (usize, usize),
    options: &Options,
) -> Result<Vec<Sample>, Error> {
    let radius = options.radius;
    if options.block_size <= 2 * radius + 1 {
        return Err(Error::BlockSize(2 * radius + 1));
    }
    if (width * height) as u64 > u64::from(u32::MAX) || brackets.len() >= usize::from(u16::MAX) {
        return Err(Error::TooLarge);
    }
    let blocks = Blocks {
        width,
        height,
        size: options.block_size,
        radius,
    };
    let mut runs = if options.grid {
        let mut runs = vec![[0u16; 2]; width * height];
        for_grid(width, height, |x, y| {
            runs[y * width + x] = [0, brackets.len() as u16];
        });
        runs
    } else {
        even_runs(brackets, &blocks)
    };
    let chosen = choose(brackets, (width, height), options, &mut runs);

    // The variances were not kept, for they take more room than the images.
    let mut by_block: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    if !options.grid {
        for (i, &(pixel, _)) in chosen.iter().enumerate() {
            let block = blocks.of(pixel % width, pixel / width);
            by_block.entry(block).or_default().push(i);
        }
    }
    let mut samples: Vec<Sample> = chosen
        .par_iter()
        .map(|&(pixel, [first, end])| Sample {
            x: (pixel % width) as u64,
            y: (pixel / width) as u64,
            descriptions: brackets[usize::from(first)..usize::from(end)]
                .iter()
                .map(|bracket| Description {
                    view: bracket.view,
                    exposure: bracket.exposure as f32,
                    color: bracket.pixels[pixel],
                    variance: [0.0; 3],
                })
                .collect(),
        })
        .collect();
    let variances: Vec<(usize, Vec<[f32; 3]>)> = by_block
        .into_par_iter()
        .flat_map_iter(|((column, row), members)| {
            let (at, size) = blocks.place(column, row);
            let integrals: Vec<Integral> = brackets
                .iter()
                .map(|b| Integral::new(b.pixels, width, at, size))
                .collect();
            let chosen = &chosen;
            members.into_iter().map(move |i| {
                let (pixel, [first, end]) = chosen[i];
                let (x, y) = (pixel % width - at.0, pixel / width - at.1);
                let variances = integrals[usize::from(first)..usize::from(end)]
                    .iter()
                    .map(|integral| integral.variance(x, y, radius))
                    .collect();
                (i, variances)
            })
        })
        .collect();
    for (i, variances) in variances {
        for (description, variance) in samples[i].descriptions.iter_mut().zip(variances) {
            description.variance = variance;
        }
    }
    Ok(samples)
}

/// Picks pixels for every exposure, channel and quantized value: at most `max_count` of those
/// that have it, by chance. Returns the pixels with their usable images.
fn choose(
    brackets: &[Bracket],
    (width, height): (usize, usize),
    options: &Options,
    runs: &mut [[u16; 2]],
) -> Vec<(usize, [u16; 2])> {
    let radius = options.radius;
    let candidates: Vec<(u32, [u16; 2])> = (radius..height.saturating_sub(radius))
        .into_par_iter()
        .flat_map_iter(|y| {
            let runs = &*runs;
            (radius..width.saturating_sub(radius)).filter_map(move |x| {
                let pixel = y * width + x;
                let run = runs[pixel];
                (run[0] < run[1]).then_some((pixel as u32, run))
            })
        })
        .collect();
    let mut exposures: Vec<f32> = brackets.iter().map(|b| b.exposure as f32).collect();
    exposures.sort_by(f32::total_cmp);
    exposures.dedup();

    let mut generator = Mt19937::new(options.seed);
    let mut chosen = Vec::new();
    for exposure in exposures {
        let same: Vec<usize> = (0..brackets.len())
            .filter(|&k| brackets[k].exposure as f32 == exposure)
            .collect();
        #[allow(clippy::needless_range_loop)]
        for channel in 0..3 {
            // The value and the pixel in one number.
            let mut found: Vec<u64> = candidates
                .par_iter()
                .flat_map_iter(|&(pixel, run)| {
                    same.iter()
                        .filter(move |&&k| (usize::from(run[0])..usize::from(run[1])).contains(&k))
                        .filter_map(move |&k| {
                            let value = brackets[k].pixels[pixel as usize][channel];
                            quantized(value, options.quantization)
                                .map(|value| u64::from(value) << 32 | u64::from(pixel))
                        })
                })
                .collect();
            found.par_sort_unstable();
            for group in found.chunk_by(|a, b| a >> 32 == b >> 32) {
                let mut pixels: Vec<usize> =
                    group.iter().map(|&v| (v & 0xffff_ffff) as usize).collect();
                if pixels.len() > options.max_count {
                    // Upstream sorts them by column before shuffling.
                    pixels.par_sort_unstable_by_key(|&p| (p % width, p / width));
                    generator.shuffle_start(&mut pixels, options.max_count);
                    pixels.truncate(options.max_count);
                }
                for pixel in pixels {
                    let run = std::mem::take(&mut runs[pixel]);
                    if run[0] < run[1] {
                        chosen.push((pixel, run));
                    }
                }
            }
        }
    }
    chosen
}

/// Writes upstream's file of samples.
pub fn write(path: &Path, samples: &[Sample]) -> Result<(), Error> {
    let mut bytes = Vec::new();
    bytes.extend((samples.len() as u64).to_le_bytes());
    for sample in samples {
        for number in [sample.x, sample.y, sample.descriptions.len() as u64] {
            bytes.extend(number.to_le_bytes());
        }
        for d in &sample.descriptions {
            bytes.extend(d.view.to_le_bytes());
            for number in [d.exposure].iter().chain(&d.color).chain(&d.variance) {
                bytes.extend(number.to_le_bytes());
            }
        }
    }
    std::fs::write(path, bytes).map_err(|e| Error::Io(path.to_owned(), e))
}

pub fn read(path: &Path) -> Result<Vec<Sample>, Error> {
    let bytes = std::fs::read(path).map_err(|e| Error::Io(path.to_owned(), e))?;
    parse(&bytes).ok_or_else(|| Error::Samples(path.to_owned()))
}

fn parse(mut bytes: &[u8]) -> Option<Vec<Sample>> {
    fn next<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
        let mut value = [0; N];
        bytes.read_exact(&mut value).ok()?;
        Some(value)
    }
    let number = |bytes: &mut &[u8]| next(bytes).map(u64::from_le_bytes);
    let color = |bytes: &mut &[u8]| -> Option<[f32; 3]> {
        let mut value = || next(bytes).map(f32::from_le_bytes);
        Some([value()?, value()?, value()?])
    };
    let count = number(&mut bytes)?;
    let mut samples = Vec::new();
    for _ in 0..count {
        let (x, y) = (number(&mut bytes)?, number(&mut bytes)?);
        let descriptions = (0..number(&mut bytes)?)
            .map(|_| {
                Some(Description {
                    view: next(&mut bytes).map(IndexT::from_le_bytes)?,
                    exposure: next(&mut bytes).map(f32::from_le_bytes)?,
                    color: color(&mut bytes)?,
                    variance: color(&mut bytes)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        samples.push(Sample { x, y, descriptions });
    }
    bytes.is_empty().then_some(samples)
}

/// The samples of all groups that are used, a limited number for each exposure, channel and
/// quantized value: upstream's `Sampling`.
pub struct Selection {
    /// The group and the sample, by exposure (its bits), channel and value.
    positions: BTreeMap<(u32, usize, u32), Vec<(u32, u32)>>,
    quantization: usize,
    seed: u32,
}

impl Selection {
    pub fn new(quantization: usize, seed: u32) -> Self {
        Self {
            positions: BTreeMap::new(),
            quantization,
            seed,
        }
    }

    pub fn add(&mut self, group: usize, samples: &[Sample]) {
        for (index, sample) in samples.iter().enumerate() {
            for description in &sample.descriptions {
                for (channel, &value) in description.color.iter().enumerate() {
                    if let Some(value) = quantized(value, self.quantization) {
                        self.positions
                            .entry((description.exposure.to_bits(), channel, value))
                            .or_default()
                            .push((group as u32, index as u32));
                    }
                }
            }
        }
        self.limit(&mut Mt19937::new(self.seed), 500);
    }

    /// Cuts every list to `most`, by chance. Returns how many positions are left.
    fn limit(&mut self, generator: &mut Mt19937, most: usize) -> usize {
        let mut total = 0;
        for list in self.positions.values_mut() {
            if list.len() > most {
                generator.shuffle_start(list, most);
                list.truncate(most);
            }
            total += list.len();
        }
        total
    }

    /// Leaves at most `most` positions in all, the same number for each value.
    pub fn reduce(&mut self, most: usize) {
        let mut generator = Mt19937::new(self.seed);
        let mut limit = 500;
        while self.limit(&mut generator, limit) > most && limit > 0 {
            limit -= 10;
        }
    }

    /// The samples of a group that are used.
    pub fn used(&self, group: usize, samples: &[Sample]) -> Vec<Sample> {
        let indices: BTreeSet<u32> = self
            .positions
            .values()
            .flatten()
            .filter(|&&(g, _)| g as usize == group)
            .map(|&(_, index)| index)
            .collect();
        indices
            .into_iter()
            .map(|index| samples[index as usize].clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: Options = Options {
        block_size: 64,
        radius: 5,
        max_count: 7,
        quantization: 1024,
        seed: Mt19937::DEFAULT_SEED,
        grid: false,
    };

    /// Flat squares of 16 pixels at three exposures.
    fn images(width: usize, height: usize) -> Vec<Vec<[f32; 3]>> {
        [0.25, 0.5, 1.0]
            .iter()
            .map(|exposure| {
                (0..width * height)
                    .map(|i| {
                        let square = (i / width / 16) * 7 + (i % width) / 16;
                        let light = (square % 40) as f32 / 30.0;
                        [light, light * 0.9, light * 0.8].map(|v| (v * exposure).min(1.0))
                    })
                    .collect()
            })
            .collect()
    }

    fn brackets(images: &[Vec<[f32; 3]>]) -> Vec<Bracket<'_>> {
        images
            .iter()
            .enumerate()
            .map(|(k, pixels)| Bracket {
                view: k as IndexT + 10,
                exposure: [0.25, 0.5, 1.0][k],
                pixels,
            })
            .collect()
    }

    #[test]
    fn samples_are_limited_and_usable() {
        let size = (200, 150);
        let images = images(size.0, size.1);
        let samples = extract(&brackets(&images), size, &OPTIONS).unwrap();
        assert!(!samples.is_empty());
        let mut places = BTreeSet::new();
        for sample in &samples {
            assert!(places.insert((sample.x, sample.y)));
            assert!(sample.descriptions.len() >= 2);
            assert!(sample.x >= 6 && sample.x < 195 && sample.y >= 6 && sample.y < 145);
            for pair in sample.descriptions.windows(2) {
                assert!(pair[0].exposure < pair[1].exposure);
                assert!(pair[0].color[0] < pair[1].color[0] && pair[1].color[0] <= 0.99);
            }
        }
        let again = extract(&brackets(&images), size, &OPTIONS).unwrap();
        assert_eq!(samples, again);
        // The size of the blocks only matters for the rounding.
        let other = Options {
            block_size: 41,
            ..OPTIONS
        };
        let other = extract(&brackets(&images), size, &other).unwrap();
        let places = |s: &[Sample]| -> Vec<(u64, u64)> { s.iter().map(|s| (s.x, s.y)).collect() };
        assert_eq!(places(&samples), places(&other));
    }

    #[test]
    fn small_images_and_blocks() {
        for size in [(1, 1), (11, 30), (13, 13), (75, 12)] {
            let images = images(size.0, size.1);
            extract(&brackets(&images), size, &OPTIONS).unwrap();
        }
        let options = Options {
            block_size: 11,
            ..OPTIONS
        };
        assert!(matches!(
            extract(&[], (30, 30), &options),
            Err(Error::BlockSize(11))
        ));
    }

    #[test]
    fn the_grid_stays_inside() {
        for (width, height) in [(33, 33), (65, 65), (640, 480), (480, 640), (1, 9), (17, 16)] {
            for_grid(width, height, |x, y| assert!(x < width && y < height));
        }
        let mut count = 0;
        for_grid(640, 480, |_, _| count += 1);
        assert!(count > 400);
    }

    #[test]
    fn files() {
        let size = (100, 60);
        let images = images(size.0, size.1);
        let options = Options {
            grid: true,
            ..OPTIONS
        };
        let samples = extract(&brackets(&images), size, &options).unwrap();
        assert!(samples.iter().all(|s| s.descriptions.len() == 3));
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tests");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("hdr_samples.dat");
        write(&path, &samples).unwrap();
        assert_eq!(read(&path).unwrap(), samples);
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), 8 + samples.len() * (24 + 3 * 32));
        assert!(parse(&bytes[..bytes.len() - 1]).is_none());
    }

    #[test]
    fn selections_are_reduced() {
        let size = (200, 150);
        let images = images(size.0, size.1);
        let samples = extract(&brackets(&images), size, &OPTIONS).unwrap();
        let mut selection = Selection::new(1024, 1);
        selection.add(0, &samples);
        selection.add(1, &samples[..3]);
        assert_eq!(selection.used(0, &samples), samples);
        assert_eq!(selection.used(1, &samples).len(), 3);
        selection.reduce(0);
        assert!(selection.used(0, &samples).is_empty());
    }
}
