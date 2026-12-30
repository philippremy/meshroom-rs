//! Finds charts by their patches: dark or bright quadrilaterals in groups, whose colors are
//! compared with those of the chart to know which way up it is.
//!
//! After OpenCV's `mcc` module, by P. D. Marrero Fernández and others ("Fast and Robust Multiple
//! ColorChecker Detection using Deep Convolutional Neural Networks", 2018), without the network.

use av_numeric::hull_area;
use nalgebra::{Matrix3, Vector2, Vector3};
use rayon::prelude::*;

use super::chart::ChartKind;
use super::contours::{Region, area, find_contours, is_convex, simplify};
use super::geometry::{apply, between, fit};
use super::prepare::{Prepared, dark, prepare};
use av_image::to_linear_f64;

type Point = Vector2<f64>;
type Quad = [Point; 4];

/// The sides of the squares whose mean decides what is dark.
const SIDES: std::ops::RangeInclusive<usize> = 23..=153;
const SIDE_STEP: usize = 16;
/// In pixels.
const LEAST_AREA: f64 = 100.0;
/// The part of its convex hull that a patch fills, at least.
const LEAST_SOLIDITY: f64 = 0.9;
/// How far a patch's outline may be from a quadrilateral, as a part of its length.
const TOLERANCE: f64 = 0.05;
/// The square of the length of a patch's side, at least.
const LEAST_SIDE: f64 = 100.0;
/// Patches whose corners are closer are the same, and so are charts, as squared means.
const SAME_PATCH: f64 = 100.0;
const SAME_CHART: f64 = 10000.0;
/// How far the next patch may be, in diagonals.
const REACH: f64 = 1.25;
const LEAST_PATCHES: usize = 4;
/// How different the colors may be.
const MOST_ERROR: f64 = 0.1;

/// A chart in an image.
#[derive(Clone, Debug)]
pub(super) struct Found {
    /// Its corners, the one at the first patch first, in the order of `ChartKind::corners`.
    pub corners: Quad,
    pub error: f64,
}

/// The charts in an image in sRGB, the clearest first.
pub(super) fn search(pixels: &[[f32; 4]], size: (usize, usize), kind: ChartKind) -> Vec<Found> {
    if size.0 < 5 || size.1 < 5 {
        return Vec::new();
    }
    let image = prepare(pixels, size);
    let sides: Vec<usize> = SIDES.step_by(SIDE_STEP).collect();
    let found: Vec<Found> = (sides.par_iter())
        .flat_map_iter(|&side| {
            let patches = patches(&image, side);
            let found: Vec<Found> = (groups(&patches).iter())
                .filter(|group| group.len() >= LEAST_PATCHES)
                .filter_map(|group| recognize(&image, group, kind))
                .map(|corners| Found {
                    corners,
                    error: error(&image, kind, &corners),
                })
                .filter(|found| found.error <= MOST_ERROR)
                .collect();
            found
        })
        .map(|found| Found {
            corners: found.corners.map(|c| c / image.scale),
            ..found
        })
        .collect();
    let mut found = distinct(found, SAME_CHART, |f| &f.corners, |a, b| a.error < b.error);
    found.sort_by(|a, b| a.error.total_cmp(&b.error));
    found
}

/// Without those that have corners close to those of a better one.
fn distinct<T>(
    all: Vec<T>,
    limit: f64,
    corners: impl Fn(&T) -> &Quad,
    better: impl Fn(&T, &T) -> bool,
) -> Vec<T> {
    let mut kept = vec![true; all.len()];
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate().skip(i + 1) {
            let pairs = corners(a).iter().zip(corners(b));
            let distance: f64 = pairs
                .map(|(a, b)| (a - b).map(f64::round_ties_even).norm_squared())
                .sum();
            if distance / 4.0 < limit {
                kept[if better(a, b) { j } else { i }] = false;
            }
        }
    }
    (all.into_iter().zip(kept))
        .filter_map(|(one, kept)| kept.then_some(one))
        .collect()
}

/// Something with four corners.
#[derive(Clone, Debug)]
struct Patch {
    corners: Quad,
    center: Point,
    area: f64,
    diagonal: f64,
    perimeter: f64,
}

