//! Drawing an image as the panorama shows it. Ports upstream's `remapBbox`, `coordinatesMap`,
//! `warper` and `distance`.
//!
//! The panorama is equirectangular: the longitude goes from -π at the left border to π at the
//! right one, and the latitude from -π/2 above to π/2 below. The world's axes are the
//! camera's: x to the right, y down, z ahead.

use std::f64::consts::{FRAC_PI_2, PI};

use av_camera::{Intrinsic, Projection, Visibility};
use av_image::sample_linear;
use nalgebra::{Matrix3, Vector2, Vector3};
use rayon::prelude::*;

use crate::raster::{Raster, Region, Rgb};

/// The side of the squares that images are worked on in.
pub const TILE: i64 = 256;
/// The smaller side of the smallest image that is taken pixels from.
const SMALLEST: f64 = 32.0;
/// What pixels are that the image does not show.
const NOTHING: Rgb = [1.0, 0.0, 0.0];

/// The direction that a pixel of a panorama shows.
pub fn direction(x: f64, y: f64, (width, height): (usize, usize)) -> Vector3<f64> {
    let latitude = y / height as f64 * PI - FRAC_PI_2;
    let longitude = x / width as f64 * 2.0 * PI - PI;
    Vector3::new(
        latitude.cos() * longitude.sin(),
        latitude.sin(),
        latitude.cos() * longitude.cos(),
    )
}

/// Where a panorama shows a direction.
pub fn position(direction: &Vector3<f64>, (width, height): (usize, usize)) -> Vector2<f64> {
    let latitude = (direction.y / direction.norm()).clamp(-1.0, 1.0).asin();
    let longitude = direction.x.atan2(direction.z);
    Vector2::new(
        (longitude + PI) / (2.0 * PI) * width as f64,
        (latitude + FRAC_PI_2) / PI * height as f64,
    )
}

/// A camera at the centre of a panorama.
pub struct Viewer<'a> {
    camera: &'a Intrinsic,
    visibility: Visibility<'a>,
    /// From the world to the camera.
    rotation: Matrix3<f64>,
    panorama: (usize, usize),
}

/// The pixel of the image that each pixel of a region shows, if any.
type Pixels = Raster<Option<Vector2<f32>>>;

impl<'a> Viewer<'a> {
    pub fn new(camera: &'a Intrinsic, rotation: Matrix3<f64>, panorama: (usize, usize)) -> Self {
        Self {
            camera,
            visibility: Visibility::new(camera),
            rotation,
            panorama,
        }
    }

    /// The width and height of the camera's images.
    pub fn image_size(&self) -> (usize, usize) {
        (self.camera.width as usize, self.camera.height as usize)
    }

    fn see(&self, x: i64, y: i64) -> Option<Vector2<f32>> {
        let ray = direction(x as f64, y as f64, self.panorama);
        self.visibility.project(&(self.rotation * ray))
    }

    fn pixels(&self, region: &Region) -> Pixels {
        let mut values = Vec::with_capacity((region.width * region.height) as usize);
        for y in region.top..region.bottom() {
            for x in region.left..region.right() {
                let inside = y >= 0 && y < self.panorama.1 as i64;
                values.push(if inside { self.see(x, y) } else { None });
            }
        }
        Raster::new(region.width as usize, region.height as usize, values)
    }

    /// How many times larger the panorama would have to be for the image to keep its size,
    /// at the pixel at `quantile` of those it shows, by how much.
    fn scale(&self, quantile: f64) -> Option<f64> {
        let region = self.rough_region();
        let pixels = self.pixels(&region);
        let mut scales = Vec::new();
        for y in 1..pixels.height.saturating_sub(2) {
            for x in 1..pixels.width.saturating_sub(2) {
                if let (Some(here), Some(right), Some(below)) =
                    (pixels.at(x, y), pixels.at(x + 1, y), pixels.at(x, y + 1))
                {
                    let (across, down) = ((right - here), (below - here));
                    let area = across.cast::<f64>().perp(&down.cast()).abs();
                    if area >= 1e-12 {
                        scales.push(area);
                    }
                }
            }
        }
        at_quantile(scales, quantile).map(f64::sqrt)
    }

    /// A region that has the whole image in it, and not much more if the camera is a pinhole.
    fn rough_region(&self) -> Region {
        match self.camera.projection {
            Projection::Pinhole => self.pinhole_region(),
            Projection::Equidistant(_) => self.fisheye_region(),
            Projection::Equirectangular => self.whole(),
        }
    }

