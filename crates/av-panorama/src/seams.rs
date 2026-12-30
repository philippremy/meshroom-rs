//! Which image each pixel of the panorama is taken from. Ports upstream's `seams` and
//! `graphcut`.
//!
//! At first it is the image whose middle is nearest. Then the borders between images move to
//! where the images look alike, at coarse scales first: each image in turn takes over the
//! pixels that make the borders better, which is a minimum cut.

use av_robust::MaxFlow;
use av_system::progress::Progress;
use rayon::prelude::*;

use crate::feather::feather;
use crate::raster::{Raster, Region, Rgb};

/// The label of pixels that no image shows. The others are numbers of images.
pub const NOBODY: u32 = u32::MAX;

/// How often the images are gone through at each scale, at most.
const ROUNDS: usize = 10;
/// Colours farther apart than this are as bad as those.
const WORST: f32 = 2.0;

/// The labels by which image has the greatest weight.
pub struct Strongest {
    weights: Raster<f32>,
    labels: Raster<u32>,
}

impl Strongest {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            weights: Raster::filled(width, height, 0.0),
            labels: Raster::filled(width, height, NOBODY),
        }
    }

    /// Adds an image, whose first pixel is at a place in the panorama.
    pub fn add(
        &mut self,
        label: u32,
        (left, top): (usize, usize),
        weights: &Raster<f32>,
        mask: &Raster<bool>,
    ) {
        let width = self.labels.width;
        for y in 0..weights.height.min(self.labels.height.saturating_sub(top)) {
            for x in 0..weights.width.min(mask.width) {
                let to = (y + top) * width + (x + left) % width;
                let weight = weights.at(x, y);
                if y < mask.height && mask.at(x, y) && weight > self.weights.values[to] {
                    self.weights.values[to] = weight;
                    self.labels.values[to] = label;
                }
            }
        }
    }

    pub fn into_labels(self) -> Raster<u32> {
        self.labels
    }
}

/// An image, at one scale.
struct Piece {
    region: Region,
    colors: Raster<Rgb>,
    mask: Raster<bool>,
}

/// The panorama at one scale.
struct Level {
    width: i64,
    height: i64,
    pieces: Vec<Piece>,
}

/// Finds better labels.
pub struct GraphCut {
    labels: Raster<u32>,
    levels: Vec<Level>,
}

impl GraphCut {
    /// Starts with labels that number the images in the order they will be added.
    pub fn new(labels: Raster<u32>, levels: usize) -> Self {
        let (mut width, mut height) = (labels.width as i64, labels.height as i64);
        let levels = (0..levels.max(1))
            .map(|_| {
                let level = Level {
                    width,
                    height,
                    pieces: Vec::new(),
                };
                (width, height) = ((width + 1) / 2, (height + 1) / 2);
                level
            })
            .collect();
        Self { labels, levels }
    }

    pub fn add(&mut self, (left, top): (i64, i64), colors: &Raster<Rgb>, mask: &Raster<bool>) {
        let region = Region {
            left,
            top,
            width: colors.width as i64,
            height: colors.height as i64,
        };
        // With borders at whole pixels of every scale.
        let step = 1 << (self.levels.len() - 1);
        let mut region_wide = region.widened(step, 2);
        let wide = |x: usize, y: usize| {
            let x = x as i64 + region_wide.left - left;
            let y = y as i64 + region_wide.top - top;
            let inside = x >= 0 && x < region.width && y >= 0 && y < region.height;
            inside.then_some((x as usize, y as usize))
        };
        let (width, height) = (region_wide.width as usize, region_wide.height as usize);
        let mut mask = Raster::from_fn(width, height, |x, y| {
            wide(x, y).is_some_and(|(x, y)| mask.at(x, y))
        });
        let colors = Raster::from_fn(width, height, |x, y| {
            wide(x, y).map_or([0.0; 3], |(x, y)| colors.at(x, y))
        });
        let mut colors = feather(&colors, &mask);
        let count = self.levels.len();
        for (k, level) in self.levels.iter_mut().enumerate() {
            let next = (k + 1 < count).then(|| {
                let (width, height) = (colors.width.div_ceil(2), colors.height.div_ceil(2));
                (
                    colors.smoothed().halved(width, height),
                    mask.halved(width, height),
                )
            });
            level.pieces.push(Piece {
                region: region_wide,
                colors,
                mask,
            });
            let Some(next) = next else { break };
            (colors, mask) = next;
            region_wide = Region {
                left: region_wide.left / 2,
                top: region_wide.top / 2,
                width: colors.width as i64,
                height: colors.height as i64,
            };
        }
    }

