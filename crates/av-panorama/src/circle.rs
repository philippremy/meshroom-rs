//! Finding the circle that a fisheye lens draws on the sensor. Ports the `CircleDetector` of
//! upstream's `panoramaInit`.

use std::f64::consts::PI;
use std::path::Path;

use av_image::{Filter, GrayImage, Storage, resize_with, write_exr_channel};
use av_numeric::random::Mt19937;
use nalgebra::{Matrix3, Vector2, Vector3};
use rayon::prelude::*;

/// The smaller side of the smallest level is at least this many pixels.
const SMALLEST: usize = 256;
/// Finer levels than this are not looked at, where there are coarser ones.
const FINEST: usize = 2;
/// How far from the circle of the level before a level looks, in its pixels.
const REACH: i32 = 50;
/// The pixels inside the circle that are compared with twice as many outside.
const EDGE: usize = 8;
const ITERATIONS: usize = 10_000;

/// In pixels, from the image's corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub center: Vector2<f64>,
    pub radius: f64,
}

impl Circle {
    fn scaled(self, by: f64) -> Self {
        Self {
            center: self.center * by,
            radius: self.radius * by,
        }
    }

    /// The distance of a point outwards from the circle.
    fn distance(&self, point: &Vector2<f64>) -> f64 {
        (point - self.center).norm() - self.radius
    }

