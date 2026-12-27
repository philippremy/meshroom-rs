//! Blending the images of a panorama. Ports upstream's `panoramaMap`, its compositers and
//! `laplacianPyramid`.

use std::collections::BTreeMap;

use rayon::prelude::*;

use crate::feather::feather;
use crate::raster::{Raster, Region, Rgb};

/// Where there is less weight than this there is nothing.
const LEAST: f32 = 1e-6;

/// Where the images are, by their numbers.
pub struct Layout {
    size: (i64, i64),
    regions: BTreeMap<u32, Region>,
    /// The largest scale that images are blended at, as the pixels that one stands for there.
    step: i64,
    border: i64,
}

/// An image, or the same a turn farther on, that is needed for a part of the panorama.
struct Placed {
    id: u32,
    region: Region,
    /// What of it is needed.
    part: Region,
}

impl Layout {
    /// `min_scales` is how often images are made half as large for blending, at least.
    pub fn new(
        (width, height): (usize, usize),
        images: impl IntoIterator<Item = (u32, Region)>,
        method: Method,
        min_scales: u32,
    ) -> Self {
        let width = width as i64;
        let mut scales = min_scales;
        let regions = images
            .into_iter()
            .map(|(id, mut region)| {
                let side = region.width.min(region.height) as f64;
                scales = scales.max((side / 5.0).log2().floor().max(0.0) as u32);
                if region.right() > width && region.width < width {
                    region.left -= width;
                }
                (id, region)
            })
            .collect();
        let blended = method == Method::Multiband;
        Self {
            size: (width, height as i64),
            regions,
            step: if blended { 1 << scales } else { 1 },
            border: if blended { 2 } else { 0 },
        }
    }

    pub fn region(&self, id: u32) -> Option<Region> {
        self.regions.get(&id).copied()
    }

    pub fn whole(&self) -> Region {
        Region {
            left: 0,
            top: 0,
            width: self.size.0,
            height: self.size.1,
        }
    }

    fn placed(&self, reference: &Region) -> Vec<Placed> {
        let near = reference.widened(self.step, self.border);
        let round = self.size.0;
        let mut placed = Vec::new();
        for (&id, region) in &self.regions {
            for turns in [0, -1, 1, -2, 2] {
                let region = region.moved(turns * round);
                let part = region
                    .widened(self.step, self.border)
                    .common(&near)
                    .common(&region);
                if !part.is_empty() {
                    placed.push(Placed { id, region, part });
                }
            }
        }
        placed
    }

