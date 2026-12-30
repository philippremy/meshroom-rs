//! Dense optical flow: OpenCV's DeepFlow, which upstream uses. It refines a flow from the
//! coarsest to the finest of many scales; at each one it solves for the flow that keeps
//! brightness and gradients the same and is smooth (Brox et al. 2004, without matching).

/// By how much each scale is smaller than the one before.
const DOWNSCALE: f32 = 0.95;
/// No scale has a side of this many pixels or fewer.
const MIN_SIDE: usize = 25;
const MAX_SCALES: usize = 200;
/// Of the Gaussian that smooths the images first, with a kernel of three pixels.
const SIGMA: f64 = 0.6;
/// The weights of smoothness, of the same brightness and of the same gradients.
const ALPHA: f32 = 4.0;
const DELTA: f32 = 0.5 / 3.0;
const GAMMA: f32 = 5.0 / 3.0;
const FIXED_POINT_ITERATIONS: usize = 5;
const SOLVER_ITERATIONS: usize = 25;
/// Over-relaxation of the solver.
const OMEGA: f32 = 1.6;
/// Keep the normalisation and the penalties from dividing by zero.
const ZETA_SQUARED: f32 = 0.1 * 0.1;
const EPSILON_SQUARED: f32 = 0.001 * 0.001;

/// An image of one channel, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

impl Plane {
    fn zeros(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            values: vec![0.0; width * height],
        }
    }

    fn row(&self, y: usize) -> &[f32] {
        &self.values[y * self.width..][..self.width]
    }

    /// Row by row from the rows above, here and below, with those at the border repeated.
    fn by_rows(&self, f: impl Fn([&[f32]; 3], &mut [f32])) -> Self {
        let mut out = Self::zeros(self.width, self.height);
        for (y, row) in out.values.chunks_mut(self.width).enumerate() {
            let below = (y + 1).min(self.height - 1);
            f(
                [self.row(y.saturating_sub(1)), self.row(y), self.row(below)],
                row,
            );
        }
        out
    }

    /// The difference of each pixel's right and left neighbour.
    fn by_x(&self) -> Self {
        let last = self.width - 1;
        self.by_rows(|[_, here, _], out| {
            for (x, out) in out.iter_mut().enumerate() {
                *out = here[(x + 1).min(last)] - here[x.saturating_sub(1)];
            }
        })
    }

    /// The difference of each pixel's lower and upper neighbour.
    fn by_y(&self) -> Self {
        self.by_rows(|[above, _, below], out| {
            for ((out, above), below) in out.iter_mut().zip(above).zip(below) {
                *out = below - above;
            }
        })
    }

    fn smoothed(&self) -> Self {
        let side = (-0.5 / (SIGMA * SIGMA)).exp();
        let (side, center) = (
            (side / (1.0 + 2.0 * side)) as f32,
            (1.0 / (1.0 + 2.0 * side)) as f32,
        );
        // Mirrored at the border, without the outermost pixel twice.
        let mirrored = |k: usize, count: usize| {
            let before = if k == 0 { 1.min(count - 1) } else { k - 1 };
            let after = if k + 1 < count {
                k + 1
            } else {
                count.saturating_sub(2)
            };
            (before, after)
        };
        let (width, height) = (self.width, self.height);
        let mut across = Self::zeros(width, height);
        for (y, row) in across.values.chunks_mut(width).enumerate() {
            let here = self.row(y);
            for (x, out) in row.iter_mut().enumerate() {
                let (a, b) = mirrored(x, width);
                *out = here[x] * center + (here[a] + here[b]) * side;
            }
        }
        let mut out = Self::zeros(width, height);
        for (y, row) in out.values.chunks_mut(width).enumerate() {
            let (a, b) = mirrored(y, height);
            let (above, here, below) = (across.row(a), across.row(y), across.row(b));
            for (x, out) in row.iter_mut().enumerate() {
                *out = here[x] * center + (above[x] + below[x]) * side;
            }
        }
        out
    }

    fn resized(&self, width: usize, height: usize) -> Self {
        // For each new pixel, the two old ones it lies between and the share of the second.
        let places = |old: usize, new: usize| -> Vec<(usize, usize, f32)> {
            let scale = old as f64 / new as f64;
            (0..new)
                .map(|k| {
                    let at = ((k as f64 + 0.5) * scale - 0.5) as f32;
                    let first = at.floor();
                    if first < 0.0 {
                        (0, 0, 0.0)
                    } else if first as usize >= old - 1 {
                        (old - 1, old - 1, 0.0)
                    } else {
                        (first as usize, first as usize + 1, at - first)
                    }
                })
                .collect()
        };
        let columns = places(self.width, width);
        let across = |y: usize| -> Vec<f32> {
            let row = self.row(y);
            (columns.iter())
                .map(|&(a, b, share)| row[a] * (1.0 - share) + row[b] * share)
                .collect()
        };
        let mut out = Self::zeros(width, height);
        let rows = places(self.height, height);
        for (row, (a, b, share)) in out.values.chunks_mut(width).zip(rows) {
            let (above, below) = (across(a), across(b));
            for ((out, a), b) in row.iter_mut().zip(above).zip(below) {
                *out = a * (1.0 - share) + b * share;
            }
        }
        out
    }

    /// The image taken from where the flow leads; what lies outside is as the border.
    fn warped(&self, u: &Self, v: &Self) -> Self {
        let mut out = Self::zeros(self.width, self.height);
        let place = |at: f32, count: usize| {
            let at = at.clamp(0.0, (count - 1) as f32);
            let first = (at as usize).min(count.saturating_sub(2));
            (first, (first + 1).min(count - 1), at - first as f32)
        };
        for (y, out) in out.values.chunks_mut(self.width).enumerate() {
            let (u, v) = (u.row(y), v.row(y));
            for (x, out) in out.iter_mut().enumerate() {
                let (x0, x1, fx) = place(x as f32 + u[x], self.width);
                let (y0, y1, fy) = place(y as f32 + v[x], self.height);
                let (above, below) = (self.row(y0), self.row(y1));
                let above = above[x0] * (1.0 - fx) + above[x1] * fx;
                let below = below[x0] * (1.0 - fx) + below[x1] * fx;
                *out = above * (1.0 - fy) + below * fy;
            }
        }
        out
    }

    fn zip(&self, other: &Self, f: impl Fn(f32, f32) -> f32) -> Self {
        Self {
            values: (self.values.iter().zip(&other.values))
                .map(|(&a, &b)| f(a, b))
                .collect(),
            ..*self
        }
    }
}

