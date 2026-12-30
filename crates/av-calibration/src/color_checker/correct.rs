//! What to do to the colors of an image so that a chart in it gets the colors it should have.
//!
//! The full correction is OpenCV's `ccm` module as upstream uses it: a matrix that makes the sum
//! of the squared differences least, as the formula CIEDE2000 has them, found with the downhill
//! simplex method from the least squares solution on.

use std::f64::consts::PI;
use std::str::FromStr;

use nalgebra::{DMatrix, Matrix3, RowVector3, Vector3};

use super::{ChartKind, Checker};
use av_image::to_linear_f64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// One gain for all channels, by the patch of middle gray.
    Luminance,
    /// One for each.
    WhiteBalance,
    /// A matrix, by all patches.
    Full,
}

impl FromStr for Method {
    type Err = ();

    fn from_str(name: &str) -> Result<Self, ()> {
        match name.to_ascii_lowercase().as_str() {
            "luminance" => Ok(Self::Luminance),
            "whitebalance" => Ok(Self::WhiteBalance),
            "full" => Ok(Self::Full),
            _ => Err(()),
        }
    }
}

/// A change of linear colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Correction {
    /// Colors are rows, to the left of it.
    pub matrix: Matrix3<f64>,
    /// How far the patches still are from the chart's colors, if all were looked at (CIEDE2000).
    pub off: Option<f64>,
}

impl Correction {
    /// Leaves alpha as it is.
    pub fn apply(&self, [r, g, b, a]: [f32; 4]) -> [f32; 4] {
        let color = RowVector3::new(f64::from(r), f64::from(g), f64::from(b)) * self.matrix;
        [color.x as f32, color.y as f32, color.z as f32, a]
    }
}

/// The correction by one chart, or by the weighted mean of several of the same kind.
pub fn correction(checkers: &[(&Checker, f64)], method: Method) -> Result<Correction, String> {
    let (first, _) = checkers.first().ok_or("there is no color checker")?;
    let count = first.colors.len();
    let kind = ChartKind::of_patches(count).ok_or("no chart has as many patches")?;
    if checkers.iter().any(|(c, _)| c.colors.len() != count) {
        return Err("the color checkers are of different kinds".to_owned());
    }
    let total: f64 = checkers.iter().map(|(_, weight)| weight).sum();
    if !(total.is_finite() && total > 0.0) {
        return Err("the color checkers have no area".to_owned());
    }
    let colors: Vec<RowVector3<f64>> = (0..count)
        .map(|k| {
            let linear = |c: &Checker| RowVector3::from(c.colors[k].map(to_linear_f64));
            let sum: RowVector3<f64> = checkers.iter().map(|(c, w)| linear(c) * *w).sum();
            sum / total
        })
        .collect();

    let (gray, target) = kind.gray();
    let gray = colors[gray];
    let gains = match method {
        Method::Luminance => {
            let luminance = gray.dot(&RowVector3::new(0.2126, 0.7152, 0.0722));
            Vector3::repeat(target / luminance)
        }
        Method::WhiteBalance => gray.transpose().map(|v| target / v),
        Method::Full => {
            let reference: Vec<Vector3<f64>> = kind
                .patches()
                .iter()
                .map(|p| Vector3::from(p.lab))
                .collect();
            let (matrix, off) = fit(&colors, &reference)?;
            let off = Some(off);
            return Ok(Correction { matrix, off });
        }
    };
    if !gains.iter().all(|v| v.is_finite() && *v > 0.0) {
        return Err("the gray patch is black".to_owned());
    }
    Ok(Correction {
        matrix: Matrix3::from_diagonal(&gains),
        off: None,
    })
}

/// The whites of the illuminants, for an observer of 2 degrees.
const D50: Vector3<f64> = Vector3::new(0.9642119944211994, 1.0, 0.8251882845188288);
const D65: Vector3<f64> = Vector3::new(0.95047, 1.0, 1.08883);

/// From linear sRGB to CIE XYZ, by the places of the primaries and the white.
fn srgb_to_xyz() -> Matrix3<f64> {
    let primaries = [(0.64, 0.33), (0.3, 0.6), (0.15, 0.06)]
        .map(|(x, y): (f64, f64)| Vector3::new(x / y, 1.0, (1.0 - x - y) / y));
    let primaries = Matrix3::from_columns(&primaries);
    let amounts = primaries.try_inverse().expect("they are no line") * D65;
    primaries * Matrix3::from_diagonal(&amounts)
}

