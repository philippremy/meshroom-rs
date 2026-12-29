//! Fits the depths that a network estimated for single images to measured ones, all images at
//! once, and tells where they can be trusted.
//!
//! The network gets shapes right, but each image has its own error in size and a slow bend across
//! it. So every image has a coarse grid of factors for its depths, bilinear between its knots.
//! They are chosen so that the depths match those that were measured in the image, that images
//! which see the same place put it at the same place, and that the factors change smoothly. The
//! second is what holds depths together far from anything measured.

use nalgebra::{DMatrix, DVector, Matrix3, Vector3};
use rayon::prelude::*;

/// How many cells of the grid there are along an image's longer side.
const CELLS: f64 = 6.0;
/// How much the logarithm of depth may change between neighbors on a surface, for a map 504
/// pixels long: more is an edge, where the network blurs from one depth to the other.
const EDGE: f32 = 0.03;
/// Images each image is compared with: those that see most of the same.
const NEIGHBORS: usize = 16;
/// Measured depths needed to size an image's depths by them alone.
const ENOUGH: usize = 200;
/// Samples taken anew in each round, of an image's measured depths and of each pair of images.
const MEASURED_SAMPLES: usize = 3000;
const PAIR_SAMPLES: usize = 700;
/// The largest differences taken for the same surface, round by round, as logarithms.
const GATES: [f64; 7] = [0.3, 0.2, 0.15, 0.1, 0.08, 0.06, 0.05];
const ROUNDS: usize = 12;
/// A place is covered if this many other images measured a depth there, no further off than this.
const COVERED_BY: usize = 2;
const COVERED_WITHIN: f64 = 0.03;
/// How far off a depth may be from a measured one next to it to be moved there, as a logarithm,
/// and over which distances, relative to the image's longer side.
const CORRECTED_WITHIN: f64 = 0.06;
const CORRECTION_RADII: [f64; 3] = [0.03, 0.01, 0.003];
/// Weights of the measured depths, of agreeing with other images, and of bends and slopes in the
/// grid.
const MEASURED: f64 = 2.0;
const AGREEMENT: f64 = 1.5;
const BEND: f64 = 10.0;
const SLOPE: f64 = 1.0;

/// An image's estimated and measured depths, along the camera's axis.
pub struct Image {
    pub width: usize,
    pub height: usize,
    /// Row by row; not finite where unknown.
    pub estimated: Vec<f32>,
    /// Zero where nothing was measured.
    pub measured: Vec<f32>,
    /// From a pixel to the direction it sees in the world, with a depth of one.
    pub pixel_to_ray: Matrix3<f64>,
    /// From the world, relative to the center, to pixels.
    pub to_pixel: Matrix3<f64>,
    pub center: Vector3<f64>,
}

/// An image's depths after the fit.
pub struct Fitted {
    /// Along the camera's axis; NaN where unknown.
    pub depth: Vec<f32>,
    /// Where it lies on a surface that enough other images see at the same place.
    pub trusted: Vec<bool>,
    /// Where other images measured the place already, better than it was estimated.
    pub covered: Vec<bool>,
    /// How far measured depths were from it before it was moved onto them, relative to them: the
    /// median.
    pub error: Option<f32>,
}

/// Between four values.
#[derive(Clone, Copy)]
struct Between {
    index: [usize; 4],
    weight: [f64; 4],
}

impl Between {
    /// In a grid `width` wide, both at least 2 wide and high; `None` outside.
    fn new(x: f64, y: f64, width: usize, height: usize) -> Option<Self> {
        let inside = x >= 0.0 && y >= 0.0 && x <= (width - 1) as f64 && y <= (height - 1) as f64;
        if !inside {
            return None;
        }
        let (x0, y0) = ((x as usize).min(width - 2), (y as usize).min(height - 2));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let first = y0 * width + x0;
        Some(Self {
            index: [first, first + 1, first + width, first + width + 1],
            weight: [
                (1.0 - fx) * (1.0 - fy),
                fx * (1.0 - fy),
                (1.0 - fx) * fy,
                fx * fy,
            ],
        })
    }

    fn of(&self, value: impl Fn(usize) -> f64) -> f64 {
        (self.index.iter().zip(self.weight))
            .map(|(&i, w)| value(i) * w)
            .sum()
    }
}