    fn whole(&self) -> Region {
        Region {
            left: 0,
            top: 0,
            width: self.panorama.0 as i64,
            height: self.panorama.1 as i64,
        }
    }

    /// Starts left of an image that crosses the border.
    fn fisheye_region(&self) -> Region {
        let (width, height) = (self.panorama.0 as i64, self.panorama.1 as i64);
        let both = |&y: &i64| self.see(0, y).is_some() && self.see(width - 1, y).is_some();
        let mut rows: Vec<i64> = (0..height).filter(both).collect();
        let pole = rows.first() == Some(&0) || rows.last() == Some(&(height - 1));
        let mut left = 0;
        if !pole && !rows.is_empty() {
            for x in (0..width).rev() {
                rows.retain(|&y| self.see(x, y).is_some());
                if rows.is_empty() {
                    break;
                }
                left = x;
            }
        }
        Region {
            left,
            ..self.whole()
        }
    }

    /// Around the square, in front of the camera, that has the image's circumcircle in it.
    fn pinhole_region(&self) -> Region {
        let (w, h) = (f64::from(self.camera.width), f64::from(self.camera.height));
        let radius = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
            .into_iter()
            .map(|(x, y)| {
                let p = self.camera.image_to_camera(Vector2::new(x, y));
                p.norm().max(self.camera.remove_distortion(p).norm())
            })
            .fold(0.0, f64::max);
        // With the middles of the sides, so that none is longer than half a turn.
        let corners: [Vector3<f64>; 8] = [
            (-1.0, -1.0),
            (0.0, -1.0),
            (1.0, -1.0),
            (1.0, 0.0),
            (1.0, 1.0),
            (0.0, 1.0),
            (-1.0, 1.0),
            (-1.0, 0.0),
        ]
        .map(|(x, y): (f64, f64)| {
            let ray = Vector3::new(x * radius, y * radius, 1.0).normalize();
            self.rotation.transpose() * ray
        });
        let sides = || (0..8).map(|i| (corners[i], corners[(i + 1) % 8]));
        let place = |ray: &Vector3<f64>| position(ray, self.panorama);

        let (mut top, mut bottom) = (f64::MAX, f64::MIN);
        for (from, to) in sides() {
            for ray in [Some(from), steepest(&from, &to)].into_iter().flatten() {
                let y = place(&ray).y;
                (top, bottom) = (top.min(y), bottom.max(y));
            }
        }
        let (width, height) = (self.panorama.0 as i64, self.panorama.1 as i64);
        let (mut top, mut bottom) = (top.floor() as i64, bottom.ceil() as i64);

        // The square is a flat piece ahead of the camera, so a pole is in it if the camera
        // sees it there.
        let holds = |y: f64| {
            let pole = self.rotation * Vector3::new(0.0, y, 0.0);
            pole.z > 0.0 && pole.x.abs().max(pole.y.abs()) <= radius * pole.z
        };
        let (above, below) = (holds(-1.0), holds(1.0));
        if above {
            top = 0;
        }
        if below {
            bottom = height - 1;
        }
        let (left, right) = if above || below {
            (0, width - 1)
        } else {
            // Each side goes the shorter way round. Adding these up from the first corner
            // gives how far left and right of it the square reaches.
            let first = place(&corners[0]).x;
            let (mut at, mut least, mut greatest) = (first, first, first);
            for (from, to) in sides() {
                let step = place(&to).x - place(&from).x;
                let round = width as f64;
                at += step - round * (step / round).round();
                (least, greatest) = (least.min(at), greatest.max(at));
            }
            let (left, right) = (least.floor() as i64, greatest.ceil() as i64);
            let start = left.rem_euclid(width);
            (start, start + right - left)
        };
        Region {
            left,
            top,
            width: (right - left + 1).min(width),
            height: bottom - top + 1,
        }
    }

    /// The regions the image is to be drawn in: one, unless it is much wider than high, as by
    /// the poles. No pixel that shows the image is left out, and none could be left off at
    /// their borders.
    pub fn regions(&self) -> Vec<Region> {
        let rough = self.rough_region();
        let count = if rough.width > 2 * rough.height {
            rough.width / rough.height
        } else {
            1
        };
        let width = rough.width / count;
        (0..count)
            .filter_map(|k| {
                let left = rough.left + k * width;
                let end = if k == count - 1 {
                    rough.right()
                } else {
                    left + width
                };
                self.trimmed(&Region {
                    left,
                    width: end - left,
                    ..rough
                })
            })
            .collect()
    }