    /// The circle through three points, unless they are on a line.
    fn through(points: [Vector2<f64>; 3]) -> Option<Self> {
        let [a, b, c] = points;
        let (ab, ac) = (b - a, c - a);
        let twice = 2.0 * ab.perp(&ac);
        if twice.abs() < 1e-9 {
            return None;
        }
        let (b2, c2) = (ab.norm_squared(), ac.norm_squared());
        let to_center = Vector2::new(ac.y * b2 - ab.y * c2, ab.x * c2 - ac.x * b2) / twice;
        Some(Self {
            center: a + to_center,
            radius: to_center.norm(),
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the images are not all of the same size")]
    Sizes,
    #[error("no circle was found in the images")]
    NotFound,
    #[error(transparent)]
    Image(#[from] av_image::Error),
}

/// Images of one camera, each at every scale.
pub struct Detector {
    width: usize,
    height: usize,
    pyramids: Vec<Vec<GrayImage>>,
}

impl Detector {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pyramids: Vec::new(),
        }
    }

    pub fn add(&mut self, image: GrayImage) -> Result<(), Error> {
        if (image.width, image.height) != (self.width, self.height) {
            return Err(Error::Sizes);
        }
        let mut levels = vec![image];
        while let Some(last) = levels.last()
            && last.width.min(last.height) / 2 >= SMALLEST
        {
            let (width, height) = (last.width / 2, last.height / 2);
            let filter = Filter::Gaussian;
            let pixels = resize_with(
                &last.pixels,
                last.width,
                last.height,
                1,
                width,
                height,
                filter,
            );
            levels.push(GrayImage {
                width,
                height,
                pixels,
            });
        }
        // The large ones are not needed.
        for level in levels.iter_mut().take(FINEST) {
            if self.levels() > FINEST {
                level.pixels = Vec::new();
            }
        }
        self.pyramids.push(levels);
        Ok(())
    }

    fn levels(&self) -> usize {
        let mut smaller = self.width.min(self.height);
        let mut count = 1;
        while smaller / 2 >= SMALLEST {
            smaller /= 2;
            count += 1;
        }
        count
    }

    /// Looks for the circle in the coarsest images, then more closely in finer ones. With
    /// `debug`, writes what it looks at to that folder.
    pub fn find(&self, seed: u32, debug: Option<&Path>) -> Result<Circle, Error> {
        let mut circle = Circle {
            center: Vector2::new((self.width / 2) as f64, (self.height / 2) as f64),
            radius: (self.width / 4).min(self.height / 4) as f64,
        };
        let top = self.levels() - 1;
        let mut found = false;
        let mut most = 0;
        for level in (FINEST.min(top)..=top).rev() {
            let scale = 0.5f64.powi(level as i32);
            let start = circle.scaled(scale);
            let mut edges: Option<Polar> = None;
            for (number, pyramid) in self.pyramids.iter().enumerate() {
                let image = pyramid.get(level).ok_or(Error::NotFound)?;
                let polar = Polar::new(image, start.center);
                let own = polar.edges();
                if let Some(folder) = debug {
                    polar.write(&folder.join(format!("polarImage_{number}_{level}.exr")))?;
                    own.write(&folder.join(format!("gradientImage_{number}_{level}.exr")))?;
                }
                match &mut edges {
                    Some(sum) => sum
                        .values
                        .iter_mut()
                        .zip(own.values)
                        .for_each(|(s, v)| *s += v),
                    None => edges = Some(own),
                }
            }
            let edges = edges.ok_or(Error::NotFound)?;
            if let Some(folder) = debug {
                edges.write(&folder.join(format!("globalGradientImage_0_{level}.exr")))?;
            }
            let reach = if level == top {
                self.width.max(self.height) as i32
            } else {
                REACH
            };
            let points = edges.peaks(start, reach);
            let Some((fitted, support)) = fit(&points, seed) else {
                break;
            };
            if support < most {
                break;
            }
            most = support;
            circle = refine(&points, fitted).scaled(1.0 / scale);
            found = true;
        }
        if found {
            Ok(circle)
        } else {
            Err(Error::NotFound)
        }
    }
}

/// An image around a point: a row for each direction, from the point outwards.
struct Polar {
    width: usize,
    height: usize,
    values: Vec<f32>,
    inside: Vec<bool>,
}

impl Polar {
    fn new(image: &GrayImage, center: Vector2<f64>) -> Self {
        let farther = |size: usize, at: f64| (size as f64 - at).max(at);
        // Half as much again, should the image cut the circle.
        let radius = 1.5 * farther(image.width, center.x).min(farther(image.height, center.y));
        let width = radius.ceil() as usize;
        let height = (radius * PI).ceil() as usize;
        let (values, inside) = (0..height * width)
            .into_par_iter()
            .map(|k| {
                let (sin, cos) = direction(k / width, height);
                let amplitude = (k % width) as f64;
                sample(
                    image,
                    center.x + cos * amplitude,
                    center.y + sin * amplitude,
                )
                .map_or((0.0, false), |value| (value, true))
            })
            .unzip();
        Self {
            width,
            height,
            values,
            inside,
        }
    }

    /// How much brighter it is just inside each place than outside, compared along the rows.
    fn edges(&self) -> Self {
        let mut values = vec![0.0f32; self.values.len()];
        values
            .par_chunks_mut(self.width)
            .enumerate()
            .for_each(|(row, line)| {
                let at = row * self.width..(row + 1) * self.width;
                let (values, inside) = (&self.values[at.clone()], &self.inside[at]);
                let end = self.width.saturating_sub(2 * EDGE);
                for (x, edge) in line.iter_mut().enumerate().take(end).skip(EDGE) {
                    let (before, after) = (x - EDGE..x, x + 1..x + 1 + 2 * EDGE);
                    if inside[before.clone()].iter().all(|&i| i)
                        && inside[after.clone()].iter().all(|&i| i)
                    {
                        let sum =
                            |range: std::ops::Range<usize>| -> f32 { values[range].iter().sum() };
                        *edge = (sum(before) - sum(after)).max(0.0);
                    }
                }
            });
        Self {
            values,
            inside: self.inside.clone(),
            ..*self
        }
    }

    /// The places, in the image, where the values are highest among those before and after
    /// them, around the circle that was found before.
    fn peaks(&self, circle: Circle, reach: i32) -> Vec<Vector2<f64>> {
        let radius = circle.radius as i32;
        let start = (self.width as i32 / 2).max(radius - reach);
        let end = (self.width as i32 - 1).min(radius + reach);
        let mut points = Vec::new();
        for (row, line) in self.values.chunks(self.width).enumerate() {
            let (sin, cos) = direction(row, self.height);
            let mut line = line.to_vec();
            for x in start..end {
                let x = x as usize;
                if line[x] < line[x + 1] {
                    line[x] = 0.0;
                }
            }
            for x in (start + 1..=end).rev() {
                let x = x as usize;
                if line[x] < line[x - 1] {
                    line[x] = 0.0;
                }
            }
            for x in start..=end {
                if line[x as usize] > 0.0 {
                    points.push(circle.center + Vector2::new(cos, sin) * f64::from(x));
                }
            }
        }
        points
    }

    fn write(&self, path: &Path) -> Result<(), av_image::Error> {
        let size = (self.width, self.height);
        write_exr_channel(
            path,
            size,
            &self.values,
            Storage::Float,
            &Default::default(),
        )
    }
}

/// The sine and cosine of the direction of a row.
fn direction(row: usize, rows: usize) -> (f64, f64) {
    (row as f64 * (2.0 * PI / rows as f64)).sin_cos()
}

/// The image between its pixels; `None` outside.
fn sample(image: &GrayImage, x: f64, y: f64) -> Option<f32> {
    if x < 0.0 || y < 0.0 || x >= image.width as f64 || y >= image.height as f64 {
        return None;
    }
    let (column, row) = (x as usize, y as usize);
    let (dx, dy) = (x.fract(), y.fract());
    let at = |row: usize, column: usize| {
        // The last row and column stand for what is past them.
        let (row, column) = (row.min(image.height - 1), column.min(image.width - 1));
        f64::from(image.pixels[row * image.width + column])
    };
    let line = |row| at(row, column) * (1.0 - dx) + at(row, column + 1) * dx;
    Some((line(row) * (1.0 - dy) + line(row + 1) * dy) as f32)
}

/// The circle through three of the points that passes closest to most of them, and to how many.
fn fit(points: &[Vector2<f64>], seed: u32) -> Option<(Circle, usize)> {
    if points.len() < 3 {
        return None;
    }
    let mut generator = Mt19937::new(seed);
    let last = points.len() as u32 - 1;
    let candidates: Vec<Circle> = (0..ITERATIONS)
        .filter_map(|_| {
            let picked = [(); 3].map(|()| points[generator.uniform(last) as usize]);
            Circle::through(picked)
        })
        .collect();
    candidates
        .into_par_iter()
        .enumerate()
        .map(|(number, circle)| {
            let near = |p: &&Vector2<f64>| circle.distance(p).abs() < 3.0;
            (points.iter().filter(near).count(), number, circle)
        })
        // Of those as good, the first.
        .max_by_key(|&(count, number, _)| (count, std::cmp::Reverse(number)))
        .map(|(count, _, circle)| (circle, count))
}

/// Moves the circle to where it fits best, with Tukey's weights.
fn refine(points: &[Vector2<f64>], start: Circle) -> Circle {
    let width = 2.0 * 4.6851;
    let mut circle = start;
    for _ in 0..100 {
        let mut normal = Matrix3::zeros();
        let mut side = Vector3::zeros();
        for point in points {
            let offset = point - circle.center;
            let distance = circle.distance(point);
            if distance.abs() >= width || offset.norm() < 1e-6 {
                continue;
            }
            let weight = (1.0 - (distance / width).powi(2)).powi(2);
            let slope = offset.normalize().push(1.0);
            normal += slope * slope.transpose() * weight;
            side += slope * (distance * weight);
        }
        let Some(step) = normal.try_inverse().map(|inverse| inverse * side) else {
            return start;
        };
        circle.center += step.xy();
        circle.radius += step.z;
        if step.norm() < 1e-6 {
            break;
        }
    }
    circle
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A patterned disc on black.
    fn fisheye(width: usize, height: usize, circle: Circle, pattern: f64) -> GrayImage {
        let pixels = (0..width * height)
            .map(|k| {
                let p = Vector2::new((k % width) as f64, (k / width) as f64);
                let light = 0.6 + 0.3 * (p.x / pattern).sin() * (p.y / pattern).cos();
                let inside = (0.5 - circle.distance(&p) / 2.0).clamp(0.0, 1.0);
                (light * inside + 0.01) as f32
            })
            .collect();
        GrayImage {
            width,
            height,
            pixels,
        }
    }

    #[test]
    fn the_circle_of_a_fisheye_is_found() {
        for (width, height, radius) in [(2400, 1600, 900.0), (900, 700, 320.0)] {
            let meant = Circle {
                center: Vector2::new(width as f64 / 2.0 + 23.0, height as f64 / 2.0 - 17.0),
                radius,
            };
            let mut detector = Detector::new(width, height);
            for pattern in [70.0, 45.0] {
                detector
                    .add(fisheye(width, height, meant, pattern))
                    .unwrap();
            }
            let found = detector.find(1, None).unwrap();
            assert!(
                (found.center - meant.center).norm() < 4.0 && (found.radius - radius).abs() < 4.0,
                "{found:?}, not {meant:?}"
            );
        }
        let flat = GrayImage {
            width: 600,
            height: 600,
            pixels: vec![0.5; 360_000],
        };
        let mut detector = Detector::new(600, 600);
        detector.add(flat.clone()).unwrap();
        assert!(matches!(detector.find(1, None), Err(Error::NotFound)));
        assert!(matches!(
            Detector::new(601, 600).add(flat),
            Err(Error::Sizes)
        ));
    }
}