/// The value between the pixels of a map; `None` outside.
pub fn sample(map: &[f32], width: usize, height: usize, x: f64, y: f64) -> Option<f32> {
    let between = Between::new(x, y, width, height)?;
    Some(between.of(|i| f64::from(map[i])) as f32)
}

/// An image during the fit.
struct Fit<'a> {
    image: &'a Image,
    /// The logarithm of the estimated depth, sized by the measured ones.
    log: Vec<f32>,
    surface: Vec<bool>,
    /// The pixels with a measured depth that are on a surface.
    measured: Vec<usize>,
    cell: f64,
    columns: usize,
    rows: usize,
}

impl<'a> Fit<'a> {
    fn new(image: &'a Image, scale: f64) -> Self {
        let (width, height) = (image.width, image.height);
        let log: Vec<f32> = (image.estimated.iter())
            .map(|&d| {
                if d.is_finite() && d > 0.0 {
                    (f64::from(d) * scale).ln() as f32
                } else {
                    f32::NAN
                }
            })
            .collect();
        let long = width.max(height) as f64;
        let edge = EDGE * (504.0 / long) as f32;
        let surface: Vec<bool> = (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                let (mut low, mut high) = (f32::MAX, f32::MIN);
                for y in y.saturating_sub(1)..(y + 2).min(height) {
                    for x in x.saturating_sub(1)..(x + 2).min(width) {
                        let v = log[y * width + x];
                        if v.is_nan() {
                            return false;
                        }
                        (low, high) = (low.min(v), high.max(v));
                    }
                }
                high - low < edge
            })
            .collect();
        let measured = (0..width * height)
            .filter(|&i| image.measured[i] > 0.0 && surface[i])
            .collect();
        let cell = long / CELLS;
        let knots = |size: usize| (size as f64 / cell).ceil() as usize + 1;
        Self {
            image,
            log,
            surface,
            measured,
            cell,
            columns: knots(width),
            rows: knots(height),
        }
    }

    fn knots(&self, x: f64, y: f64) -> Option<Between> {
        Between::new(x / self.cell, y / self.cell, self.columns, self.rows)
    }

    /// The logarithm of a pixel's depth with these factors.
    fn at(&self, pixel: usize, grid: &DVector<f64>) -> (f64, Between) {
        let (x, y) = (pixel % self.image.width, pixel / self.image.width);
        let knots = (self.knots(x as f64, y as f64)).expect("the grid covers the image");
        (f64::from(self.log[pixel]) + knots.of(|k| grid[k]), knots)
    }

    /// Where another image sees the point of this one's pixel, and how deep.
    fn seen_by(&self, pixel: usize, log: f64, other: &Self) -> Option<(f64, f64, f64)> {
        let (x, y) = (pixel % self.image.width, pixel / self.image.width);
        let ray = self.image.pixel_to_ray * Vector3::new(x as f64, y as f64, 1.0);
        let point = self.image.center + ray * log.exp();
        let p = other.image.to_pixel * (point - other.image.center);
        (p.z > 0.0).then(|| (p.x / p.z, p.y / p.z, p.z))
    }

    /// The logarithm of the depth between this image's pixels, without its factors.
    fn between(&self, x: f64, y: f64) -> Option<f64> {
        let between = Between::new(x, y, self.image.width, self.image.height)?;
        let log = between.of(|i| f64::from(self.log[i]));
        log.is_finite().then_some(log)
    }

    /// Pixels spread evenly over the image, others in each round.
    fn spread(&self, count: usize, round: usize) -> impl Iterator<Item = usize> + '_ {
        // The plane's counterpart of the golden ratio: any run of these points is spread out.
        let place = move |k: usize, step: f64, size: usize| {
            ((((round * count + k) as f64 * step).fract() * size as f64) as usize).min(size - 1)
        };
        (0..count).map(move |k| {
            let x = place(k, 0.754_877_666_246_692_7, self.image.width);
            let y = place(k, 0.569_840_290_998_053_2, self.image.height);
            y * self.image.width + x
        })
    }
}