    pub fn run(self, progress: &Progress) -> Raster<u32> {
        // The work at a scale grows with its pixels.
        let pixels = |level: &Level| (level.width * level.height) as u64;
        progress
            .start()
            .set_total(self.levels.iter().map(pixels).sum());
        let mut done = 0;
        let top = self.levels.len() - 1;
        let size = |level: &Level| (level.width as usize, level.height as usize);
        let (width, height) = size(&self.levels[top]);
        let mut labels = Raster::from_fn(width, height, |x, y| self.labels.at(x << top, y << top));
        for (k, level) in self.levels.iter().enumerate().rev() {
            tracing::info!("seams at scale 1/{}", 1usize << k);
            // Anywhere at first, then near to where they are.
            let share = if k == top { 1.0 } else { 0.2 };
            let (w, h) = (share * level.width as f64, share * level.height as f64);
            let at_scale = |share: f64| {
                progress.set(done + (pixels(level) as f64 * share) as u64);
            };
            level.improve(&mut labels, w.hypot(h).floor() as f32, at_scale);
            done += pixels(level);
            progress.set(done);
            if k > 0 {
                let (width, height) = size(&self.levels[k - 1]);
                labels = Raster::from_fn(width, height, |x, y| labels.at(x / 2, y / 2));
            }
        }
        labels
    }
}

/// The part of the panorama around an image, while its borders are moved.
struct Around<'a> {
    level: &'a Level,
    region: Region,
    /// The pixels that are too far from the image's borders to be changed or looked at.
    far: Raster<bool>,
}

impl Level {
    /// The colour an image has at a place in the panorama, if it shows it.
    fn color(&self, label: u32, x: i64, y: i64) -> Option<Rgb> {
        let piece = self.pieces.get(label as usize)?;
        let row = y - piece.region.top;
        if row < 0 || row >= piece.region.height {
            return None;
        }
        [0, self.width, -self.width].into_iter().find_map(|round| {
            let column = x + round - piece.region.left;
            let inside = column >= 0 && column < piece.region.width;
            (inside && piece.mask.at(column as usize, row as usize))
                .then(|| piece.colors.at(column as usize, row as usize))
        })
    }

    /// Tells `report` how much of the rounds is done.
    fn improve(&self, labels: &mut Raster<u32>, reach: f32, report: impl Fn(f64)) {
        let mut costs = vec![f64::MAX; self.pieces.len()];
        let steps = (ROUNDS * costs.len()) as f64;
        for round in 0..ROUNDS {
            let mut changed = false;
            let before = round * costs.len();
            for (label, last) in costs.iter_mut().enumerate() {
                report((before + label) as f64 / steps);
                let cost = self.expand(label as u32, labels, reach);
                changed |= cost != *last;
                *last = cost;
            }
            if !changed {
                break;
            }
        }
    }

