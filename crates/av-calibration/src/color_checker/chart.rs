//! The charts that can be found, and how their patches are laid out.

use std::str::FromStr;

use nalgebra::Vector2;

use super::patches::{CLASSIC, DIGITAL_SG, Patch, VINYL};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartKind {
    /// The classic chart after Macbeth, of 24 patches.
    Classic,
    /// The Digital SG, of 140 patches.
    DigitalSg,
    /// DKK's chart, of 12 patches below 6 larger ones.
    Vinyl,
}

impl FromStr for ChartKind {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name.to_ascii_lowercase().as_str() {
            "mcc24" => Ok(Self::Classic),
            "sg140" => Ok(Self::DigitalSg),
            "vinyl18" => Ok(Self::Vinyl),
            _ => Err("expected mcc24, sg140 or vinyl18".to_owned()),
        }
    }
}

/// Where a patch is on the chart.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    pub center: Vector2<f64>,
    pub size: Vector2<f64>,
}

impl Cell {
    /// The corners of the cell scaled around its center, from the top left one clockwise.
    pub fn corners(&self, scale: f64) -> [Vector2<f64>; 4] {
        let half = self.size * (scale / 2.0);
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| self.center + Vector2::new(x * half.x, y * half.y))
    }
}

impl ChartKind {
    /// The kind with this many patches.
    pub fn of_patches(count: usize) -> Option<Self> {
        [Self::Classic, Self::DigitalSg, Self::Vinyl]
            .into_iter()
            .find(|kind| kind.patches().len() == count)
    }

    pub(super) fn patches(self) -> &'static [Patch] {
        match self {
            Self::Classic => &CLASSIC,
            Self::DigitalSg => &DIGITAL_SG,
            Self::Vinyl => &VINYL,
        }
    }

    pub fn columns(self) -> usize {
        match self {
            Self::Classic | Self::Vinyl => 6,
            Self::DigitalSg => 14,
        }
    }

    pub fn rows(self) -> usize {
        self.patches().len() / self.columns()
    }

    /// Width and height, in a unit of which a classic patch has 2.5.
    pub(super) fn size(self) -> Vector2<f64> {
        match self {
            Self::Classic => Vector2::new(16.75, 11.25),
            Self::DigitalSg => Vector2::new(38.75, 27.75),
            Self::Vinyl => Vector2::new(18.25, 12.5),
        }
    }

    /// The corners of the chart, from the top left one clockwise.
    pub(super) fn corners(self) -> [Vector2<f64>; 4] {
        let (x, y) = (self.size().x, self.size().y);
        [(0.0, 0.0), (x, 0.0), (x, y), (0.0, y)].map(|(x, y)| Vector2::new(x, y))
    }

    /// The patches' places, row by row.
    pub(super) fn cells(self) -> Vec<Cell> {
        let cell = |row: usize, column: usize| {
            let at = |index: usize| 1.5 + 2.75 * index as f64;
            match self {
                Self::Classic | Self::DigitalSg => Cell {
                    center: Vector2::new(at(column), at(row)),
                    size: Vector2::new(2.5, 2.5),
                },
                Self::Vinyl => Cell {
                    center: Vector2::new(1.625 + 3.0 * column as f64, [3.25, 7.875, 10.875][row]),
                    size: Vector2::new(2.75, if row == 0 { 6.0 } else { 2.75 }),
                },
            }
        };
        (0..self.rows())
            .flat_map(|row| (0..self.columns()).map(move |column| cell(row, column)))
            .collect()
    }

    /// The patch of a middle gray, and the linear value it should have.
    pub(super) fn gray(self) -> (usize, f64) {
        match self {
            // Upstream takes this one from the patch's sRGB value.
            Self::Classic => (21, av_image::to_linear_f64(122.0 / 255.0)),
            Self::DigitalSg => (28, luminance(DIGITAL_SG[28].lab[0])),
            Self::Vinyl => (3, luminance(VINYL[3].lab[0])),
        }
    }
}

/// The luminance of a lightness (L*) above 8.
fn luminance(lightness: f64) -> f64 {
    ((lightness + 16.0) / 116.0).powi(3)
}