/// The normal equations of two images' factors, or of one's.
struct Equations {
    images: (usize, usize),
    own: DMatrix<f64>,
    cross: DMatrix<f64>,
    other: DMatrix<f64>,
    right: (DVector<f64>, DVector<f64>),
}

impl Equations {
    fn new(images: (usize, usize), sizes: (usize, usize)) -> Self {
        Self {
            images,
            own: DMatrix::zeros(sizes.0, sizes.0),
            cross: DMatrix::zeros(sizes.0, sizes.1),
            other: DMatrix::zeros(sizes.1, sizes.1),
            right: (DVector::zeros(sizes.0), DVector::zeros(sizes.1)),
        }
    }

    /// Adds an equation: the first image's factors there times `slope`, less the second's, are
    /// `value`.
    fn add(&mut self, own: &Between, slope: f64, other: Option<&Between>, value: f64, weight: f64) {
        for (&i, a) in own.index.iter().zip(own.weight) {
            let a = a * slope * weight;
            self.right.0[i] += a * value;
            for (&j, b) in own.index.iter().zip(own.weight) {
                self.own[(i, j)] += a * b * slope;
            }
            if let Some(other) = other {
                for (&j, b) in other.index.iter().zip(other.weight) {
                    self.cross[(i, j)] -= a * b;
                }
            }
        }
        if let Some(other) = other {
            for (&i, a) in other.index.iter().zip(other.weight) {
                self.right.1[i] -= a * weight * value;
                for (&j, b) in other.index.iter().zip(other.weight) {
                    self.other[(i, j)] += a * b * weight;
                }
            }
        }
    }
}

/// The weight of a difference, so that few large ones do not matter (Cauchy's).
fn robust(difference: f64, sigma: f64) -> f64 {
    1.0 / (1.0 + (difference / sigma).powi(2))
}

/// Whether a depth close to this one was measured at or next to a pixel.
fn measured_near(image: &Image, x: f64, y: f64, depth: f64) -> bool {
    let (x, y) = (x.round() as usize, y.round() as usize);
    let rows = y.saturating_sub(1)..(y + 2).min(image.height);
    rows.into_iter().any(|y| {
        (x.saturating_sub(1)..(x + 2).min(image.width)).any(|x| {
            let measured = f64::from(image.measured[y * image.width + x]);
            measured > 0.0 && (measured / depth - 1.0).abs() < COVERED_WITHIN
        })
    })
}

/// Blurs with a box of `radius` pixels to each side, three times: close to a Gaussian. Outside of
/// the map is zero.
fn blur(map: &mut [f32], width: usize, radius: usize) {
    let height = map.len() / width;
    let mut line = Vec::new();
    let mut pass = |map: &mut [f32], first: usize, step: usize, count: usize| {
        line.clear();
        line.extend((0..count).map(|k| f64::from(map[first + k * step])));
        let mut sum: f64 = line.iter().take(radius).sum();
        for k in 0..count {
            sum += line.get(k + radius).copied().unwrap_or(0.0);
            map[first + k * step] = (sum / (2 * radius + 1) as f64) as f32;
            if k >= radius {
                sum -= line[k - radius];
            }
        }
    };
    for _ in 0..3 {
        for y in 0..height {
            pass(map, y * width, 1, width);
        }
        for x in 0..width {
            pass(map, x, width, height);
        }
    }
}