    /// Lets an image take pixels over, and returns what its surroundings then cost.
    fn expand(&self, label: u32, labels: &mut Raster<u32>, reach: f32) -> f64 {
        let piece = &self.pieces[label as usize].region;
        let region = Region {
            left: piece.left - 3,
            top: piece.top - 3,
            width: piece.width + 6,
            height: piece.height + 6,
        };
        let region = region.common(&Region {
            left: 0,
            top: 0,
            width: i64::MAX / 2,
            height: self.height,
        });
        if region.is_empty() {
            return 0.0;
        }
        let round = labels.width;
        let column = |x: usize| (region.left as usize + x) % round;
        let top = region.top as usize;
        let (width, height) = (region.width as usize, region.height as usize);
        let mut local = Raster::from_fn(width, height, |x, y| labels.at(column(x), top + y));
        let mut put = |local: &Raster<u32>| {
            for y in 0..height {
                for x in 0..width.min(round) {
                    labels.values[(top + y) * round + column(x)] = local.at(x, y);
                }
            }
        };
        self.repair(&mut local, &region);
        put(&local);

        let distances = distances(&borders(&local, label));
        let around = Around {
            level: self,
            region,
            far: Raster::from_fn(width, height, |x, y| distances.at(x, y) > reach + 1.0),
        };
        let before = around.cost(&local);
        let mut moved = local;
        if !around.cut(label, &mut moved, &distances, reach) {
            return before;
        }
        let after = around.cost(&moved);
        if after < before {
            put(&moved);
            after
        } else {
            before
        }
    }

    /// Labels that come from a coarser scale can be of images that do not show the pixel.
    /// These get one from beside them.
    fn repair(&self, labels: &mut Raster<u32>, region: &Region) {
        let shows = |label: u32, x: usize, y: usize| {
            self.color(label, region.left + x as i64, region.top + y as i64)
                .is_some()
        };
        for y in 0..labels.height {
            for x in 0..labels.width {
                let label = labels.at(x, y);
                if label == NOBODY || shows(label, x, y) {
                    continue;
                }
                let mut better = NOBODY;
                for ny in y.saturating_sub(1)..(y + 2).min(labels.height) {
                    for nx in x.saturating_sub(1)..(x + 2).min(labels.width) {
                        let other = labels.at(nx, ny);
                        if other != label
                            && other != NOBODY
                            && shows(other, nx, ny)
                            && shows(other, x, y)
                        {
                            better = other;
                        }
                    }
                }
                labels.values[y * labels.width + x] = better;
            }
        }
    }
}