/// A plane split like a chessboard: a pixel's four neighbours are all of the other colour, so
/// one colour is solved for at a time, many pixels at once. Both colours have a border of one.
/// The pixel `(x, y)` is of colour `(x + y) % 2`, at `x / 2 + 1` of its colour's row `y + 1`.
struct Board {
    stride: usize,
    colors: [Vec<f32>; 2],
}

/// The size of the plane a board is of.
#[derive(Clone, Copy)]
struct Size {
    width: usize,
    height: usize,
}

impl Size {
    fn stride(self) -> usize {
        self.width.div_ceil(2) + 2
    }

    /// Of a row, how many pixels are of a colour, whether they start one further right, and
    /// whether the row's last pixel is one of them.
    fn row(self, color: usize, y: usize) -> (usize, usize, bool) {
        let shift = (color + y) % 2;
        let count = (self.width + 1 - shift) / 2;
        (count, shift, (self.width - 1) % 2 == shift)
    }
}

impl Board {
    fn zeros(size: Size) -> Self {
        let length = size.stride() * (size.height + 2);
        Self {
            stride: size.stride(),
            colors: [vec![0.0; length], vec![0.0; length]],
        }
    }

    fn split(plane: &Plane) -> Self {
        let size = Size {
            width: plane.width,
            height: plane.height,
        };
        let mut board = Self::zeros(size);
        for (y, row) in plane.values.chunks(plane.width).enumerate() {
            let start = (y + 1) * board.stride + 1;
            for (x, &value) in row.iter().enumerate() {
                board.colors[(x + y) % 2][start + x / 2] = value;
            }
        }
        board.repeat_border(size);
        board
    }

    fn join(&self, size: Size) -> Plane {
        let mut plane = Plane::zeros(size.width, size.height);
        for (y, row) in plane.values.chunks_mut(size.width).enumerate() {
            let start = (y + 1) * self.stride + 1;
            for (x, value) in row.iter_mut().enumerate() {
                *value = self.colors[(x + y) % 2][start + x / 2];
            }
        }
        plane
    }

    /// Puts the values at the right and lower border also behind it.
    fn repeat_border(&mut self, size: Size) {
        let Size { width, height } = size;
        for y in 0..height {
            let color = (width - 1 + y) % 2;
            let start = (y + 1) * self.stride + 1;
            self.colors[1 - color][start + width / 2] = self.colors[color][start + (width - 1) / 2];
        }
        let last = height * self.stride;
        let [red, black] = &mut self.colors;
        red[last + self.stride..].copy_from_slice(&black[last..last + self.stride]);
        black[last + self.stride..].copy_from_slice(&red[last..last + self.stride]);
    }