/// Moves an image's depths onto what was measured nearby, in it or in its neighbors. Further
/// away they stay as they are.
fn correct(fits: &[Fit], logs: &[Vec<f64>], i: usize, neighbors: &[usize]) -> Vec<f64> {
    let (own, width) = (&fits[i], fits[i].image.width);
    let mut off = vec![0.0f32; logs[i].len()];
    let mut count = vec![0.0f32; logs[i].len()];
    let mut add = |pixel: usize, log: f64| {
        let difference = log - logs[i][pixel];
        if own.surface[pixel] && difference.abs() < CORRECTED_WITHIN {
            off[pixel] += difference as f32;
            count[pixel] += 1.0;
        }
    };
    for &pixel in &own.measured {
        add(pixel, f64::from(own.image.measured[pixel]).ln());
    }
    for &j in neighbors {
        for &pixel in &fits[j].measured {
            let log = f64::from(fits[j].image.measured[pixel]).ln();
            if let Some((x, y, depth)) = fits[j].seen_by(pixel, log, own)
                && Between::new(x, y, width, own.image.height).is_some()
            {
                add(y.round() as usize * width + x.round() as usize, depth.ln());
            }
        }
    }
    for (off, count) in off.iter_mut().zip(&mut count) {
        if *count > 0.0 {
            *off /= *count;
            *count = 1.0;
        }
    }
    let mut result = logs[i].clone();
    let long = width.max(own.image.height) as f64;
    // From coarse to fine, each for what the ones before left.
    for share in CORRECTION_RADII {
        let radius = ((long * share) as usize).max(1);
        let (mut sum, mut weight) = (off.clone(), count.clone());
        blur(&mut sum, width, radius);
        blur(&mut weight, width, radius);
        for pixel in 0..result.len() {
            // Fades out where little was measured.
            let change = sum[pixel] / (weight[pixel] + 0.02);
            result[pixel] += f64::from(change);
            if count[pixel] > 0.0 {
                off[pixel] -= change;
            }
        }
    }
    result
}

/// The equations that keep a grid smooth.
fn smooth(fit: &Fit) -> DMatrix<f64> {
    let count = fit.columns * fit.rows;
    // The little on the diagonal ties down factors that nothing else does.
    let mut matrix = DMatrix::identity(count, count) * 1e-3;
    let mut add = |terms: &[(usize, f64)], weight: f64| {
        for &(i, a) in terms {
            for &(j, b) in terms {
                matrix[(i, j)] += a * b * weight * weight;
            }
        }
    };
    for (step, along, across) in [
        (1, fit.columns, fit.rows),
        (fit.columns, fit.rows, fit.columns),
    ] {
        for line in 0..across {
            let first = line * if step == 1 { fit.columns } else { 1 };
            for k in 0..along - 1 {
                let i = first + k * step;
                add(&[(i, 1.0), (i + step, -1.0)], SLOPE);
                if k + 2 < along {
                    add(&[(i, 1.0), (i + step, -2.0), (i + 2 * step, 1.0)], BEND);
                }
            }
        }
    }
    matrix
}

/// Solves the equations by conjugate gradients, starting from `grids`. Each image's own part is
/// inverted to speed it up.
fn solve(
    own: Vec<DMatrix<f64>>,
    cross: &[Equations],
    right: &[DVector<f64>],
    grids: &mut [DVector<f64>],
) {
    let inverses: Vec<_> = (own.par_iter())
        .map(|m| m.clone().cholesky().expect("is positive definite"))
        .collect();
    let apply = |x: &[DVector<f64>]| {
        let mut result: Vec<_> = own.par_iter().zip(x).map(|(m, x)| m * x).collect();
        for e in cross {
            let (i, j) = e.images;
            result[i] += &e.cross * &x[j];
            result[j] += e.cross.tr_mul(&x[i]);
        }
        result
    };
    let dot = |a: &[DVector<f64>], b: &[DVector<f64>]| -> f64 {
        a.iter().zip(b).map(|(a, b)| a.dot(b)).sum()
    };
    let precondition = |r: &[DVector<f64>]| -> Vec<_> {
        r.iter().zip(&inverses).map(|(r, m)| m.solve(r)).collect()
    };
    let mut residual: Vec<_> = (apply(grids).into_iter().zip(right))
        .map(|(a, b)| b - a)
        .collect();
    let mut z = precondition(&residual);
    let mut direction = z.clone();
    let mut size = dot(&residual, &z);
    let enough = 1e-12 * dot(right, &precondition(right));
    for _ in 0..500 {
        if size <= enough {
            break;
        }
        let applied = apply(&direction);
        let step = size / dot(&direction, &applied);
        for (i, grid) in grids.iter_mut().enumerate() {
            grid.axpy(step, &direction[i], 1.0);
            residual[i].axpy(-step, &applied[i], 1.0);
        }
        z = precondition(&residual);
        let next = dot(&residual, &z);
        for (direction, z) in direction.iter_mut().zip(&z) {
            direction.axpy(1.0, z, next / size);
        }
        size = next;
    }
}

/// The median; `None` of nothing.
fn median(mut values: Vec<f64>) -> Option<f64> {
    let middle = values.len() / 2;
    (!values.is_empty()).then(|| *values.select_nth_unstable_by(middle, f64::total_cmp).1)
}