impl Around<'_> {
    fn color(&self, label: u32, x: usize, y: usize) -> Option<Rgb> {
        if self.far.at(x, y) {
            return None;
        }
        let (x, y) = (x as i64 + self.region.left, y as i64 + self.region.top);
        self.level.color(label, x, y)
    }

    /// How much the images on both sides of the borders differ there.
    fn cost(&self, labels: &Raster<u32>) -> f64 {
        let apart = |a: Rgb, b: Rgb| f64::from(apart(a, b).min(WORST));
        let rows: Vec<f64> = (0..labels.height - 1)
            .into_par_iter()
            .map(|y| {
                let mut cost = 0.0;
                for x in 0..labels.width - 1 {
                    let here = labels.at(x, y);
                    let (right, below) = (labels.at(x + 1, y), labels.at(x, y + 1));
                    if here == right && here == below || [here, right, below].contains(&NOBODY) {
                        continue;
                    }
                    let (Some(own), Some(at_right), Some(at_below)) = (
                        self.color(here, x, y),
                        self.color(right, x + 1, y),
                        self.color(below, x, y + 1),
                    ) else {
                        continue;
                    };
                    cost += apart(own, self.color(right, x, y).unwrap_or(own))
                        + apart(own, self.color(below, x, y).unwrap_or(own))
                        + apart(self.color(here, x + 1, y).unwrap_or(at_right), at_right)
                        + apart(self.color(here, x, y + 1).unwrap_or(at_below), at_below);
                }
                cost
            })
            .collect();
        rows.into_iter().sum()
    }

    /// Finds the best border for an image. Returns whether there was a choice.
    ///
    /// The nodes are the pixels that can have the image's label or keep their own. Those that
    /// can only have one of the two are the source and the sink.
    fn cut(
        &self,
        label: u32,
        labels: &mut Raster<u32>,
        distances: &Raster<f32>,
        reach: f32,
    ) -> bool {
        #[derive(Clone, Copy, Default, PartialEq)]
        enum Choice {
            #[default]
            None,
            Image,
            Other,
            /// Either, and how much they differ.
            Both(f32),
        }
        let (width, height) = (labels.width, labels.height);
        let choices = Raster::from_fn(width, height, |x, y| {
            let current = labels.at(x, y);
            let own = self.color(label, x, y);
            let other = if current == label {
                None
            } else {
                self.color(current, x, y)
            };
            match (own, other) {
                (Some(own), Some(other)) if distances.at(x, y) <= reach => {
                    Choice::Both(apart(own, other).min(WORST))
                }
                (_, Some(_)) => Choice::Other,
                (Some(_), None) => Choice::Image,
                (None, None) => Choice::None,
            }
        });
        const NONE: u32 = u32::MAX;
        let mut count = 0u32;
        let nodes: Vec<u32> = (choices.values.iter())
            .map(|choice| match choice {
                Choice::Both(_) => {
                    count += 1;
                    count - 1
                }
                _ => NONE,
            })
            .collect();
        if count == 0 {
            return false;
        }

        let mut flow = MaxFlow::new(count as usize);
        let mut fixed = vec![(0.0f32, 0.0f32); count as usize];
        let mut link = |a: usize, b: usize| {
            let difference = |choice| match choice {
                Choice::Both(d) => d,
                _ => 0.0,
            };
            let (ca, cb) = (choices.values[a], choices.values[b]);
            let weight = (difference(ca) + difference(cb)) * 100.0 + 1.0;
            match (nodes[a], nodes[b]) {
                (NONE, NONE) => {}
                (NONE, node) | (node, NONE) => {
                    let ends = &mut fixed[node as usize];
                    match if nodes[a] == NONE { ca } else { cb } {
                        Choice::Image => ends.0 += weight,
                        Choice::Other => ends.1 += weight,
                        _ => {}
                    }
                }
                (a, b) => flow.add_edge(a as usize, b as usize, weight, weight),
            }
        };
        for y in 0..height {
            for x in 0..width {
                let at = y * width + x;
                if y + 1 < height {
                    link(at, at + width);
                }
                if x + 1 < width {
                    link(at, at + 1);
                }
            }
        }
        for (node, (source, sink)) in fixed.into_iter().enumerate() {
            flow.add_node(node, source, sink);
        }
        flow.compute();
        for ((current, choice), &node) in labels.values.iter_mut().zip(&choices.values).zip(&nodes)
        {
            let takes = match choice {
                Choice::Image => true,
                Choice::Both(_) => flow.is_source_side(node as usize),
                _ => false,
            };
            if takes {
                *current = label;
            }
        }
        true
    }
}

fn apart(a: Rgb, b: Rgb) -> f32 {
    let square = |k: usize| (a[k] - b[k]) * (a[k] - b[k]);
    (square(0) + square(1) + square(2)).sqrt()
}

/// The pixels with one beside them on the other side of the border of a label.
fn borders(labels: &Raster<u32>, label: u32) -> Raster<bool> {
    let (width, height) = (labels.width, labels.height);
    Raster::from_fn(width, height, |x, y| {
        // As upstream, not in the first and last column.
        if x == 0 || x + 1 >= width {
            return false;
        }
        let own = labels.at(x, y) == label;
        (y.saturating_sub(1)..(y + 2).min(height))
            .any(|y| (x - 1..x + 2).any(|x| (labels.at(x, y) == label) != own))
    })
}