    /// Shares the images out among `count` tasks of about the same size.
    pub fn shares(&self, count: usize) -> Vec<Vec<u32>> {
        let mut shares = vec![(0, Vec::new()); count];
        for (&id, region) in &self.regions {
            if let Some((area, share)) = shares.iter_mut().min_by_key(|s| s.0) {
                *area += region.width * region.height;
                share.push(id);
            }
        }
        shares.into_iter().map(|(_, share)| share).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// The last image that shows a pixel.
    Replace,
    /// The mean of those that show it, weighted.
    Alpha,
    /// The one that the labels say, blended over the borders: the coarser, the wider.
    Multiband,
}

/// Where the images come from.
pub trait Images: Sync {
    type Error: Send;
    fn colors(&self, id: u32) -> Result<Raster<Rgb>, Self::Error>;
    fn mask(&self, id: u32) -> Result<Raster<bool>, Self::Error>;
    fn weights(&self, id: u32) -> Result<Raster<f32>, Self::Error>;
}

fn cut<T: Copy + Send + Sync>(image: &Raster<T>, placed: &Placed) -> Raster<T> {
    image.cut(
        (placed.part.left - placed.region.left) as usize,
        (placed.part.top - placed.region.top) as usize,
        placed.part.width as usize,
        placed.part.height as usize,
    )
}

/// What to draw over a composed part, to see how it was made.
#[derive(Clone, Copy, Debug, Default)]
pub struct Overlay {
    /// The borders of the images, in green.
    pub borders: bool,
    /// Those between the images that pixels are taken from, in red.
    pub seams: bool,
}

/// Composes a part of the panorama. `labels` says which image each pixel is taken from, and
/// can be smaller than the panorama.
pub fn compose<I: Images>(
    layout: &Layout,
    reference: &Region,
    method: Method,
    labels: &Raster<u32>,
    images: &I,
    overlay: Overlay,
) -> Result<Raster<[f32; 4]>, I::Error> {
    let placed = layout.placed(reference);
    let mut chosen = None;
    let mut composed = if method == Method::Multiband {
        let found = Chosen::new(layout, reference, labels, &placed, images)?;
        let composed = blend(layout, reference, &found, &placed, images)?;
        chosen = Some(found);
        composed
    } else {
        lay(reference, method == Method::Alpha, &placed, images)?
    };
    if overlay.borders {
        for placed in &placed {
            let mask = cut(&images.mask(placed.id)?, placed);
            let part = &placed.part;
            draw(&mut composed, reference, [0.0, 1.0, 0.0, 1.0], |x, y| {
                let shows = |x: i64, y: i64| {
                    let (x, y) = (x - part.left, y - part.top);
                    let inside = x >= 0 && y >= 0 && x < part.width && y < part.height;
                    inside && mask.at(x as usize, y as usize)
                };
                shows(x, y) && (y - 1..y + 2).any(|y| (x - 1..x + 2).any(|x| !shows(x, y)))
            });
        }
    }
    if let Some(chosen) = chosen.filter(|_| overlay.seams) {
        draw(&mut composed, reference, [1.0, 0.0, 0.0, 1.0], |x, y| {
            let label = chosen.at(x, y);
            (y - 1..y + 2).any(|y| (x - 1..x + 2).any(|x| chosen.at(x, y) != label))
        });
    }
    Ok(composed)
}

fn draw(
    image: &mut Raster<[f32; 4]>,
    region: &Region,
    color: [f32; 4],
    at: impl Fn(i64, i64) -> bool + Sync,
) {
    image.rows_mut().enumerate().for_each(|(y, row)| {
        for (x, pixel) in row.iter_mut().enumerate() {
            if at(x as i64 + region.left, y as i64 + region.top) {
                *pixel = color;
            }
        }
    });
}

/// One image over the other, or their mean.
fn lay<I: Images>(
    reference: &Region,
    mean: bool,
    placed: &[Placed],
    images: &I,
) -> Result<Raster<[f32; 4]>, I::Error> {
    let (width, height) = (reference.width as usize, reference.height as usize);
    let mut sum = Raster::filled(width, height, [0.0f32; 4]);
    for placed in placed {
        let colors = cut(&images.colors(placed.id)?, placed);
        let mask = cut(&images.mask(placed.id)?, placed);
        let weights = if mean {
            Some(cut(&images.weights(placed.id)?, placed))
        } else {
            None
        };
        // The part is inside the reference, as nothing is blended.
        let left = (placed.part.left - reference.left) as usize;
        let top = (placed.part.top - reference.top) as usize;
        for y in 0..colors.height {
            for x in 0..colors.width {
                if !mask.at(x, y) {
                    continue;
                }
                let [r, g, b] = colors.at(x, y);
                let pixel = &mut sum.values[(y + top) * width + x + left];
                match &weights {
                    Some(weights) => {
                        let weight = weights.at(x, y);
                        for (s, c) in pixel.iter_mut().zip([r, g, b, 1.0]) {
                            *s += weight * c;
                        }
                    }
                    None => *pixel = [r, g, b, 1.0],
                }
            }
        }
    }
    if mean {
        for pixel in &mut sum.values {
            let [r, g, b, a] = *pixel;
            *pixel = if a < LEAST {
                [1.0, 0.0, 0.0, 0.0]
            } else {
                [r / a, g / a, b / a, 1.0]
            };
        }
    }
    Ok(sum)
}

/// Which image each pixel around a part of the panorama is taken from: what the labels say
/// there, or else beside it, whichever the image shows.
struct Chosen<'a> {
    area: Region,
    labels: &'a Raster<u32>,
    size: (i64, i64),
    /// How far down the list of labels to try the first is that shows the pixel.
    ranks: Raster<u8>,
}