/// For each image, the others that see most of what it sees.
fn neighbors(fits: &[Fit]) -> Vec<Vec<usize>> {
    (0..fits.len())
        .into_par_iter()
        .map(|i| {
            let points: Vec<_> = (fits[i].spread(200, 0))
                .filter(|&pixel| fits[i].log[pixel].is_finite())
                .collect();
            let mut shared: Vec<(usize, usize)> = (0..fits.len())
                .filter(|&j| j != i)
                .map(|j| {
                    let seen = points.iter().filter(|&&pixel| {
                        let log = f64::from(fits[i].log[pixel]);
                        (fits[i].seen_by(pixel, log, &fits[j]))
                            .and_then(|(x, y, _)| fits[j].between(x, y))
                            .is_some()
                    });
                    (seen.count(), j)
                })
                .filter(|&(count, _)| count >= 6)
                .collect();
            shared.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            shared.truncate(NEIGHBORS);
            shared.into_iter().map(|(_, j)| j).collect()
        })
        .collect()
}

/// Two images' equations: that they put what both see at the same place.
fn agree(
    fits: &[Fit],
    grids: &[DVector<f64>],
    (i, j): (usize, usize),
    round: usize,
    gate: f64,
    sigma: f64,
) -> Equations {
    let (own, other) = (&fits[i], &fits[j]);
    let mut equations = Equations::new((i, j), (grids[i].len(), grids[j].len()));
    for pixel in own.spread(PAIR_SAMPLES, round) {
        if !own.surface[pixel] {
            continue;
        }
        let (log, knots) = own.at(pixel, &grids[i]);
        // How much deeper the other image sees the point than it has it, before its factor.
        let difference = |log: f64| {
            let (x, y, depth) = own.seen_by(pixel, log, other)?;
            Some((depth.ln() - other.between(x, y)?, x, y))
        };
        const STEP: f64 = 0.002;
        let (Some((now, x, y)), Some((then, ..))) = (difference(log), difference(log + STEP))
        else {
            continue;
        };
        if !other.surface[y.round() as usize * other.image.width + x.round() as usize] {
            continue;
        }
        let Some(others) = other.knots(x, y) else {
            continue;
        };
        let slope = (then - now) / STEP;
        let off = now - others.of(|k| grids[j][k]);
        if off.abs() < gate && (0.2..5.0).contains(&slope.abs()) {
            let value = slope * knots.of(|k| grids[i][k]) - others.of(|k| grids[j][k]) - off;
            let weight = AGREEMENT * AGREEMENT * robust(off, sigma);
            equations.add(&knots, slope, Some(&others), value, weight);
        }
    }
    equations
}