impl Patch {
    fn new(corners: Quad) -> Self {
        let corners = turned(corners, true);
        let sides = (0..4).map(|k| (corners[(k + 1) % 4] - corners[k]).norm());
        Self {
            corners,
            center: corners.iter().sum::<Point>() / 4.0,
            area: area(&corners),
            diagonal: ((corners[2] - corners[0]).norm()).max((corners[3] - corners[1]).norm()),
            perimeter: sides.sum(),
        }
    }
}

/// The corners in the order of `ChartKind::corners`, clockwise on the screen, or against it.
fn turned(mut corners: Quad, clockwise: bool) -> Quad {
    let (a, b) = (corners[1] - corners[0], corners[2] - corners[0]);
    let turn = a.x * b.y - a.y * b.x;
    if if clockwise { turn < 0.0 } else { turn > 0.0 } {
        corners.swap(1, 3);
    }
    corners
}

fn patches(image: &Prepared, side: usize) -> Vec<Patch> {
    let mask = dark(&image.gray, image.width, side);
    let patches = find_contours(&mask, (image.width, image.height), |outline| {
        if outline.len() <= 4 {
            return None;
        }
        let outline: Vec<Point> = (outline.iter())
            .map(|&[x, y]| Vector2::new(f64::from(x), f64::from(y)))
            .collect();
        let size = area(&outline);
        if size < LEAST_AREA || size / hull_area(&outline) < LEAST_SOLIDITY {
            return None;
        }
        let corners = simplify(&outline, outline.len() as f64 * TOLERANCE);
        let corners = Quad::try_from(corners).ok()?;
        let long = |k: usize| (corners[(k + 1) % 4] - corners[k]).norm_squared() >= LEAST_SIDE;
        (is_convex(&corners) && (0..4).all(long)).then(|| Patch::new(corners))
    });
    distinct(
        patches,
        SAME_PATCH,
        |p| &p.corners,
        |a, b| a.perimeter > b.perimeter,
    )
}

/// Puts patches together that are close to each other and of about the same size, or in the
/// ratio of the two kinds of patches of some charts.
fn groups(patches: &[Patch]) -> Vec<Vec<&Patch>> {
    let alike = |a: f64, b: f64| {
        let (small, large) = (a.min(b), a.max(b));
        let off = |ratio: f64| (large - ratio * small).abs() / (large + ratio * small);
        off(1.0).min(off(24.0 / 11.0)) < 0.1
    };
    let mut group: Vec<usize> = (0..patches.len()).collect();
    for (i, a) in patches.iter().enumerate() {
        for (j, b) in patches.iter().enumerate().skip(i + 1) {
            let place = |p: &Patch| p.center.map(f64::round_ties_even);
            let distance = (place(a) - place(b)).norm();
            if distance > 0.0 && distance < REACH * a.diagonal && alike(a.area, b.area) {
                let (from, to) = (group[j], group[i]);
                group
                    .iter_mut()
                    .filter(|g| **g == from)
                    .for_each(|g| *g = to);
            }
        }
    }
    let mut out: Vec<Vec<&Patch>> = vec![Vec::new(); patches.len()];
    for (patch, group) in patches.iter().zip(group) {
        out[group].push(patch);
    }
    out.retain(|group| !group.is_empty());
    out
}

/// The quadrilateral around a group, from the lines through the patches' sides.
fn around(group: &[&Patch]) -> Option<Quad> {
    let corners = || group.iter().flat_map(|p| p.corners);
    let mean = corners().sum::<Point>() / (4 * group.len()) as f64;
    let line = |a: Point, b: Point| (a - mean).push(1.0).cross(&(b - mean).push(1.0));
    // A line, and how many of the corners are on its outer side or on it: few for those around
    // the group. OpenCV looks only at a quarter of the corners, and leaves it to the rounding
    // whether one on the line counts.
    let points: Vec<Point> = corners().map(|c| c - mean).collect();
    let mut lines: Vec<(usize, Vector3<f64>)> = (group.iter())
        .flat_map(|p| (0..4).map(|k| line(p.corners[k], p.corners[(k + 1) % 4])))
        .map(|l| {
            let below = points
                .iter()
                .filter(|p| p.dot(&l.xy()) + l.z <= 1e-6 * l.z.abs());
            (below.count(), l)
        })
        .collect();
    // Among equals the order counts: this is what a selection sort leaves.
    for i in 0..lines.len() {
        let least = (i..lines.len()).min_by_key(|&k| lines[k].0).unwrap_or(i);
        lines.swap(i, least);
    }

    let mut sides: Vec<Vector3<f64>> = Vec::new();
    for (i, &(count, line)) in lines.iter().enumerate() {
        let angle = |side: &Vector3<f64>| {
            let (a, b) = (side.xy(), line.xy());
            (a.dot(&b) / (a.norm() * b.norm())).min(1.0).acos()
        };
        match sides.iter().position(|side| angle(side) < 0.5) {
            None => sides.push(line),
            Some(j) => {
                if sides[j].z.abs() < line.z.abs() && count.abs_diff(lines[j].0) < 2 {
                    sides[j] = line;
                }
            }
        }
        if sides.len() == 4 && lines[i].0.abs_diff(lines[3].0) > 2 {
            break;
        }
    }
    let mut sides: Vec<(f64, Vector3<f64>)> = (sides.iter().take(4))
        .map(|l| ((l.y / l.z).atan2(l.x / l.z), *l))
        .collect();
    if sides.len() < 4 {
        return None;
    }
    sides.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out = [Point::zeros(); 4];
    for (k, out) in out.iter_mut().enumerate() {
        let corner = sides[k].1.cross(&sides[(k + 1) % 4].1);
        if corner.z.abs() <= 1e-6 {
            return None;
        }
        *out = corner.xy() / corner.z + mean;
    }
    out.iter().flatten().all(|v| v.is_finite()).then_some(out)
}