/// The labels to try for a pixel, from its own.
const TRIED: [(i64, i64); 9] = [
    (0, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];
const NONE: u8 = u8::MAX;

impl<'a> Chosen<'a> {
    fn new<I: Images>(
        layout: &Layout,
        reference: &Region,
        labels: &'a Raster<u32>,
        placed: &[Placed],
        images: &I,
    ) -> Result<Self, I::Error> {
        let area = reference
            .widened(layout.step, layout.border)
            .common(&Region {
                left: i64::MIN / 4,
                width: i64::MAX / 2,
                ..layout.whole()
            });
        let mut chosen = Self {
            area,
            labels,
            size: layout.size,
            ranks: Raster::filled(area.width as usize, area.height as usize, NONE),
        };
        for placed in placed {
            let mask = cut(&images.mask(placed.id)?, placed);
            let part = placed.part;
            let mut ranks = std::mem::take(&mut chosen.ranks);
            ranks
                .rows_mut()
                .enumerate()
                .skip((part.top - area.top) as usize)
                .take(part.height as usize)
                .for_each(|(row, ranks)| {
                    let y = row as i64 + area.top;
                    for x in part.left..part.right() {
                        let shown = mask.at((x - part.left) as usize, (y - part.top) as usize);
                        if !shown {
                            continue;
                        }
                        let rank = &mut ranks[(x - area.left) as usize];
                        let tried = TRIED.len().min(usize::from(*rank));
                        let found = (0..tried).find(|&k| chosen.label(x, y, k) == placed.id);
                        if let Some(found) = found {
                            *rank = found as u8;
                        }
                    }
                });
            chosen.ranks = ranks;
        }
        Ok(chosen)
    }

    fn label(&self, x: i64, y: i64, tried: usize) -> u32 {
        let (width, height) = (self.labels.width as i64, self.labels.height as i64);
        let scaled = |at: i64, size: i64, whole: i64| {
            (at as f64 * (size as f64 / whole as f64)).floor() as i64
        };
        let (dx, dy) = TRIED[tried];
        let row = scaled(y, height, self.size.1) + dy;
        let column = (scaled(x, width, self.size.0) + dx).rem_euclid(width);
        if row < 0 || row >= height {
            return u32::MAX;
        }
        self.labels.at(column as usize, row as usize)
    }

    fn at(&self, x: i64, y: i64) -> Option<u32> {
        let (column, row) = (x - self.area.left, y - self.area.top);
        if column < 0 || row < 0 || column >= self.area.width || row >= self.area.height {
            return None;
        }
        let rank = self.ranks.at(column as usize, row as usize);
        (rank != NONE).then(|| self.label(x, y, usize::from(rank)))
    }
}

/// Of an image at one scale, what it has more than the next, and its weights.
type Band = (Raster<Rgb>, Raster<[f32; 1]>);

/// Takes an image apart into what it has at each scale.
fn bands(
    mut colors: Raster<Rgb>,
    mut mask: Raster<[f32; 1]>,
    mut weights: Raster<[f32; 1]>,
    scales: u32,
) -> Vec<Band> {
    let mut bands = Vec::new();
    for _ in 0..scales {
        let (width, height) = (colors.width, colors.height);
        let shown = |x: usize, y: usize| mask.at(x, y)[0] > LEAST;
        let masked = Raster::from_fn(width, height, |x, y| {
            if shown(x, y) {
                colors.at(x, y)
            } else {
                [0.0; 3]
            }
        });
        weights = Raster::from_fn(width, height, |x, y| {
            if shown(x, y) { weights.at(x, y) } else { [0.0] }
        });
        // The mean of the neighbours that are shown.
        let (smooth, share) = (masked.smoothed(), mask.smoothed());
        let next = Raster::from_fn(width / 2, height / 2, |x, y| {
            let share = share.at(2 * x, 2 * y)[0];
            if share > LEAST {
                smooth.at(2 * x, 2 * y).map(|v| v / share)
            } else {
                [0.0; 3]
            }
        });
        let next_mask = Raster::from_fn(width / 2, height / 2, |x, y| {
            [f32::from(share.at(2 * x, 2 * y)[0] > LEAST)]
        });
        let coarse = next.doubled(width, height).smoothed();
        let detail = Raster::from_fn(width, height, |x, y| {
            let (own, coarse) = (colors.at(x, y), coarse.at(x, y));
            [0, 1, 2].map(|k| own[k] - coarse[k] * 4.0)
        });
        let next_weights = weights.smoothed().halved(width / 2, height / 2);
        bands.push((detail, weights));
        (colors, mask, weights) = (next, next_mask, next_weights);
    }
    bands.push((colors, weights));
    bands
}

fn blend<I: Images>(
    layout: &Layout,
    reference: &Region,
    chosen: &Chosen,
    placed: &[Placed],
    images: &I,
) -> Result<Raster<[f32; 4]>, I::Error> {
    let scales = layout.step.trailing_zeros();
    let area = Region {
        // As upstream, with a row past the bottom of the panorama.
        height: (chosen.area.height + 1)
            .min(reference.widened(layout.step, layout.border).bottom() - chosen.area.top),
        ..chosen.area
    };
    // At each scale the sum of the colours by their weights, and that of the weights.
    let (mut width, mut height) = (area.width as usize, area.height as usize);
    let mut sums: Vec<Raster<[f32; 4]>> = Vec::new();
    for _ in 0..=scales {
        sums.push(Raster::filled(width, height, [0.0; 4]));
        (width, height) = (width.div_ceil(2), height.div_ceil(2));
    }

    // A few images at a time, for the memory.
    for some in placed.chunks(rayon::current_num_threads().max(1)) {
        let taken: Vec<(Region, Vec<Band>)> = some
            .par_iter()
            .map(|placed| {
                let mask = cut(&images.mask(placed.id)?, placed);
                let colors = feather(&cut(&images.colors(placed.id)?, placed), &mask);
                let part = placed.part;
                let wide = part.widened(layout.step, layout.border);
                let inside = |x: usize, y: usize| {
                    let x = x as i64 + wide.left - part.left;
                    let y = y as i64 + wide.top - part.top;
                    (x >= 0 && y >= 0 && x < part.width && y < part.height)
                        .then_some((x as usize, y as usize))
                };
                let (width, height) = (wide.width as usize, wide.height as usize);
                // Blended as the eye sees light, by its logarithm.
                let logarithms = Raster::from_fn(width, height, |x, y| {
                    inside(x, y)
                        .map_or([0.0; 3], |(x, y)| colors.at(x, y).map(|v| v.max(1e-8).ln()))
                });
                let weights = Raster::from_fn(width, height, |x, y| {
                    let (x, y) = (x as i64 + wide.left, y as i64 + wide.top);
                    [f32::from(chosen.at(x, y) == Some(placed.id))]
                });
                let mask = Raster::from_fn(width, height, |x, y| {
                    [f32::from(inside(x, y).is_some_and(|(x, y)| mask.at(x, y)))]
                });
                Ok((wide, bands(logarithms, mask, weights, scales)))
            })
            .collect::<Result<_, I::Error>>()?;
        for (wide, bands) in taken {
            let (mut left, mut top) = (wide.left - area.left, wide.top - area.top);
            for (sum, (colors, weights)) in sums.iter_mut().zip(bands) {
                add(sum, (left, top), &colors, &weights);
                (left, top) = (left.div_euclid(2), top.div_euclid(2));
            }
        }
    }

    let shown = |x: usize, y: usize| sums[0].at(x, y)[3] >= LEAST;
    let mut whole: Option<Raster<Rgb>> = None;
    for sum in sums.iter().rev() {
        let (width, height) = (sum.width, sum.height);
        let coarse = whole.map(|coarse| coarse.doubled(width, height).smoothed());
        whole = Some(Raster::from_fn(width, height, |x, y| {
            let [r, g, b, weight] = sum.at(x, y);
            let own = if weight < LEAST {
                [0.0; 3]
            } else {
                [r / weight, g / weight, b / weight]
            };
            match &coarse {
                Some(coarse) => {
                    let coarse = coarse.at(x, y);
                    [0, 1, 2].map(|k| own[k] + coarse[k] * 4.0)
                }
                None => own,
            }
        }));
    }
    let whole = whole.unwrap_or_default();
    let left = (reference.left - area.left) as usize;
    let top = (reference.top - area.top) as usize;
    Ok(Raster::from_fn(
        reference.width as usize,
        reference.height as usize,
        |x, y| {
            let [r, g, b] = whole.at(x + left, y + top).map(f32::exp);
            [r, g, b, f32::from(shown(x + left, y + top))]
        },
    ))
}

fn add(
    sum: &mut Raster<[f32; 4]>,
    (left, top): (i64, i64),
    colors: &Raster<Rgb>,
    weights: &Raster<[f32; 1]>,
) {
    let width = sum.width as i64;
    let first = (-left).clamp(0, colors.width as i64);
    let last = (width - left).clamp(first, colors.width as i64);
    let (from, to) = (first as usize, last as usize);
    sum.rows_mut().enumerate().for_each(|(y, row)| {
        let y = y as i64 - top;
        if y < 0 || y >= colors.height as i64 || from == to {
            return;
        }
        let row = &mut row[(left + first) as usize..(left + last) as usize];
        let colors = &colors.row(y as usize)[from..to];
        let weights = &weights.row(y as usize)[from..to];
        for ((sum, [r, g, b]), [weight]) in row.iter_mut().zip(colors).zip(weights) {
            for (s, v) in sum
                .iter_mut()
                .zip([r * weight, g * weight, b * weight, *weight])
            {
                *s += v;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    const SIZE: (usize, usize) = (320, 160);

    /// Images of a scene that goes round, each brighter than the last by a factor.
    struct Scene {
        regions: Vec<Region>,
        gain: f32,
    }

    fn scene(x: i64, y: i64) -> Rgb {
        let turn = x as f32 / 320.0 * std::f32::consts::TAU;
        let light = 1.5 + turn.sin() * (y as f32 / 25.0).cos();
        [light, 0.5 * light, 0.2 + 0.1 * (2.0 * turn).cos()]
    }

    impl Images for Scene {
        type Error = Infallible;
        fn colors(&self, id: u32) -> Result<Raster<Rgb>, Infallible> {
            let region = self.regions[id as usize];
            let gain = self.gain.powi(id as i32);
            Ok(Raster::from_fn(
                region.width as usize,
                region.height as usize,
                |x, y| {
                    if x < 3 {
                        return [1.0, 0.0, 0.0];
                    }
                    scene(x as i64 + region.left, y as i64 + region.top).map(|v| v * gain)
                },
            ))
        }
        fn mask(&self, id: u32) -> Result<Raster<bool>, Infallible> {
            let region = self.regions[id as usize];
            Ok(Raster::from_fn(
                region.width as usize,
                region.height as usize,
                |x, _| x >= 3,
            ))
        }
        fn weights(&self, id: u32) -> Result<Raster<f32>, Infallible> {
            let region = self.regions[id as usize];
            Ok(Raster::filled(
                region.width as usize,
                region.height as usize,
                1.0,
            ))
        }
    }

    fn images(gain: f32) -> Scene {
        let regions = (0..4)
            .map(|k| Region {
                left: k * 80,
                top: 0,
                width: 120,
                height: 160,
            })
            .collect();
        Scene { regions, gain }
    }

    /// Half as large as the panorama, with the borders in the middle of the overlaps.
    fn labels() -> Raster<u32> {
        Raster::from_fn(160, 80, |x, _| (x as u32 * 2 + 300) % 320 / 80)
    }

    fn composed(scene: &Scene, method: Method) -> Vec<(Region, Raster<[f32; 4]>)> {
        let images = scene.regions.iter().copied().enumerate();
        let layout = Layout::new(SIZE, images.map(|(k, r)| (k as u32, r)), method, 0);
        (0..4)
            .map(|id| {
                let region = layout.region(id).unwrap();
                let part = compose(
                    &layout,
                    &region,
                    method,
                    &labels(),
                    scene,
                    Overlay::default(),
                );
                (region, part.unwrap())
            })
            .collect()
    }

    #[test]
    fn images_that_agree_are_not_changed() {
        let scene_images = images(1.0);
        for method in [Method::Replace, Method::Alpha, Method::Multiband] {
            for (region, part) in composed(&scene_images, method) {
                for y in 0..160 {
                    // The coarser scales are mirrored at the panorama's borders, where the
                    // images are not.
                    let near = if (8..152).contains(&y) { 0.02 } else { 0.05 };
                    for x in 0..120 {
                        let [r, g, b, a] = part.at(x, y);
                        let shown = scene(x as i64 + region.left, y as i64);
                        assert_eq!(a, 1.0, "{method:?} {x} {y}");
                        for (got, wanted) in [r, g, b].into_iter().zip(shown) {
                            assert!(
                                (got / wanted - 1.0).abs() < near,
                                "{method:?} {x} {y}: {got}, not {wanted}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn parts_agree_where_they_overlap_and_borders_are_smooth() {
        let parts = composed(&images(1.3), Method::Multiband);
        for k in 0..4 {
            let ((_, here), (_, next)) = (&parts[k], &parts[(k + 1) % 4]);
            for y in 0..160 {
                for x in 0..40 {
                    let (a, b) = (here.at(80 + x, y), next.at(x, y));
                    assert!((a[0] / b[0] - 1.0).abs() < 0.05, "{k} {x} {y}: {a:?} {b:?}");
                }
                for x in 1..120 {
                    // The images differ by 30 % and more.
                    let step = here.at(x, y)[2] / here.at(x - 1, y)[2];
                    assert!((step - 1.0).abs() < 0.1, "{k} {x} {y}: {step}");
                }
            }
        }
        // Without blending they do show.
        let hard = composed(&images(1.3), Method::Replace);
        let row = hard[0].1.row(80);
        assert!((1..120).any(|x| (row[x][2] / row[x - 1][2] - 1.0).abs() > 0.2));
    }

    #[test]
    fn work_is_shared_out() {
        let scene = images(1.0);
        let images = scene.regions.iter().copied().enumerate();
        let layout = Layout::new(SIZE, images.map(|(k, r)| (k as u32, r)), Method::Alpha, 0);
        assert_eq!(layout.shares(2), [[0, 2], [1, 3]]);
        assert_eq!(layout.shares(5)[4], [0u32; 0]);
    }
}