    /// What of a region, widened to whole tiles, shows the image.
    fn trimmed(&self, region: &Region) -> Option<Region> {
        let round = self.panorama.0 as i64;
        let mut wide = region.widened(TILE, 0);
        if wide.width > round {
            // What is at one end would be found again at the other.
            wide = *region;
        }
        // From each side, the first tiles that show any of it.
        let count = |size: i64| (size + TILE - 1) / TILE;
        let (columns, rows) = (count(wide.width), count(wide.height));
        let tile = |column: i64, row: i64| {
            let whole = Region {
                left: wide.left + column * TILE,
                top: wide.top + row * TILE,
                width: TILE,
                height: TILE,
            };
            whole.common(&wide)
        };
        let line = |tiles: Vec<Region>| -> Region {
            tiles
                .par_iter()
                .map(|tile| self.shown(tile))
                .reduce(Region::default, |a, b| a.union(&b))
        };
        let row = |y: i64| line((0..columns).map(|x| tile(x, y)).collect());
        let column = |x: i64| line((0..rows).map(|y| tile(x, y)).collect());
        let first = |mut lines: Box<dyn Iterator<Item = Region> + '_>| {
            lines.find(|r| !r.is_empty()).unwrap_or_default()
        };
        let mut found = first(Box::new((0..rows).map(row)));
        if found.is_empty() {
            return None;
        }
        found = found.union(&first(Box::new((0..rows).rev().map(row))));
        found = found.union(&first(Box::new((0..columns).map(column))));
        found = found.union(&first(Box::new((0..columns).rev().map(column))));

        found.left = found.left.rem_euclid(round);
        Some(found)
    }

    /// The part of a region that shows the image.
    fn shown(&self, region: &Region) -> Region {
        let pixels = self.pixels(region);
        let (mut least, mut greatest) = ((i64::MAX, i64::MAX), (i64::MIN, i64::MIN));
        for (k, _) in pixels.values.iter().enumerate().filter(|p| p.1.is_some()) {
            let (x, y) = ((k % pixels.width) as i64, (k / pixels.width) as i64);
            least = (least.0.min(x), least.1.min(y));
            greatest = (greatest.0.max(x), greatest.1.max(y));
        }
        if least.0 == i64::MAX {
            return Region::default();
        }
        Region {
            left: region.left + least.0,
            top: region.top + least.1,
            width: greatest.0 - least.0 + 1,
            height: greatest.1 - least.1 + 1,
        }
    }

    /// The image as the panorama shows it in a region.
    pub fn draw(&self, image: &Pyramid, region: &Region) -> Drawn {
        let mut tiles = Vec::new();
        for y in 0..(region.height + TILE - 1) / TILE {
            for x in 0..(region.width + TILE - 1) / TILE {
                tiles.push((x * TILE, y * TILE));
            }
        }
        let drawn: Vec<(Vec<Rgb>, Vec<f32>)> = tiles
            .par_iter()
            .map(|(x, y)| {
                // All of a tile, for its last pixels are compared with those before them.
                let pixels = self.pixels(&Region {
                    left: region.left + x,
                    top: region.top + y,
                    width: TILE,
                    height: TILE,
                });
                (image.warped(&pixels), self.weights(&pixels))
            })
            .collect();

        let (width, height) = (region.width as usize, region.height as usize);
        let mut whole = Drawn {
            colors: Raster::filled(width, height, NOTHING),
            weights: Raster::filled(width, height, -1.0),
        };
        let side = TILE as usize;
        for ((x, y), (colors, weights)) in tiles.iter().zip(drawn) {
            let (x, y) = (*x as usize, *y as usize);
            let columns = side.min(width - x);
            for row in 0..side.min(height - y) {
                let to = (y + row) * width + x;
                let (to, from) = (to..to + columns, row * side..row * side + columns);
                whole.colors.values[to.clone()].copy_from_slice(&colors[from.clone()]);
                whole.weights.values[to].copy_from_slice(&weights[from]);
            }
        }
        whole
    }

    /// From 1 in the middle of the image to 0 at its sides, and -1 beyond them.
    fn weights(&self, pixels: &Pixels) -> Vec<f32> {
        let half = (
            self.camera.width as f32 / 2.0,
            self.camera.height as f32 / 2.0,
        );
        let weight = |p: &Option<Vector2<f32>>| {
            p.map_or(-1.0, |p| {
                (1.0 - ((p.x - half.0) / half.0).abs()) * (1.0 - ((p.y - half.1) / half.1).abs())
            })
        };
        pixels.values.iter().map(weight).collect()
    }
}