/// Fits all images. A depth is trusted if at least `views` other images have the same place no
/// further off than `tolerance`, relative to its depth. `done` is called after each round with
/// the share of the work done. `None` if no image has enough measured depths.
pub fn fit(
    images: &[Image],
    views: usize,
    tolerance: f64,
    done: impl Fn(f64),
) -> Option<Vec<Fitted>> {
    // How much larger each image's measured depths are than the estimated ones.
    let scales: Vec<Option<f64>> = (images.par_iter())
        .map(|image| {
            let ratios: Vec<f64> = (image.measured.iter().zip(&image.estimated))
                .filter(|&(&m, &e)| m > 0.0 && e.is_finite() && e > 0.0)
                .map(|(&m, &e)| f64::from(m) / f64::from(e))
                .collect();
            if ratios.len() < ENOUGH {
                return None;
            }
            median(ratios)
        })
        .collect();
    let usual = median(scales.iter().copied().flatten().collect())?;
    let fits: Vec<Fit> = (images.par_iter().zip(&scales))
        .map(|(image, scale)| Fit::new(image, scale.unwrap_or(usual)))
        .collect();
    let neighbors = neighbors(&fits);
    let pairs: Vec<(usize, usize)> = (neighbors.iter().enumerate())
        .flat_map(|(i, others)| others.iter().map(move |&j| (i, j)))
        .collect();
    let smooth: Vec<_> = fits.iter().map(smooth).collect();
    let mut grids: Vec<DVector<f64>> = (fits.iter())
        .map(|f| DVector::zeros(f.columns * f.rows))
        .collect();

    for round in 0..ROUNDS {
        let gate = GATES[round.min(GATES.len() - 1)];
        let sigma = if round > 3 { 0.01 } else { 0.03 };
        let singles: Vec<Equations> = (fits.par_iter().enumerate())
            .map(|(i, fit)| {
                let mut equations = Equations::new((i, i), (grids[i].len(), 0));
                let count = fit.measured.len();
                let taken = count.min(MEASURED_SAMPLES);
                for k in 0..taken {
                    let pixel = fit.measured[(k * count / taken + round) % count];
                    let (log, knots) = fit.at(pixel, &grids[i]);
                    let measured = f64::from(fit.image.measured[pixel]).ln();
                    let off = measured - log;
                    if off.abs() < gate {
                        let value = measured - f64::from(fit.log[pixel]);
                        let weight = MEASURED * MEASURED * robust(off, sigma);
                        equations.add(&knots, 1.0, None, value, weight);
                    }
                }
                equations
            })
            .collect();
        let both: Vec<Equations> = (pairs.par_iter())
            .map(|&pair| agree(&fits, &grids, pair, round, gate, sigma))
            .collect();
        let mut own = smooth.clone();
        let mut right: Vec<_> = grids.iter().map(|g| DVector::zeros(g.len())).collect();
        for equations in singles.iter().chain(&both) {
            let (i, j) = equations.images;
            own[i] += &equations.own;
            right[i] += &equations.right.0;
            if i != j {
                own[j] += &equations.other;
                right[j] += &equations.right.1;
            }
        }
        solve(own, &both, &right, &mut grids);
        done((round + 1) as f64 / (ROUNDS + 1) as f64);
    }

    let logs: Vec<Vec<f64>> = (fits.par_iter().zip(&grids))
        .map(|(fit, grid)| (0..fit.log.len()).map(|p| fit.at(p, grid).0).collect())
        .collect();
    let corrected: Vec<Vec<f64>> = (0..fits.len())
        .into_par_iter()
        .map(|i| correct(&fits, &logs, i, &neighbors[i]))
        .collect();
    let fitted = (0..fits.len())
        .into_par_iter()
        .map(|i| {
            let (fit, logs, fitted) = (&fits[i], &corrected[i], &logs[i]);
            let (trusted, covered) = (logs.iter().enumerate())
                .map(|(pixel, &log)| {
                    if !fit.surface[pixel] {
                        return (false, false);
                    }
                    let (mut agree, mut measured) = (0, 0);
                    for &j in &neighbors[i] {
                        let other = &fits[j];
                        let Some((x, y, depth)) = fit.seen_by(pixel, log, other) else {
                            continue;
                        };
                        let (width, height) = (other.image.width, other.image.height);
                        let Some(between) = Between::new(x, y, width, height) else {
                            continue;
                        };
                        let own = between.of(|p| corrected[j][p]);
                        agree += usize::from((depth.ln() - own).exp_m1().abs() < tolerance);
                        measured += usize::from(measured_near(other.image, x, y, depth));
                    }
                    (agree >= views, measured >= COVERED_BY)
                })
                .unzip();
            let errors = (fit.measured.iter())
                .map(|&p| (fitted[p] - f64::from(fit.image.measured[p]).ln()).abs())
                .collect();
            Fitted {
                depth: logs.iter().map(|log| log.exp() as f32).collect(),
                trusted,
                covered,
                error: median(errors).map(|e| e as f32),
            }
        })
        .collect();
    done(1.0);
    Some(fitted)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (168, 126);

    /// Looks at a wall at z = 4 from the side, turned towards it. Its lower quarter is
    /// measured; the network's depths are off by a factor and bent.
    fn wall(x: f64, angle: f64, factor: f64, bend: f64, measured: bool) -> (Image, Vec<f32>) {
        let (width, height) = SIZE;
        let turn = nalgebra::Rotation3::from_axis_angle(&Vector3::y_axis(), angle).into_inner();
        let calibration = Matrix3::new(150.0, 0.0, 84.0, 0.0, 150.0, 63.0, 0.0, 0.0, 1.0);
        let pixel_to_ray = turn * calibration.try_inverse().unwrap();
        let mut truth = Vec::new();
        for i in 0..width * height {
            let ray = pixel_to_ray * Vector3::new((i % width) as f64, (i / width) as f64, 1.0);
            truth.push((4.0 / ray.z) as f32);
        }
        let estimated = (truth.iter().enumerate())
            .map(|(i, &d)| {
                let (x, y) = ((i % width) as f64 / 168.0, (i / width) as f64 / 126.0);
                (f64::from(d) * factor * (bend * (y * y + 0.5 * x * y)).exp()) as f32
            })
            .collect();
        let keep = |i: usize| measured && i / width > height * 3 / 4;
        let image = Image {
            width,
            height,
            estimated,
            measured: (truth.iter().enumerate())
                .map(|(i, &d)| if keep(i) { d } else { 0.0 })
                .collect(),
            pixel_to_ray,
            to_pixel: calibration * turn.transpose(),
            center: Vector3::new(x, 0.0, 0.0),
        };
        (image, truth)
    }

    #[test]
    fn bent_depths_are_fitted() {
        // The last has nothing measured and is sized by the others.
        let (images, truths): (Vec<_>, Vec<_>) = [
            wall(-1.2, 0.3, 0.50, 0.05, true),
            wall(-0.4, 0.1, 0.52, -0.04, true),
            wall(0.4, -0.1, 0.49, 0.03, true),
            wall(1.2, -0.3, 0.51, -0.05, true),
            wall(0.0, 0.0, 0.50, 0.04, false),
        ]
        .into_iter()
        .unzip();
        let fitted = fit(&images, 2, 0.01, |_| {}).unwrap();
        for (i, (fitted, truth)) in fitted.iter().zip(&truths).enumerate() {
            let trusted = fitted.trusted.iter().filter(|&&t| t).count();
            assert!(trusted * 10 > truth.len() * 7, "{i}: {trusted}");
            let mut errors: Vec<f32> = (0..truth.len())
                .filter(|&p| fitted.trusted[p])
                .map(|p| (fitted.depth[p] / truth[p] - 1.0).abs())
                .collect();
            errors.sort_by(f32::total_cmp);
            let (half, most) = (errors[errors.len() / 2], errors[errors.len() * 95 / 100]);
            assert!(half < 0.004 && most < 0.015, "{i}: {half} {most}");
        }
    }

    #[test]
    fn blurring_keeps_the_sum() {
        let mut map = vec![0.0; 40 * 30];
        map[15 * 40 + 20] = 1.0;
        blur(&mut map, 40, 3);
        assert!((map.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        assert!((map[15 * 40 + 18] - map[15 * 40 + 22]).abs() < 1e-7);
        assert!((map[13 * 40 + 20] - map[17 * 40 + 20]).abs() < 1e-7);
    }

    #[test]
    fn what_others_measured_is_covered() {
        let images = [-0.4, 0.0, 0.4].map(|x| wall(x, -x / 4.0, 0.5, 0.0, x != 0.0).0);
        let fitted = fit(&images, 1, 0.01, |_| {}).unwrap();
        let at = |x: usize, y: usize| fitted[1].covered[y * SIZE.0 + x];
        assert!(at(84, 110) && !at(84, 60));
    }

    #[test]
    fn nothing_measured_is_not_fitted() {
        let images = [
            wall(-0.4, 0.1, 0.5, 0.0, false).0,
            wall(0.4, -0.1, 0.5, 0.0, false).0,
        ];
        assert!(fit(&images, 1, 0.01, |_| {}).is_none());
    }

    #[test]
    fn edges_and_the_sky_are_not_trusted() {
        let mut images: Vec<_> = [-0.4, 0.0, 0.4]
            .map(|x| wall(x, -x / 4.0, 0.5, 0.0, true).0)
            .into();
        let sky = 40 * SIZE.0 + 80;
        images[1].estimated[sky] = f32::INFINITY;
        let fitted = fit(&images, 1, 0.01, |_| {}).unwrap();
        assert!(!fitted[1].trusted[sky] && !fitted[1].trusted[sky + 1]);
        assert!(fitted[1].trusted[sky + 5]);
    }
}