    fn sum(&mut self, a: &Self, b: &Self) {
        for ((out, a), b) in self.colors.iter_mut().zip(&a.colors).zip(&b.colors) {
            for ((out, a), b) in out.iter_mut().zip(a).zip(b) {
                *out = a + b;
            }
        }
    }

    /// A colour and the other one.
    fn pair(&mut self, color: usize) -> (&mut [f32], &mut [f32]) {
        let [red, black] = &mut self.colors;
        if color == 0 {
            (red, black)
        } else {
            (black, red)
        }
    }
}

/// The derivatives of the images: along x and y, over time, and of those along x and y again.
struct Derivatives {
    x: Board,
    y: Board,
    t: Board,
    xx: Board,
    xy: Board,
    yy: Board,
    xt: Board,
    yt: Board,
}

impl Derivatives {
    fn new(from: &Plane, to: &Plane, u: &Plane, v: &Plane) -> Self {
        let warped = to.warped(u, v);
        let mean = from.zip(&warped, |a, b| 0.5 * a + 0.5 * b);
        let t = warped.zip(from, |a, b| a - b);
        let (x, y) = (mean.by_x(), mean.by_y());
        Self {
            xx: Board::split(&x.by_x()),
            xy: Board::split(&x.by_y()),
            yy: Board::split(&y.by_y()),
            xt: Board::split(&t.by_x()),
            yt: Board::split(&t.by_y()),
            x: Board::split(&x),
            y: Board::split(&y),
            t: Board::split(&t),
        }
    }
}

/// For each pixel, two equations for the change of its flow, which its neighbours' appear in
/// with the weights of the smoothness between them.
struct System {
    size: Size,
    a11: Board,
    a12: Board,
    a22: Board,
    b1: Board,
    b2: Board,
    weights: Board,
}

impl System {
    fn new(size: Size) -> Self {
        let zeros = || Board::zeros(size);
        Self {
            size,
            a11: zeros(),
            a12: zeros(),
            a22: zeros(),
            b1: zeros(),
            b2: zeros(),
            weights: zeros(),
        }
    }

    /// Sets the equations to what the images say, for the change `du`, `dv` found so far.
    fn set_data(&mut self, images: &Derivatives, du: &Board, dv: &Board) {
        for color in 0..2 {
            let [x, y, t, xx, xy, yy, xt, yt] = [
                &images.x, &images.y, &images.t, &images.xx, &images.xy, &images.yy, &images.xt,
                &images.yt,
            ]
            .map(|board| &board.colors[color][..]);
            let count = x.len();
            let (du, dv) = (&du.colors[color][..count], &dv.colors[color][..count]);
            let a11 = &mut self.a11.colors[color][..count];
            let a12 = &mut self.a12.colors[color][..count];
            let a22 = &mut self.a22.colors[color][..count];
            let b1 = &mut self.b1.colors[color][..count];
            let b2 = &mut self.b2.colors[color][..count];
            // The border's equations are set too, and never used.
            for k in 0..count {
                let (x, y, t) = (x[k], y[k], t[k]);
                let norm = x * x + y * y + ZETA_SQUARED;
                let error = t + x * du[k] + y * dv[k];
                let weight = DELTA / 2.0 / (error * error / norm + EPSILON_SQUARED).sqrt() / norm;
                let (xx, xy, yy, xt, yt) = (xx[k], xy[k], yy[k], xt[k], yt[k]);
                let norm_x = xx * xx + xy * xy + ZETA_SQUARED;
                let norm_y = yy * yy + xy * xy + ZETA_SQUARED;
                let error_x = xt + xx * du[k] + xy * dv[k];
                let error_y = yt + xy * du[k] + yy * dv[k];
                let squared = error_x * error_x / norm_x + error_y * error_y / norm_y;
                let gradient = GAMMA / 2.0 / (squared + EPSILON_SQUARED).sqrt();
                a11[k] = weight * (x * x)
                    + ZETA_SQUARED
                    + gradient * (xx * xx / norm_x + xy * xy / norm_y);
                a12[k] = weight * (x * y) + gradient * (xx * xy / norm_x + xy * yy / norm_y);
                a22[k] = weight * (y * y)
                    + ZETA_SQUARED
                    + gradient * (xy * xy / norm_x + yy * yy / norm_y);
                b1[k] = -weight * (t * x) - gradient * (xx * xt / norm_x + xy * yt / norm_y);
                b2[k] = -weight * (t * y) - gradient * (xy * xt / norm_x + yy * yt / norm_y);
            }
        }
    }