/// Where the great circle through two directions is farthest up or down, if that is between
/// them.
fn steepest(from: &Vector3<f64>, to: &Vector3<f64>) -> Option<Vector3<f64>> {
    let d = to - from;
    let across = d.x * from.x + d.z * from.z;
    let numerator = d.y * (from.x.powi(2) + from.z.powi(2)) - from.y * across;
    let denominator = from.y * (d.x.powi(2) + d.z.powi(2)) - d.y * across;
    let t = numerator / denominator;
    (t > 0.0 && t < 1.0).then(|| (from + d * t).normalize())
}

/// The value at a fraction of the way from the least to the greatest.
fn at_quantile(mut values: Vec<f64>, quantile: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let at = ((values.len() - 1) as f32 * quantile as f32).floor() as usize;
    let at = at.min(values.len() - 1);
    let (_, found, _) = values.select_nth_unstable_by(at, f64::total_cmp);
    Some(*found)
}

/// The width a panorama needs for its images to keep their size, but for the fraction
/// `enlarged` of their pixels. `None` if it shows none.
pub fn suitable_width<'a>(
    cameras: impl IntoIterator<Item = (&'a Intrinsic, Matrix3<f64>)>,
    enlarged: f64,
) -> Option<usize> {
    const PROBE: (usize, usize) = (512, 256);
    let cameras: Vec<_> = cameras.into_iter().collect();
    let scales = cameras
        .into_par_iter()
        .filter_map(|(camera, rotation)| Viewer::new(camera, rotation, PROBE).scale(enlarged))
        .collect();
    at_quantile(scales, enlarged).map(|scale| (PROBE.0 as f64 * scale) as usize)
}

/// An image as the panorama shows it.
pub struct Drawn {
    pub colors: Raster<Rgb>,
    /// How far from the sides of the image, from 1 in its middle to 0, and less than 0 where
    /// there is none of it.
    pub weights: Raster<f32>,
}

/// An image at ever smaller scales, to take pixels from without aliasing.
pub struct Pyramid {
    levels: Vec<Raster<[f32; 4]>>,
}

impl Pyramid {
    pub fn new(image: Raster<[f32; 4]>) -> Self {
        let side = image.width.min(image.height) as f64;
        let count = (side / SMALLEST).log2().floor().max(1.0) as usize;
        let mut levels = vec![image];
        while levels.len() < count
            && let Some(last) = levels.last()
        {
            levels.push(last.smoothed().halved(last.width / 2, last.height / 2));
        }
        Self { levels }
    }

    fn sample(&self, level: usize, at: Vector2<f32>) -> Rgb {
        let image = &self.levels[level];
        let [r, g, b, _] = sample_linear(&image.values, image.width, image.height, at.y, at.x);
        [r, g, b]
    }

    fn warped(&self, pixels: &Pixels) -> Vec<Rgb> {
        let (width, height) = (pixels.width, pixels.height);
        let mut colors = Vec::with_capacity(width * height);
        for y in 0..height {
            let next_y = if y + 1 < height { y + 1 } else { y - 1 };
            for x in 0..width {
                let next_x = if x + 1 < width { x + 1 } else { x - 1 };
                let Some(here) = pixels.at(x, y) else {
                    colors.push(NOTHING);
                    continue;
                };
                let (Some(across), Some(down)) = (pixels.at(next_x, y), pixels.at(x, next_y))
                else {
                    colors.push(self.sample(0, here));
                    continue;
                };
                // How many of the image's pixels go into one of the panorama's.
                let area = (down - here).perp(&(across - here)).abs();
                let level = (0.5 * area.log2()).max(0.0).floor() as usize;
                let level = level.min(self.levels.len() - 1);
                let scaled = here * 0.5f32.powi(level as i32);
                let image = &self.levels[level];
                let inside =
                    scaled.x < (image.width - 1) as f32 && scaled.y < (image.height - 1) as f32;
                colors.push(if inside {
                    self.sample(level, scaled)
                } else {
                    self.sample(0, here)
                });
            }
        }
        colors
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use av_camera::{CameraModel, FisheyeCircle, rotation_exp};

    const PANORAMA: (usize, usize) = (1000, 500);

    fn pinhole() -> Intrinsic {
        let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 600, 400);
        camera.scale = Vector2::new(500.0, 500.0);
        camera
    }