/// Bradford's adaptation of what is seen in one light to another.
fn adaptation(from: Vector3<f64>, to: Vector3<f64>) -> Matrix3<f64> {
    let cones = Matrix3::new(
        0.8951, 0.2664, -0.1614, //
        -0.7502, 1.7135, 0.0367, //
        0.0389, -0.0685, 1.0296,
    );
    let gains = (cones * to).component_div(&(cones * from));
    cones.try_inverse().expect("has one") * Matrix3::from_diagonal(&gains) * cones
}

const EDGE: f64 = 6.0 / 29.0;
const SLOPE: f64 = 841.0 / 108.0;
const START: f64 = 4.0 / 29.0;

fn xyz_to_lab(xyz: Vector3<f64>, white: Vector3<f64>) -> Vector3<f64> {
    let [x, y, z] = xyz.component_div(&white).into();
    let f = |t: f64| {
        if t > EDGE.powi(3) {
            t.cbrt()
        } else {
            SLOPE * t + START
        }
    };
    let (x, y, z) = (f(x), f(y), f(z));
    Vector3::new(116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
}

fn lab_to_xyz(lab: Vector3<f64>, white: Vector3<f64>) -> Vector3<f64> {
    let f = |t: f64| {
        if t > EDGE {
            t.powi(3)
        } else {
            (t - START) / SLOPE
        }
    };
    let light = (lab.x + 16.0) / 116.0;
    Vector3::new(f(light + lab.y / 500.0), f(light), f(light - lab.z / 200.0)).component_mul(&white)
}

/// The matrix that brings linear colors closest to references in CIE L*a*b* for D50, and how far
/// they still are.
fn fit(
    colors: &[RowVector3<f64>],
    reference: &[Vector3<f64>],
) -> Result<(Matrix3<f64>, f64), String> {
    let to_xyz = srgb_to_xyz();
    let from_xyz = to_xyz.try_inverse().expect("has one");
    let adapt = adaptation(D50, D65);
    // Not those that may be cut off.
    let usable: Vec<(RowVector3<f64>, Vector3<f64>)> = (colors.iter().zip(reference))
        .filter(|(color, _)| color.iter().all(|v| (0.0..=0.98).contains(v)))
        .map(|(&color, &lab)| (color, adapt * lab_to_xyz(lab, D50)))
        .collect();
    if usable.len() < 4 {
        return Err(format!(
            "only {} of its {} patches are not overexposed",
            usable.len(),
            colors.len()
        ));
    }
    let a = DMatrix::from_fn(usable.len(), 3, |r, c| usable[r].0[c]);
    let wanted: Vec<Vector3<f64>> = usable.iter().map(|(_, xyz)| from_xyz * xyz).collect();
    let b = DMatrix::from_fn(usable.len(), 3, |r, c| wanted[r][c]);
    let start = a.svd(true, true).solve(&b, 1e-12)?;
    let start: [f64; 9] = std::array::from_fn(|k| start[(k / 3, k % 3)]);

    let references: Vec<Vector3<f64>> = usable
        .iter()
        .map(|(_, xyz)| xyz_to_lab(*xyz, D65))
        .collect();
    let loss = |matrix: &[f64; 9]| -> f64 {
        let matrix = to_xyz * Matrix3::from_row_slice(matrix).transpose();
        (usable.iter().zip(&references))
            .map(|((color, _), reference)| {
                let lab = xyz_to_lab(matrix * color.transpose(), D65);
                difference(lab, *reference).powi(2)
            })
            .sum()
    };
    let (matrix, loss) = minimize(loss, start);
    if !loss.is_finite() {
        return Err("no matrix fits its colors".to_owned());
    }
    let off = (loss / usable.len() as f64).sqrt();
    Ok((Matrix3::from_row_slice(&matrix), off))
}

/// The difference of two colors in CIE L*a*b* after CIEDE2000.
fn difference(one: Vector3<f64>, two: Vector3<f64>) -> f64 {
    let chroma = |a: f64, b: f64| (a * a + b * b).sqrt();
    let power = |c: f64| (c.powi(7) / (c.powi(7) + 25f64.powi(7))).sqrt();
    let mean = (chroma(one.y, one.z) + chroma(two.y, two.z)) / 2.0;
    let stretch = 1.0 + (1.0 - power(mean)) / 2.0;
    let (a1, a2) = (one.y * stretch, two.y * stretch);
    let (c1, c2) = (chroma(a1, one.z), chroma(a2, two.z));
    let hue = |a: f64, b: f64, c: f64| {
        if c == 0.0 {
            0.0
        } else {
            b.atan2(a).rem_euclid(2.0 * PI)
        }
    };
    let (h1, h2) = (hue(a1, one.z, c1), hue(a2, two.z, c2));
    let apart = h2 - h1;
    let turn = if apart.abs() <= PI {
        apart
    } else if apart <= 0.0 {
        apart + 2.0 * PI
    } else {
        apart - 2.0 * PI
    };
    let sum = h1 + h2;
    let hue = if c1 == 0.0 || c2 == 0.0 {
        sum
    } else if apart.abs() <= PI {
        sum / 2.0
    } else if sum < 2.0 * PI {
        (sum + 2.0 * PI) / 2.0
    } else {
        (sum - 2.0 * PI) / 2.0
    };
    let chroma = (c1 + c2) / 2.0;
    let light = ((one.x + two.x) / 2.0 - 50.0).powi(2);
    let t = 1.0 - 0.17 * (hue - 30f64.to_radians()).cos()
        + 0.24 * (2.0 * hue).cos()
        + 0.32 * (3.0 * hue + 6f64.to_radians()).cos()
        - 0.2 * (4.0 * hue - 63f64.to_radians()).cos();
    let lightness = (two.x - one.x) / (1.0 + 0.015 * light / (20.0 + light).sqrt());
    let saturation = (c2 - c1) / (1.0 + 0.045 * chroma);
    let hues = 2.0 * (c1 * c2).sqrt() * (turn / 2.0).sin() / (1.0 + 0.015 * chroma * t);
    let blue = ((hue - 275f64.to_radians()) / 25f64.to_radians()).powi(2);
    let rotation = -(60f64.to_radians() * (-blue).exp()).sin() * 2.0 * power(chroma);
    let squared = lightness * lightness
        + saturation * saturation
        + hues * hues
        + rotation * saturation * hues;
    squared.max(0.0).sqrt()
}

/// When to stop: the simplex is as small, or its values are as close.
const PRECISION: f64 = 1e-4;
const MOST_CALLS: usize = 5000;

/// OpenCV's `DownhillSolver`, with steps of 1.
fn minimize<const N: usize>(f: impl Fn(&[f64; N]) -> f64, start: [f64; N]) -> ([f64; N], f64) {
    let mut points: Vec<[f64; N]> = vec![start; N + 1];
    points[0].iter_mut().for_each(|v| *v -= 0.5);
    for k in 0..N {
        points[k + 1][k] += 0.5;
    }
    let mut values: Vec<f64> = points.iter().map(&f).collect();
    let mut calls = N + 1;
    loop {
        // The best, the worst and the one before the worst.
        let mut best = 0;
        let (mut worst, mut second) = if values[0] > values[1] {
            (0, 1)
        } else {
            (1, 0)
        };
        for (k, &v) in values.iter().enumerate() {
            if v <= values[best] {
                best = k;
            }
            if v > values[worst] {
                second = worst;
                worst = k;
            } else if v > values[second] && k != worst {
                second = k;
            }
        }
        if best == second || best == worst {
            let other = (0..=N).find(|&k| values[k] == values[best] && k != worst && k != second);
            best = other.unwrap_or(best);
        }
        let spread = |k: usize| {
            let along = points.iter().map(|p| p[k]);
            along.clone().fold(f64::MIN, f64::max) - along.fold(f64::MAX, f64::min)
        };
        let range = (0..N).map(spread).fold(0.0, f64::max);
        let close = (values[worst] - values[best]).abs() <= PRECISION;
        let broken = values.iter().any(|v| !v.is_finite());
        if range <= PRECISION || close || calls >= MOST_CALLS || broken {
            return (points[best], if broken { f64::NAN } else { values[best] });
        }

        let sums: [f64; N] = std::array::from_fn(|c| points.iter().map(|p| p[c]).sum());
        // The worst point moved through the middle of the others, or towards it.
        let moved = |by: f64| -> [f64; N] {
            let middle = (1.0 - by) / N as f64;
            std::array::from_fn(|c| sums[c] * middle - points[worst][c] * (middle - by))
        };
        let mut point = moved(-1.0);
        let mut value = f(&point);
        calls += 1;
        if value < values[second] {
            if value < values[best] {
                let farther = moved(-2.0);
                let better = f(&farther);
                calls += 1;
                if better < value {
                    (point, value) = (farther, better);
                }
            }
            (points[worst], values[worst]) = (point, value);
            continue;
        }
        let point = moved(0.5);
        let value = f(&point);
        calls += 1;
        if value < values[worst] {
            (points[worst], values[worst]) = (point, value);
            continue;
        }
        // All towards the best.
        let goal = points[best];
        for k in (0..=N).filter(|&k| k != best) {
            points[k] = std::array::from_fn(|c| 0.5 * (points[k][c] + goal[c]));
            values[k] = f(&points[k]);
        }
        calls += N;
    }
}