/// The means of values that are apart by no more than `tolerance`, and one more in the largest
/// gap if that is wide enough for one that was not found.
fn grid(mut values: Vec<f64>, tolerance: f64) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = (values.chunk_by(|a, b| b - a <= tolerance))
        .map(|run| run.iter().sum::<f64>() / run.len() as f64)
        .collect();
    let gap = |k: usize| out[k + 1] - out[k];
    let widest = (1..out.len())
        .map(|k| k - 1)
        .reduce(|a, b| if gap(b) > gap(a) { b } else { a });
    if let Some(k) = widest.filter(|&k| gap(k) > 4.0 * tolerance) {
        out.insert(k + 1, (out[k] + out[k + 1]) / 2.0);
    }
    out
}

/// Rows of something that can be turned.
#[derive(Clone)]
struct Table<T> {
    columns: usize,
    values: Vec<T>,
}

impl<T: Copy> Table<T> {
    fn rows(&self) -> usize {
        self.values.len() / self.columns
    }

    fn at(&self, row: usize, column: usize) -> T {
        self.values[row * self.columns + column]
    }

    /// Mirrored for the later half of the 8 ways, then turned right as often as is left.
    fn oriented(mut self, way: usize) -> Self {
        if way >= 4 {
            self.values
                .chunks_exact_mut(self.columns)
                .for_each(<[T]>::reverse);
        }
        for _ in 0..way % 4 {
            let (rows, columns) = (self.columns, self.rows());
            let values =
                (0..rows * columns).map(|k| self.at(columns - 1 - k % columns, k / columns));
            self = Self {
                values: values.collect(),
                columns,
            };
        }
        self
    }
}