    fn fisheye() -> Intrinsic {
        let mut camera = Intrinsic::new(CameraModel::Equidistant, None, None, 600, 600);
        camera.scale = Vector2::new(180.0, 180.0);
        camera.projection = Projection::Equidistant(FisheyeCircle {
            center: Vector2::new(300.0, 300.0),
            radius: 280.0,
        });
        camera
    }

    fn turned(yaw: f64, pitch: f64, roll: f64) -> Matrix3<f64> {
        (rotation_exp(&(Vector3::y() * yaw))
            * rotation_exp(&(Vector3::x() * pitch))
            * rotation_exp(&(Vector3::z() * roll)))
        .transpose()
    }

    #[test]
    fn a_direction_is_shown_where_it_came_from() {
        for (x, y) in [(0.0, 250.0), (999.0, 10.0), (500.0, 499.0), (350.5, 150.25)] {
            let back = position(&direction(x, y, PANORAMA), PANORAMA);
            assert!((back - Vector2::new(x, y)).norm() < 1e-6, "{back}");
        }
        assert!((direction(500.0, 250.0, PANORAMA) - Vector3::z()).norm() < 1e-12);
    }

    #[test]
    fn regions_hold_all_of_the_image_and_no_more() {
        for camera in [pinhole(), fisheye()] {
            for (yaw, pitch, roll) in [
                (0.0, 0.0, 0.0),
                (3.1, 0.2, 0.4),
                (-2.0, 0.9, 1.0),
                (1.0, 1.5, 0.0),
                (2.5, -1.4, 0.7),
            ] {
                let viewer = Viewer::new(&camera, turned(yaw, pitch, roll), PANORAMA);
                let regions = viewer.regions();
                let whole = viewer.pixels(&viewer.whole());
                let mut covered = Raster::filled(PANORAMA.0, PANORAMA.1, false);
                for region in &regions {
                    assert!(region.left >= 0 && region.left < 1000 && region.width <= 1000);
                    let shown = viewer.shown(region);
                    assert_eq!(shown, *region, "is as small as can be");
                    for y in region.top..region.bottom() {
                        for x in region.left..region.right() {
                            let at = y as usize * 1000 + (x % 1000) as usize;
                            covered.values[at] = true;
                        }
                    }
                }
                for (k, pixel) in whole.values.iter().enumerate() {
                    assert!(pixel.is_none() || covered.values[k], "{yaw} {pitch}: {k}");
                }
                // One that crosses the border is not taken for one that goes round.
                if yaw == 3.1 && camera == pinhole() {
                    assert!(regions.len() == 1 && regions[0].width < 300, "{regions:?}");
                }
            }
        }
    }

    #[test]
    fn an_image_is_drawn_where_it_looks() {
        let camera = pinhole();
        // Its pixels tell where they are.
        let image = Raster::from_fn(600, 400, |x, y| [x as f32, y as f32, 7.0, 1.0]);
        let pyramid = Pyramid::new(image);
        let viewer = Viewer::new(&camera, turned(0.5, 0.1, 0.0), PANORAMA);
        let region = viewer.regions()[0];
        let drawn = viewer.draw(&pyramid, &region);
        let ahead = position(&(viewer.rotation.transpose() * Vector3::z()), PANORAMA);
        let at = |x: f64, y: f64| {
            let (x, y) = (x as i64 - region.left, y as i64 - region.top);
            (
                drawn.colors.at(x as usize, y as usize),
                drawn.weights.at(x as usize, y as usize),
            )
        };
        let ([x, y, b], weight) = at(ahead.x, ahead.y);
        assert!((x - 300.0).abs() < 4.0 && (y - 200.0).abs() < 4.0 && b == 7.0);
        assert!(weight > 0.97);
        let ([x, ..], weight) = at(ahead.x + 25.0, ahead.y);
        assert!((x - 379.0).abs() < 6.0 && weight < 0.8, "{x} {weight}");
        // Every pixel shows the image or nothing.
        for (color, weight) in drawn.colors.values.iter().zip(&drawn.weights.values) {
            assert_eq!(*weight < 0.0, *color == NOTHING);
        }
    }

    #[test]
    fn the_width_follows_from_the_focal_length() {
        let camera = pinhole();
        // In the middle, a panorama of 2π focal lengths shows the image at its own size.
        let width = suitable_width([(&camera, turned(0.3, 0.0, 0.0))], 1.0).unwrap();
        assert!((3100..5200).contains(&width), "{width}");
        let more = suitable_width([(&camera, turned(0.3, 0.0, 0.0))], 0.0).unwrap();
        assert!(more < width, "{more}");
    }
}