    /// Adds that the flow is smooth: that it is the same at each pixel and those right of and
    /// below it, weighted by how different the flow found so far is there.
    fn add_smoothness(&mut self, flow: [&Board; 2], found: [&Board; 2]) {
        let stride = self.size.stride();
        for color in 0..2 {
            let other = 1 - color;
            for y in 0..self.size.height {
                let (count, shift, _) = self.size.row(color, y);
                let here = (y + 1) * stride + 1;
                let [u, v] = found.map(|board| &board.colors[color][here..][..count]);
                let [u_right, v_right] =
                    found.map(|board| &board.colors[other][here + shift..][..count]);
                let [u_below, v_below] =
                    found.map(|board| &board.colors[other][here + stride..][..count]);
                let weights = &mut self.weights.colors[color][here..][..count];
                for k in 0..count {
                    let (ux, vx) = (u_right[k] - u[k], v_right[k] - v[k]);
                    let (uy, vy) = (u_below[k] - u[k], v_below[k] - v[k]);
                    let squared = ux * ux + vx * vx + uy * uy + vy * vy;
                    weights[k] = ALPHA / 2.0 / (squared + EPSILON_SQUARED).sqrt();
                }
            }
        }
        for color in 0..2 {
            for y in 0..self.size.height {
                let (count, shift, at_border) = self.size.row(color, y);
                let here = (y + 1) * stride + 1;
                // Nothing is right of the last pixel or below the last row.
                self.link(flow, color, here, shift, count - usize::from(at_border));
                if y + 1 < self.size.height {
                    self.link(flow, color, here, stride, count);
                }
            }
        }
    }

    /// Links `count` pixels of a colour from `here` on with those of the other colour that are
    /// `to` further.
    fn link(&mut self, flow: [&Board; 2], color: usize, here: usize, to: usize, count: usize) {
        let weights = &self.weights.colors[color][here..][..count];
        let equations = [(&mut self.a11, &mut self.b1), (&mut self.a22, &mut self.b2)];
        for (flow, (a, b)) in flow.into_iter().zip(equations) {
            let own = &flow.colors[color][here..][..count];
            let next = &flow.colors[1 - color][here + to..][..count];
            let ((a, a_next), (b, b_next)) = (a.pair(color), b.pair(color));
            let (a, b) = (&mut a[here..][..count], &mut b[here..][..count]);
            let a_next = &mut a_next[here + to..][..count];
            let b_next = &mut b_next[here + to..][..count];
            for k in 0..count {
                let pull = weights[k] * (next[k] - own[k]);
                a[k] += weights[k];
                b[k] += pull;
                a_next[k] += weights[k];
                b_next[k] -= pull;
            }
        }
    }

    /// One round of over-relaxation for the pixels of a colour.
    fn relax(&self, du: &mut Board, dv: &mut Board, color: usize) {
        let stride = self.size.stride();
        let other = 1 - color;
        let (du, du_next) = du.pair(color);
        let (dv, dv_next) = dv.pair(color);
        let next_weights = &self.weights.colors[other];
        for y in 0..self.size.height {
            let (count, shift, _) = self.size.row(color, y);
            let here = (y + 1) * stride + 1;
            relax_row(
                [
                    &self.a11,
                    &self.a12,
                    &self.a22,
                    &self.b1,
                    &self.b2,
                    &self.weights,
                ]
                .map(|board| &board.colors[color][here..][..count]),
                [here + shift - 1, here - stride].map(|at| &next_weights[at..][..count]),
                [here + shift - 1, here - stride, here + shift, here + stride]
                    .map(|at| (&du_next[at..][..count], &dv_next[at..][..count])),
                &mut du[here..][..count],
                &mut dv[here..][..count],
            );
        }
    }
}

/// `next`: the change at the neighbours left, above, right and below. The weights towards the
/// first two are theirs.
fn relax_row(
    [a11, a12, a22, b1, b2, weights]: [&[f32]; 6],
    [left_weights, upper_weights]: [&[f32]; 2],
    next: [(&[f32], &[f32]); 4],
    du: &mut [f32],
    dv: &mut [f32],
) {
    let count = du.len();
    let [left, above, right, below] = next.map(|(u, v)| (&u[..count], &v[..count]));
    let (a11, a12, a22) = (&a11[..count], &a12[..count], &a22[..count]);
    let (b1, b2, weights) = (&b1[..count], &b2[..count], &weights[..count]);
    let (left_weights, upper_weights) = (&left_weights[..count], &upper_weights[..count]);
    let dv = &mut dv[..count];
    for k in 0..count {
        let (own, to_left, up) = (weights[k], left_weights[k], upper_weights[k]);
        let u = to_left * left.0[k] + own * right.0[k] + up * above.0[k] + own * below.0[k];
        let v = to_left * left.1[k] + own * right.1[k] + up * above.1[k] + own * below.1[k];
        du[k] += OMEGA * ((u + b1[k] - dv[k] * a12[k]) / a11[k] - du[k]);
        dv[k] += OMEGA * ((v + b2[k] - du[k] * a12[k]) / a22[k] - dv[k]);
    }
}