/// How far each pixel is from the nearest that is set, after Meijster, Roerdink and
/// Hesselink.
pub fn distances(set: &Raster<bool>) -> Raster<f32> {
    let (width, height) = (set.width, set.height);
    let none = (width + height) as i64;
    // Along the columns.
    let mut down = Raster::filled(width, height, none);
    for y in 0..height {
        for x in 0..width {
            down.values[y * width + x] = if set.at(x, y) {
                0
            } else if y > 0 {
                1 + down.at(x, y - 1)
            } else {
                none
            };
        }
    }
    for y in (0..height.saturating_sub(1)).rev() {
        for x in 0..width {
            let below = down.at(x, y + 1) + 1;
            let here = &mut down.values[y * width + x];
            *here = (*here).min(below);
        }
    }
    // Then the lowest of the parabolas along each row.
    let mut all = Raster::filled(width, height, 0.0f32);
    all.rows_mut().enumerate().for_each(|(y, out)| {
        let g = down.row(y);
        let f = |x: i64, i: usize| (x - i as i64).pow(2) + g[i].pow(2);
        // Where each starts, and which it is.
        let mut lowest: Vec<(i64, usize)> = vec![(0, 0)];
        for u in 1..width {
            while lowest.last().is_some_and(|&(t, s)| f(t, s) > f(t, u)) {
                lowest.pop();
            }
            let Some(&(_, s)) = lowest.last() else {
                lowest.push((0, u));
                continue;
            };
            let (i, j) = (s as i64, u as i64);
            let start = 1 + (j * j - i * i + g[u].pow(2) - g[s].pow(2)).div_euclid(2 * (j - i));
            if start < width as i64 {
                lowest.push((start, u));
            }
        }
        for (x, out) in out.iter_mut().enumerate().rev() {
            while lowest.len() > 1 && lowest.last().is_some_and(|l| l.0 > x as i64) {
                lowest.pop();
            }
            let s = lowest.last().map_or(0, |l| l.1);
            *out = (f(x as i64, s) as f32).sqrt();
        }
    });
    all
}

/// How many scales suit images whose smaller side is `side`: the smallest is not smaller than
/// the filter.
pub fn suitable_levels(side: usize) -> usize {
    let scale = (side as f64 / 5.0).log2().floor();
    (scale as i64 - 1).max(1) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_those_to_the_nearest() {
        let set = Raster::from_fn(23, 17, |x, y| (x * 7 + y * 5) % 41 == 3);
        let found = distances(&set);
        for y in 0..17i64 {
            for x in 0..23i64 {
                let nearest = (0..17 * 23)
                    .filter(|&k| set.values[k])
                    .map(|k| (k as i64 % 23 - x).pow(2) + (k as i64 / 23 - y).pow(2))
                    .min()
                    .unwrap();
                assert_eq!(found.at(x as usize, y as usize), (nearest as f32).sqrt());
            }
        }
    }

    /// Two images that go round the panorama, each past the other's borders, and that are
    /// alike only along two columns.
    fn cut(levels: usize) -> Raster<u32> {
        let (width, height) = (128, 48);
        let mut strongest = Strongest::new(width, height);
        let pieces: Vec<(i64, Raster<Rgb>, Raster<bool>)> = [(0i64, 0u32), (64, 1)]
            .into_iter()
            .map(|(left, label)| {
                let colors = Raster::from_fn(88, height, |x, _| {
                    let at = (x + left as usize) % width;
                    let alike = (76..80).contains(&at) || (4..8).contains(&at);
                    if alike { [0.5; 3] } else { [label as f32; 3] }
                });
                let mask = Raster::filled(88, height, true);
                let weights =
                    Raster::from_fn(88, height, |x, _| 1.0 - (x as f32 - 43.5).abs() / 44.0);
                strongest.add(label, (left as usize, 0), &weights, &mask);
                (left, colors, mask)
            })
            .collect();
        let labels = strongest.into_labels();
        assert_eq!((labels.at(74, 9), labels.at(77, 9)), (0, 1));
        let mut graph = GraphCut::new(labels, levels);
        for (left, colors, mask) in &pieces {
            graph.add((*left, 0), colors, mask);
        }
        graph.run(&Progress::new(""))
    }

    #[test]
    fn borders_move_to_where_images_are_alike() {
        for levels in [1, 2] {
            let labels = cut(levels);
            for y in 0..48 {
                let row = labels.row(y);
                let changes: Vec<usize> =
                    (0..128).filter(|&x| row[x] != row[(x + 1) % 128]).collect();
                let [first, second] = changes[..] else {
                    panic!("{levels}: {changes:?}")
                };
                assert!((3..9).contains(&first), "{levels}: {first}");
                assert!((74..81).contains(&second), "{levels}: {second}");
                assert_eq!((row[40], row[100]), (0, 1));
            }
        }
    }
}