/// CIE L*a*b* of a color in sRGB, for the illuminant D65.
fn lab(rgb: [u8; 3]) -> Vector3<f64> {
    let [r, g, b] = rgb.map(|v| to_linear_f64(f64::from(v) / 255.0));
    let f = |v: f64| {
        if v > 0.008856 {
            v.cbrt()
        } else {
            7.787 * v + 16.0 / 116.0
        }
    };
    let x = f((0.412453 * r + 0.357580 * g + 0.180423 * b) / 0.950456);
    let y = f(0.212671 * r + 0.715160 * g + 0.072169 * b);
    let z = f((0.019334 * r + 0.119193 * g + 0.950227 * b) / 1.088754);
    Vector3::new(116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
}

/// Compares the colors where a group has or should have patches with every part of the chart of
/// the same size, turned any way. Returns the corners of the whole chart for the best one.
fn recognize(image: &Prepared, group: &[&Patch], kind: ChartKind) -> Option<Quad> {
    let corners = turned(around(group)?, true);
    // Seen from the front, 100 wide.
    let ratio = (corners[3] - corners[0]).norm() / (corners[1] - corners[0]).norm();
    let high = (100.0 * ratio + 0.5).floor();
    let front = [(0.0, 0.0), (100.0, 0.0), (100.0, high), (0.0, high)];
    let to_front = between(&corners, &front.map(|(x, y)| Vector2::new(x, y)))?;
    let from_front = to_front.try_inverse()?;

    let mut size = Point::zeros();
    for patch in group {
        let c = patch.corners.map(|c| apply(&to_front, c));
        size += Vector2::new((c[1] - c[0]).norm(), (c[3] - c[0]).norm());
    }
    let size = size / group.len() as f64;
    let centers = || group.iter().map(|p| apply(&to_front, p.center));
    if !centers().all(|c| c.iter().all(|v| v.is_finite())) {
        return None;
    }
    let across = grid(centers().map(|c| c.x).collect(), size.x / 2.0);
    let down = grid(centers().map(|c| c.y).collect(), size.y / 2.0);
    if across.len() < 2 || down.len() < 2 {
        return None;
    }
    let places: Vec<Point> = (down.iter())
        .flat_map(|&y| across.iter().map(move |&x| Vector2::new(x, y)))
        .collect();
    let colors: Vec<Vector3<f64>> = (places.iter())
        .map(|&place| {
            let at = apply(&from_front, place);
            let inside = at.x > -1.0
                && at.y > -1.0
                && at.x < image.width as f64
                && at.y < image.height as f64;
            // Towards 0, as OpenCV does.
            lab(if inside {
                image.colors[at.y as usize * image.width + at.x as usize]
            } else {
                [0; 3]
            })
        })
        .collect();

    let chart = Table {
        columns: kind.columns(),
        values: (kind.patches().iter())
            .map(|p| Vector3::from(p.lab))
            .collect(),
    };
    let (rows, columns) = (down.len(), across.len());
    let mut best: Option<(f64, usize, [usize; 2])> = None;
    for way in 0..8 {
        let chart = chart.clone().oriented(way);
        for top in 0..(chart.rows() + 1).saturating_sub(rows) {
            for left in 0..(chart.columns + 1).saturating_sub(columns) {
                let distances = (colors.iter().enumerate()).map(|(k, color)| {
                    (chart.at(top + k / columns, left + k % columns) - color).norm()
                });
                let distance = distances.sum();
                if best.is_none_or(|(least, ..)| distance < least) {
                    best = Some((distance, way, [top, left]));
                }
            }
        }
    }
    let (_, way, [top, left]) = best?;
    let centers = Table {
        columns: kind.columns(),
        values: kind.cells().iter().map(|c| c.center).collect(),
    }
    .oriented(way);
    let model: Vec<Point> = (0..places.len())
        .map(|k| centers.at(top + k / columns, left + k % columns))
        .collect();
    let to_places: Matrix3<f64> = fit(&model, &places)?;
    let corners = (kind.corners()).map(|c| apply(&from_front, apply(&to_places, c)));
    let finite = corners.iter().flatten().all(|v| v.is_finite());
    finite.then(|| turned(corners, way < 4))
}

/// How much the colors in the patches differ from the chart's and within each.
fn error(image: &Prepared, kind: ChartKind, corners: &Quad) -> f64 {
    let Some(to_image) = between(&kind.corners(), corners) else {
        return f64::INFINITY;
    };
    let cells = kind.cells();
    let sum: f64 = (cells.iter().zip(kind.patches()))
        .map(|(cell, patch)| {
            let quad = cell.corners(1.0).map(|c| apply(&to_image, c));
            let center = quad.iter().sum::<Point>() / 4.0;
            let outline: Vec<[i64; 2]> = simplify(&quad.map(|c| (c - center) * 0.75 + center), 1.0)
                .iter()
                .map(|c| [c.x.round_ties_even() as i64, c.y.round_ties_even() as i64])
                .collect();
            let Some(region) = Region::convex(&outline, (image.width, image.height)) else {
                return 0.5;
            };
            let (mut count, mut sum, mut squares) = (0.0, Vector3::zeros(), Vector3::zeros());
            for (x, y) in region.pixels() {
                let color = image.colors[y * image.width + x];
                let color = Vector3::from(color).map(|v| f64::from(v) / 255.0);
                count += 1.0;
                sum += color;
                squares += color.component_mul(&color);
            }
            let mean: Vector3<f64> = sum / count;
            let variance = squares / count - mean.component_mul(&mean);
            let ideal = Vector3::from(patch.rgb) / 255.0;
            let cosine = mean.dot(&ideal) / (mean.norm() * ideal.norm() + f64::from(f32::EPSILON));
            (1.0 - cosine) / 2.0 + variance.sum()
        })
        .sum();
    sum / cells.len() as f64
}