/// Improves the flow `u`, `v` between two images.
fn refine(from: &Plane, to: &Plane, u: &mut Plane, v: &mut Plane) {
    let size = Size {
        width: from.width,
        height: from.height,
    };
    let images = Derivatives::new(from, to, u, v);
    let mut system = System::new(size);
    let flow = [Board::split(u), Board::split(v)];
    let mut found = [Board::split(u), Board::split(v)];
    let (mut du, mut dv) = (Board::zeros(size), Board::zeros(size));
    for _ in 0..FIXED_POINT_ITERATIONS {
        system.set_data(&images, &du, &dv);
        system.add_smoothness([&flow[0], &flow[1]], [&found[0], &found[1]]);
        for _ in 0..SOLVER_ITERATIONS {
            system.relax(&mut du, &mut dv, 0);
            system.relax(&mut du, &mut dv, 1);
        }
        for ((found, flow), change) in found.iter_mut().zip(&flow).zip([&du, &dv]) {
            found.sum(flow, change);
            found.repeat_border(size);
        }
    }
    *u = found[0].join(size);
    *v = found[1].join(size);
}

/// The image at its own and at ever smaller scales.
fn scales(image: Plane) -> Vec<Plane> {
    let mut scales = vec![image];
    while let Some(last) = scales.last().filter(|_| scales.len() <= MAX_SCALES) {
        let smaller = |side: usize| (side as f32 * DOWNSCALE + 0.5) as usize;
        let (width, height) = (smaller(last.width), smaller(last.height));
        if width <= MIN_SIDE || height <= MIN_SIDE {
            break;
        }
        scales.push(last.resized(width, height));
    }
    scales
}

/// How far each pixel of `from` has to go to where `to` shows the same, in pixels, along x and
/// along y. The images have values from 0 to 255 and the same size.
pub fn dense_flow(from: &Plane, to: &Plane) -> [Plane; 2] {
    assert_eq!((from.width, from.height), (to.width, to.height));
    let from = scales(from.smoothed());
    let to = scales(to.smoothed());
    let smallest = from.last().expect("has the image itself");
    let mut flow = [
        Plane::zeros(smallest.width, smallest.height),
        Plane::zeros(smallest.width, smallest.height),
    ];
    for (from, to) in from.iter().zip(&to).rev() {
        for flow in &mut flow {
            if (flow.width, flow.height) != (from.width, from.height) {
                *flow = flow.resized(from.width, from.height);
                flow.values.iter_mut().for_each(|v| *v *= 1.0 / DOWNSCALE);
            }
        }
        let [u, v] = &mut flow;
        refine(from, to, u, v);
    }
    flow
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Waves, moved.
    fn waves(width: usize, height: usize, (dx, dy): (f32, f32)) -> Plane {
        let mut plane = Plane::zeros(width, height);
        for (k, value) in plane.values.iter_mut().enumerate() {
            let (x, y) = ((k % width) as f32 - dx, (k / width) as f32 - dy);
            *value = 128.0
                + 40.0 * (x * 0.21 + y * 0.05).sin()
                + 40.0 * (y * 0.17 - x * 0.03).cos()
                + 20.0 * (0.4 * x + 0.31 * y).sin();
        }
        plane
    }

    #[test]
    fn a_shift_is_found() {
        for (width, height) in [(120, 90), (121, 91)] {
            let from = waves(width, height, (0.0, 0.0));
            let to = waves(width, height, (2.5, -1.25));
            let [u, v] = dense_flow(&from, &to);
            for y in 10..height - 10 {
                for x in 10..width - 10 {
                    let found = (u.row(y)[x], v.row(y)[x]);
                    assert!(
                        (found.0 - 2.5).abs() < 0.15 && (found.1 + 1.25).abs() < 0.15,
                        "{x}, {y}: {found:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_plane_goes_through_the_board_unchanged() {
        for (width, height) in [(6, 4), (7, 5)] {
            let plane = waves(width, height, (0.0, 0.0));
            let size = Size { width, height };
            let board = Board::split(&plane);
            assert_eq!(board.join(size), plane);
            let counts: usize = (0..height)
                .flat_map(|y| [size.row(0, y).0, size.row(1, y).0])
                .sum();
            assert_eq!(counts, width * height);
        }
    }
}
