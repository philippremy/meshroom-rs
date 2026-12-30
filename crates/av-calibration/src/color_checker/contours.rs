//! Outlines in black and white images, and what the search needs to know of polygons: OpenCV's
//! `findContours`, `approxPolyDP` and `fillConvexPoly`, so that the same is found.

use nalgebra::Vector2;

type Point = [i32; 2];

/// To the right, then on against the clock.
const STEPS: [(isize, isize); 8] = [
    (1, 0),
    (1, -1),
    (0, -1),
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

const NEW: i8 = 1;
const SEEN: i8 = 2;
/// Seen, with nothing to the right of it.
const SEEN_RIGHT: i8 = -1;

/// The outlines of all areas and holes in a mask, those further down first; `keep` makes
/// something of each or drops it.
pub(super) fn find_contours<T>(
    mask: &[bool],
    (width, height): (usize, usize),
    mut keep: impl FnMut(&[Point]) -> Option<T>,
) -> Vec<T> {
    // With a border around.
    let stride = width + 2;
    let mut image = vec![0i8; stride * (height + 2)];
    for (from, to) in (mask.chunks_exact(width)).zip(image[stride..].chunks_exact_mut(stride)) {
        for (from, to) in from.iter().zip(&mut to[1..]) {
            *to = i8::from(*from);
        }
    }
    let mut found = Vec::new();
    let mut points = Vec::new();
    for y in 1..=height {
        let mut before = 0;
        for x in 1..=width {
            let at = y * stride + x;
            let value = image[at];
            if value == before {
                continue;
            }
            let hole = value == 0 && before >= 1;
            if hole || (before == 0 && value == NEW) {
                points.clear();
                let start = if hole { at - 1 } else { at };
                trace(&mut image, stride, start, hole, &mut points);
                found.extend(keep(&points));
            }
            before = image[at];
        }
    }
    found.reverse();
    found
}

/// Follows the border from a pixel on.
fn trace(image: &mut [i8], stride: usize, start: usize, hole: bool, points: &mut Vec<Point>) {
    let next = |at: usize, step: usize| {
        let (x, y) = STEPS[step & 7];
        at.wrapping_add_signed(y * stride as isize + x)
    };
    let mut push = |at: usize| {
        points.push([(at % stride) as i32 - 1, (at / stride) as i32 - 1]);
    };
    let end = if hole { 0 } else { 4 };
    let mut step: usize = end;
    let last = loop {
        step = step.wrapping_sub(1) & 7;
        let at = next(start, step);
        if image[at] != 0 {
            break at;
        }
        if step == end {
            // A pixel alone.
            image[start] = SEEN_RIGHT;
            push(start);
            return;
        }
    };
    let mut at = start;
    loop {
        let from = step;
        let to = loop {
            step += 1;
            let to = next(at, step);
            if image[to] != 0 {
                break to;
            }
        };
        step &= 7;
        // Whether the pixel to the right was passed over.
        if step.wrapping_sub(1) < from {
            image[at] = SEEN_RIGHT;
        } else if image[at] == NEW {
            image[at] = SEEN;
        }
        push(at);
        if to == start && at == last {
            return;
        }
        at = to;
        step = (step + 4) & 7;
    }
}

fn cross(a: Vector2<f64>, b: Vector2<f64>) -> f64 {
    a.x * b.y - a.y * b.x
}

pub(super) fn area(polygon: &[Vector2<f64>]) -> f64 {
    let Some(&last) = polygon.last() else {
        return 0.0;
    };
    let before = std::iter::once(&last).chain(polygon);
    let twice: f64 = (before.zip(polygon)).map(|(&a, &b)| cross(a, b)).sum();
    twice.abs() / 2.0
}

/// The area of the convex hull.
pub(super) fn hull_area(points: &[Vector2<f64>]) -> f64 {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let mut hull: Vec<Vector2<f64>> = Vec::new();
    let half = |points: &mut dyn Iterator<Item = &Vector2<f64>>, hull: &mut Vec<_>| {
        let start = hull.len();
        for &p in points {
            while let [.., a, b] = hull[start..]
                && cross(b - a, p - b) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    };
    half(&mut sorted.iter(), &mut hull);
    half(&mut sorted.iter().rev(), &mut hull);
    area(&hull)
}

/// Whether a polygon turns only one way, and at each corner.
pub(super) fn is_convex(polygon: &[Vector2<f64>]) -> bool {
    let count = polygon.len();
    let turn = |k: usize| {
        let [a, b, c] = [0, 1, 2].map(|d| polygon[(k + d) % count]);
        cross(b - a, c - b)
    };
    (0..count).all(|k| turn(k) > 0.0) || (0..count).all(|k| turn(k) < 0.0)
}

/// A closed polygon with fewer corners that stays within `tolerance` of the points, after
/// Douglas and Peucker.
pub(super) fn simplify(points: &[Vector2<f64>], tolerance: f64) -> Vec<Vector2<f64>> {
    let count = points.len();
    if count == 0 {
        return Vec::new();
    }
    let tolerance = tolerance * tolerance;

    // Two points about as far from each other as any.
    let (mut start, mut step) = (0, 0);
    let mut farthest = 0.0;
    for _ in 0..3 {
        start = (start + step) % count;
        farthest = 0.0;
        for k in 1..count {
            let distance = (points[(start + k) % count] - points[start]).norm_squared();
            if distance > farthest {
                farthest = distance;
                step = k;
            }
        }
    }
    let mut out = Vec::new();
    if farthest <= tolerance {
        out.push(points[start]);
    } else {
        let opposite = (start + step) % count;
        let mut open = vec![(opposite, start), (start, opposite)];
        while let Some((from, to)) = open.pop() {
            let (a, b) = (points[from], points[to]);
            let along = b - a;
            let length = along.norm_squared();
            // Of the points between, that farthest from the line, times the line's length.
            let (mut most, mut split) = (0.0, None);
            let mut k = (from + 1) % count;
            while k != to {
                let p = points[k];
                let projection = (p - a).dot(&along);
                let distance = if projection < 0.0 {
                    (p - a).norm_squared() * length
                } else if projection > length {
                    (p - b).norm_squared() * length
                } else {
                    cross(along, p - a).powi(2)
                };
                if distance > most {
                    (most, split) = (distance, Some(k));
                }
                k = (k + 1) % count;
            }
            match split.filter(|_| most > tolerance * length) {
                Some(split) => open.extend([(split, to), (from, split)]),
                None => out.push(a),
            }
        }
    }
    drop_straight(&mut out, tolerance);
    out
}

/// Drops corners that are almost none.
fn drop_straight(polygon: &mut Vec<Vector2<f64>>, tolerance: f64) {
    let count = polygon.len();
    let mut left = count;
    let mut read = count - 1;
    let mut take = |polygon: &[Vector2<f64>]| {
        let point = polygon[read];
        read = (read + 1) % count;
        point
    };
    let mut start = take(polygon);
    let mut write = 0;
    let mut point = take(polygon);
    let mut k = 0;
    while k < count && left > 2 {
        let end = take(polygon);
        let along = end - start;
        let distance = cross(point - start, along);
        if distance * distance <= 0.5 * tolerance * along.norm_squared()
            && along != Vector2::zeros()
            && (point - start).dot(&(end - point)) >= 0.0
        {
            left -= 1;
            start = end;
            polygon[write] = end;
            point = take(polygon);
            k += 1;
        } else {
            start = point;
            polygon[write] = point;
            point = end;
        }
        write = (write + 1) % count;
        k += 1;
    }
    polygon.truncate(left);
}

/// The pixels of a polygon in an image, with its outline.
pub(super) struct Region {
    /// The part of the image around it.
    left: usize,
    top: usize,
    width: usize,
    inside: Vec<bool>,
}

impl Region {
    /// Of a convex polygon, in pixels. `None` if it is outside of the image.
    pub fn convex(corners: &[[i64; 2]], (width, height): (usize, usize)) -> Option<Self> {
        let range = |axis: usize, size: usize| {
            let values = corners.iter().map(|c| c[axis]);
            let (low, high) = (values.clone().min()?, values.max()?);
            let (low, high) = (low.max(0), high.min(size as i64 - 1));
            (low <= high).then_some((low, high))
        };
        // The outline is followed also outside, so not too far.
        let far = 16 * width.max(height) as i64;
        if corners.iter().flatten().any(|v| v.abs() > far) {
            return None;
        }
        let ((left, right), (top, bottom)) = (range(0, width)?, range(1, height)?);
        let columns = (right - left + 1) as usize;
        let mut region = Self {
            left: left as usize,
            top: top as usize,
            width: columns,
            inside: vec![false; columns * (bottom - top + 1) as usize],
        };
        let last = corners.len() - 1;
        for k in 0..corners.len() {
            region.line(corners[if k == 0 { last } else { k - 1 }], corners[k]);
        }
        if corners.len() > 2 {
            region.fill(corners);
        }
        Some(region)
    }

    fn row(&mut self, y: i64, from: i64, to: i64) {
        let rows = (self.inside.len() / self.width) as i64;
        let y = y - self.top as i64;
        let (from, to) = (from - self.left as i64, to - self.left as i64);
        let (from, to) = (from.max(0), to.min(self.width as i64 - 1));
        if (0..rows).contains(&y) && from <= to {
            let start = y as usize * self.width;
            self.inside[start + from as usize..=start + to as usize].fill(true);
        }
    }

    /// Bresenham's line, always drawn from left to right.
    fn line(&mut self, a: [i64; 2], b: [i64; 2]) {
        let (a, b) = if b[0] < a[0] { (b, a) } else { (a, b) };
        let (wide, high) = (b[0] - a[0], (b[1] - a[1]).abs());
        let down = if b[1] < a[1] { -1 } else { 1 };
        let steep = high > wide;
        let (long, short) = if steep { (high, wide) } else { (wide, high) };
        let [mut x, mut y] = a;
        let mut error = long - 2 * short;
        for _ in 0..=long {
            self.row(y, x, x);
            let aside = error < 0;
            error += if aside { 2 * long } else { 0 } - 2 * short;
            if steep {
                y += down;
                x += i64::from(aside);
            } else {
                x += 1;
                y += if aside { down } else { 0 };
            }
        }
    }

    /// Fills the rows between the two edges down from the topmost corner.
    fn fill(&mut self, corners: &[[i64; 2]]) {
        const ONE: i64 = 1 << 16;
        struct Edge {
            corner: usize,
            step: usize,
            x: i64,
            slope: i64,
            end: i64,
        }
        let count = corners.len();
        let topmost = (0..count).min_by_key(|&k| corners[k][1]).unwrap_or(0);
        let bottom = corners.iter().map(|c| c[1]).max().unwrap_or(0);
        let mut y = corners[topmost][1];
        let mut left = count;
        let mut edges = [1, count - 1].map(|step| Edge {
            corner: topmost,
            step,
            x: -ONE,
            slope: 0,
            end: y,
        });
        while y <= bottom {
            for edge in &mut edges {
                if y < edge.end {
                    continue;
                }
                let mut from = edge.corner;
                let mut finished = true;
                while left > 0 {
                    left -= 1;
                    let to = (from + edge.step) % count;
                    let end = corners[to][1];
                    if end > y {
                        let (a, b) = (corners[from][0] * ONE, corners[to][0] * ONE);
                        edge.end = end;
                        edge.slope = ((b - a) * 2 + (end - y)) / (2 * (end - y));
                        edge.x = a;
                        edge.corner = to;
                        finished = false;
                        break;
                    }
                    from = to;
                }
                if finished {
                    return;
                }
            }
            let [a, b] = [edges[0].x, edges[1].x];
            let pixel = |x: i64| (x + ONE / 2) >> 16;
            self.row(y, pixel(a.min(b)), pixel(a.max(b)));
            for edge in &mut edges {
                edge.x += edge.slope;
            }
            y += 1;
        }
    }

    /// Columns and rows of the pixels.
    pub fn pixels(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (self.inside.iter().enumerate())
            .filter(|(_, inside)| **inside)
            .map(|(k, _)| (self.left + k % self.width, self.top + k / self.width))
    }
}
