//! Color checkers: charts of patches with known colors. Finds them in images, and corrects the
//! colors of images by them.

mod chart;
mod contours;
mod correct;
mod file;
mod geometry;
mod patches;
mod prepare;
mod search;
#[cfg(test)]
mod tests;

pub use chart::ChartKind;
pub use correct::{Correction, Method, correction};
pub use file::{Error, read, write};

use nalgebra::{Matrix3, Vector2};

use contours::Region;

/// The unit upstream gives the places on the ideal chart in.
const UNIT: f64 = 100.0;

/// A chart that was found in an image.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checker {
    pub body_serial_number: String,
    pub lens_serial_number: String,
    pub image: String,
    /// Empty for an image that is in no scene.
    pub view: String,
    /// The corners in the image, from that at the first patch on along the first row.
    pub corners: [[f64; 2]; 4],
    /// Maps places on the ideal chart, 1675 by 1125 for the classic one, to the image.
    pub transform: [[f64; 3]; 3],
    /// The mean of each patch in sRGB, row by row.
    pub colors: Vec<[f64; 3]>,
}

fn srgb_to_linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// How far the patches may be from the chart's colors after the best correction (CIEDE2000).
/// Charts are about 1 off, other things 20 and more.
const MISFIT: f64 = 10.0;

/// The charts of a kind in an image in sRGB, the clearest first, at most this many. Those with
/// a patch outside of the image are left out, and what has other colors: the search looks at
/// them only roughly.
pub fn detect(
    pixels: &[[f32; 4]],
    size: (usize, usize),
    kind: ChartKind,
    most: usize,
) -> Vec<Checker> {
    assert_eq!(pixels.len(), size.0 * size.1);
    (search::search(pixels, size, kind).iter())
        .filter_map(|found| {
            let corners = found.corners.map(|c| [c.x, c.y]);
            let checker = measure(pixels, size, kind, corners)?;
            let fits = correction(&[(&checker, 1.0)], Method::Full);
            let problem = match fits {
                Ok(fit) if fit.off.is_none_or(|off| off < MISFIT) => return Some(checker),
                Ok(_) => "its colors are not those of the chart".to_owned(),
                Err(reason) => reason,
            };
            let [x, y] = corners[0].map(f64::round);
            tracing::warn!("What looks like a color checker at {x}, {y} is left out: {problem}");
            None
        })
        .take(most)
        .collect()
}

/// Reads the colors of a chart with these corners. `None` if a patch is not in the image.
fn measure(
    pixels: &[[f32; 4]],
    size: (usize, usize),
    kind: ChartKind,
    corners: [[f64; 2]; 4],
) -> Option<Checker> {
    let transform = geometry::between(
        &kind.corners().map(|c| c * UNIT),
        &corners.map(|[x, y]| Vector2::new(x, y)),
    )?;
    let colors: Option<Vec<[f64; 3]>> = (outlines(kind, &transform).iter())
        .map(|outline| {
            let region = Region::convex(outline, size)?;
            let (mut sum, mut count) = ([0.0; 3], 0.0);
            for (x, y) in region.pixels() {
                for (sum, v) in sum.iter_mut().zip(pixels[y * size.0 + x]) {
                    *sum += f64::from(v);
                }
                count += 1.0;
            }
            Some(sum.map(|v| v / count))
        })
        .collect();
    let row = |r: usize| [0, 1, 2].map(|c| transform[(r, c)]);
    Some(Checker {
        corners,
        transform: [row(0), row(1), row(2)],
        colors: colors?,
        ..Checker::default()
    })
}

/// The middle quarters of the patches, where they are measured, in whole pixels.
fn outlines(kind: ChartKind, transform: &Matrix3<f64>) -> Vec<[[i64; 2]; 4]> {
    // With single precision and cut to whole numbers as upstream does it.
    let transform = transform.cast::<f32>();
    let corner = |c: Vector2<f64>| {
        let c = (c * UNIT).map(f64::round_ties_even).cast::<f32>();
        let c = transform * c.push(1.0);
        [(c.x / c.z) as i64, (c.y / c.z) as i64]
    };
    (kind.cells().iter())
        .map(|cell| cell.corners(0.5).map(corner))
        .collect()
}

impl Checker {
    /// The outline of the chart and those of the parts of the patches that are measured.
    pub fn outlines(&self) -> Vec<[[f64; 2]; 4]> {
        let transform = Matrix3::from_fn(|r, c| self.transform[r][c]);
        let kind = ChartKind::of_patches(self.colors.len());
        let cells = kind
            .into_iter()
            .flat_map(ChartKind::cells)
            .map(|cell| (cell.corners(0.5)).map(|c| geometry::apply(&transform, c * UNIT).into()));
        std::iter::once(self.corners).chain(cells).collect()
    }

    /// How well it can be measured: its part of an image of this size, and less if it is not
    /// seen from the front.
    pub fn weight(&self, (width, height): (u64, u64)) -> f64 {
        let corners = self.corners.map(|[x, y]| Vector2::new(x, y));
        let (a, b) = (corners[2] - corners[0], corners[3] - corners[1]);
        let area = (a.x * b.y - a.y * b.x).abs() / 2.0;
        let skew: f64 = (0..4)
            .map(|k| {
                let side = |k: usize| corners[(k + 1) % 4] - corners[k % 4];
                let (a, b) = (side(k), side(k + 1));
                (a.dot(&b) / (a.norm() * b.norm())).abs()
            })
            .sum::<f64>()
            / 4.0;
        area * (1.0 - skew) / (width as f64 * height as f64)
    }
}
