//! Turning what decoders give, brightness and color differences, into the colors of ordinary
//! images. For the systems that do not do it themselves.
#![cfg_attr(target_os = "macos", allow(dead_code))]

use crate::Frame;
use crate::turn::Turn;

/// What red, green and blue weigh in the brightness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    Bt601,
    Bt709,
    Bt2020,
}

impl Matrix {
    /// For videos that do not say it: as usual for their size.
    pub fn usual(height: usize) -> Self {
        if height < 720 {
            Self::Bt601
        } else {
            Self::Bt709
        }
    }

    /// Red's and blue's.
    fn weights(self) -> [f32; 2] {
        match self {
            Self::Bt601 => [0.299, 0.114],
            Self::Bt709 => [0.2126, 0.0722],
            Self::Bt2020 => [0.2627, 0.0593],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Ordinary,
    /// Hybrid log-gamma, as phones film HDR.
    Hlg,
    /// SMPTE ST 2084.
    Pq,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primaries {
    Bt709,
    P3,
    Bt2020,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub matrix: Matrix,
    /// Whether the values use all of their range, not 16 to 235 of 255.
    pub full_range: bool,
    pub transfer: Transfer,
    pub primaries: Primaries,
}

/// How the pixels lie in memory: a plane of brightness, then one of half its width and height
/// with the two color differences beside each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// Two bytes for each value, of which the upper 10 bits count (P010), not one (NV12).
    pub deep: bool,
    /// Bytes from one row to the next.
    pub stride: usize,
    /// Rows of the first plane, some of which may not be shown.
    pub rows: usize,
    /// What is shown: from where on, both even, and how much.
    pub start: (usize, usize),
    pub size: (usize, usize),
}

/// What macOS makes of gray in HDR, for signals in steps of 1/50, measured with
/// `VTPixelTransferSession`, so that all systems give the same images.
const HLG: [u8; 51] = [
    0, 1, 5, 11, 16, 22, 26, 31, 36, 40, 44, 48, 52, 56, 60, 64, 67, 71, 74, 78, 81, 85, 88, 91,
    94, 98, 101, 104, 108, 112, 116, 120, 125, 130, 135, 140, 145, 151, 157, 163, 170, 177, 184,
    192, 200, 208, 217, 226, 235, 245, 254,
];
const PQ: [u8; 51] = [
    0, 4, 7, 10, 14, 18, 21, 26, 30, 35, 40, 46, 52, 59, 65, 73, 81, 90, 98, 109, 119, 130, 142,
    155, 169, 184, 198, 210, 221, 230, 238, 244, 248, 251, 253, 254, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255,
];

/// Linear light from an HDR signal, 1 being the brightest.
fn light(transfer: Transfer, signal: f32) -> f32 {
    let v = signal.clamp(0.0, 1.0);
    match transfer {
        Transfer::Ordinary => v.powf(1.961),
        Transfer::Hlg if v <= 0.5 => v * v / 3.0,
        Transfer::Hlg => (((v - 0.559_910_7) / 0.178_832_77).exp() + 0.284_668_92) / 12.0,
        Transfer::Pq => {
            let p = v.powf(1.0 / 78.843_75);
            ((p - 0.835_937_5).max(0.0) / (18.851_563 - 18.6875 * p)).powf(1.0 / 0.159_301_76)
        }
    }
}

const STEPS: usize = 4096;

/// A function's values, for quick use.
struct Table(Vec<f32>);

impl Table {
    /// Of a value from 0 to 1.
    fn new(value: impl Fn(f32) -> f32) -> Self {
        let steps = (0..=STEPS).map(|k| value(k as f32 / STEPS as f32));
        Self(steps.collect())
    }

    fn at(&self, v: f32) -> f32 {
        let v = v.clamp(0.0, 1.0) * STEPS as f32;
        let k = (v as usize).min(STEPS - 1);
        self.0[k] + (self.0[k + 1] - self.0[k]) * (v - k as f32)
    }
}

/// Converts colors other than those of ordinary images.
struct Mapping {
    light: Table,
    /// By how much to brighten, by the fourth root of the light, as eyes see it.
    gain: Table,
    /// The share of the brightest channel in that light; the rest is the brightness.
    share: f32,
    matrix: [[f32; 3]; 3],
    /// Of the square root of the light.
    encoded: Table,
}

impl Mapping {
    fn new(transfer: Transfer, primaries: Primaries) -> Option<Self> {
        if transfer == Transfer::Ordinary && primaries == Primaries::Bt709 {
            return None;
        }
        // The exponents and the share fit best what macOS makes of colors.
        let (gamma, share, grays) = match transfer {
            Transfer::Ordinary => (1.961f32, 0.0, None),
            Transfer::Hlg => (2.05, 0.7, Some(&HLG)),
            Transfer::Pq => (2.4, 0.0, Some(&PQ)),
        };
        let gain = Table::new(|root| {
            let Some(grays) = grays else {
                return 1.0;
            };
            let wanted = root.powi(4).max(1e-9);
            // The signal that gives this light, by halving.
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..24 {
                let middle = (low + high) / 2.0;
                if light(transfer, middle) < wanted {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            let at = low * 50.0;
            let k = (at as usize).min(49);
            let [a, b] = [grays[k], grays[k + 1]].map(f32::from);
            ((a + (b - a) * (at - k as f32)) / 255.0).powf(gamma) / wanted
        });
        let matrix = match primaries {
            Primaries::Bt709 => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            Primaries::P3 => [
                [1.224_94, -0.224_94, 0.0],
                [-0.042_057, 1.042_057, 0.0],
                [-0.019_638, -0.078_636, 1.098_274],
            ],
            Primaries::Bt2020 => [
                [1.660_491, -0.587_641, -0.072_85],
                [-0.124_55, 1.132_9, -0.008_349],
                [-0.018_151, -0.100_579, 1.118_73],
            ],
        };
        Some(Self {
            light: Table::new(|signal| light(transfer, signal)),
            gain,
            share,
            matrix,
            encoded: Table::new(|root| (root * root).powf(1.0 / gamma)),
        })
    }

    fn apply(&self, signal: [f32; 3]) -> [f32; 3] {
        let light = signal.map(|v| self.light.at(v));
        let [r, g, b] = light;
        let brightness = 0.2627 * r + 0.678 * g + 0.0593 * b;
        let index = self.share * r.max(g).max(b) + (1.0 - self.share) * brightness;
        let gain = self.gain.at(index.sqrt().sqrt());
        self.matrix.map(|[x, y, z]| {
            let light = gain * (x * r + y * g + z * b);
            self.encoded.at(light.clamp(0.0, 1.0).sqrt())
        })
    }
}

pub struct Converter {
    colors: Colors,
    mapping: Option<Mapping>,
}

impl Converter {
    pub fn new(colors: Colors) -> Self {
        Self {
            colors,
            mapping: Mapping::new(colors.transfer, colors.primaries),
        }
    }

    /// The upright image. None if there are fewer bytes than the layout says.
    pub fn convert(&self, bytes: &[u8], layout: &Layout, turn: Turn) -> Option<Frame> {
        let Layout {
            deep,
            stride,
            rows,
            start: (left, top),
            size: (width, height),
        } = *layout;
        let wide = if deep { 2 } else { 1 };
        let (right, bottom) = (left + width, top + height);
        let needed = stride * (rows + bottom.div_ceil(2));
        let fits = right.next_multiple_of(2) * wide <= stride && bottom <= rows;
        if !fits || bytes.len() < needed || width == 0 || height == 0 {
            return None;
        }
        let value = |at: usize| {
            if deep {
                f32::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]) >> 6)
            } else {
                f32::from(bytes[at])
            }
        };
        let unit = if deep { 4.0 } else { 1.0 };
        let most = if deep { 1023.0 } else { 255.0 };
        let (black, bright, middle, vivid) = if self.colors.full_range {
            (0.0, most, 128.0 * unit, most)
        } else {
            (16.0 * unit, 219.0 * unit, 128.0 * unit, 224.0 * unit)
        };
        let [red, blue] = self.colors.matrix.weights();
        let green = 1.0 - red - blue;
        let (to_red, to_blue) = (2.0 * (1.0 - red), 2.0 * (1.0 - blue));

        // The color differences lie at the even columns, and between two rows.
        let (columns, lines) = (right.div_ceil(2), bottom.div_ceil(2));
        let difference = |x: usize, y: usize| {
            let at = stride * (rows + y) + 2 * wide * x;
            [value(at), value(at + wide)]
        };
        let mut pixels = Vec::with_capacity(width * height);
        let mut row = vec![[0.0f32; 2]; columns + 1];
        for y in top..bottom {
            let near = y / 2;
            let far = if y % 2 == 0 {
                near.saturating_sub(1)
            } else {
                (near + 1).min(lines - 1)
            };
            for (x, both) in row.iter_mut().enumerate() {
                let x = x.min(columns - 1);
                let (a, b) = (difference(x, near), difference(x, far));
                *both = [0, 1].map(|k| 0.75 * a[k] + 0.25 * b[k]);
            }
            pixels.extend((left..right).map(|x| {
                let (a, b) = (row[x / 2], row[x / 2 + x % 2]);
                let [cb, cr] = [0, 1].map(|k| ((a[k] + b[k]) / 2.0 - middle) / vivid);
                let luma = (value(stride * y + wide * x) - black) / bright;
                let (r, b) = (luma + to_red * cr, luma + to_blue * cb);
                let g = (luma - red * r - blue * b) / green;
                let rgb = match &self.mapping {
                    Some(mapping) => mapping.apply([r, g, b]),
                    None => [r, g, b],
                };
                // Rounded; what is outside goes to the nearest end.
                rgb.map(|v| (v * 255.0 + 0.5) as u8)
            }));
        }
        let ((width, height), pixels) = turn.apply((width, height), |x, y| pixels[y * width + x]);
        Some(Frame {
            width,
            height,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDINARY: Colors = Colors {
        matrix: Matrix::Bt709,
        full_range: false,
        transfer: Transfer::Ordinary,
        primaries: Primaries::Bt709,
    };

    fn one(colors: Colors, [y, cb, cr]: [u16; 3]) -> [u8; 3] {
        let bytes: Vec<u8> = [y, y, y, y, cb, cr]
            .iter()
            .flat_map(|v| (v << 6).to_le_bytes())
            .collect();
        let layout = Layout {
            deep: true,
            stride: 4,
            rows: 2,
            start: (0, 0),
            size: (2, 2),
        };
        let image = (Converter::new(colors).convert(&bytes, &layout, Turn::NONE)).unwrap();
        assert!(image.pixels.iter().all(|&pixel| pixel == image.pixels[0]));
        image.pixels[0]
    }

    #[test]
    fn ordinary_colors() {
        assert_eq!(one(ORDINARY, [64, 512, 512]), [0, 0, 0]);
        assert_eq!(one(ORDINARY, [940, 512, 512]), [255, 255, 255]);
        assert_eq!(one(ORDINARY, [1000, 512, 512]), [255, 255, 255]);
        // Red of BT.709.
        assert_eq!(one(ORDINARY, [250, 409, 960]), [255, 0, 0]);
        let full = Colors {
            full_range: true,
            ..ORDINARY
        };
        assert_eq!(one(full, [0, 512, 512]), [0, 0, 0]);
        assert_eq!(one(full, [1023, 512, 512]), [255, 255, 255]);
    }

    /// Measured, see [`HLG`].
    #[test]
    fn hdr_colors_are_as_on_macos() {
        type Row = ([u16; 3], [u8; 3]);
        const HLG: &[Row] = &[
            ([152, 512, 512], [22, 22, 22]),
            ([309, 512, 512], [60, 60, 60]),
            ([467, 512, 512], [91, 91, 91]),
            ([625, 512, 512], [125, 125, 125]),
            ([782, 512, 512], [177, 177, 177]),
            ([940, 512, 512], [254, 254, 254]),
            ([249, 497, 566], [78, 32, 37]),
            ([293, 473, 463], [0, 67, 33]),
            ([228, 566, 508], [35, 37, 68]),
            ([321, 458, 516], [65, 64, 32]),
            ([286, 491, 540], [72, 49, 43]),
            ([172, 482, 620], [84, 0, 4]),
            ([259, 435, 413], [0, 69, 0]),
            ([129, 620, 503], [0, 5, 71]),
            ([373, 487, 602], [118, 53, 59]),
            ([446, 447, 430], [0, 102, 53]),
            ([337, 602, 505], [56, 60, 104]),
            ([492, 422, 519], [100, 98, 52]),
            ([435, 477, 559], [110, 77, 68]),
            ([244, 462, 691], [127, 0, 9]),
            ([389, 383, 347], [0, 105, 0]),
            ([172, 691, 498], [0, 13, 107]),
            ([527, 474, 646], [189, 66, 80]),
            ([636, 415, 388], [0, 162, 68]),
            ([474, 646, 501], [74, 83, 165]),
            ([705, 378, 523], [158, 155, 66]),
            ([620, 460, 582], [179, 104, 92]),
            ([333, 437, 781], [199, 0, 11]),
            ([552, 318, 265], [0, 165, 0]),
            ([227, 781, 490], [0, 20, 169]),
        ];
        const PQ: &[Row] = &[
            ([152, 512, 512], [18, 18, 18]),
            ([309, 512, 512], [65, 65, 65]),
            ([467, 512, 512], [155, 155, 155]),
            ([625, 512, 512], [248, 248, 248]),
            ([782, 512, 512], [255, 255, 255]),
            ([940, 512, 512], [255, 255, 255]),
            ([249, 497, 566], [88, 24, 34]),
            ([293, 473, 463], [0, 76, 27]),
            ([228, 566, 508], [30, 34, 76]),
            ([321, 458, 516], [75, 74, 25]),
            ([286, 491, 540], [83, 48, 41]),
            ([172, 482, 620], [91, 0, 0]),
            ([259, 435, 413], [0, 77, 0]),
            ([129, 620, 503], [0, 4, 77]),
            ([373, 487, 602], [224, 0, 68]),
            ([446, 447, 430], [0, 193, 35]),
            ([337, 602, 505], [50, 71, 192]),
            ([492, 422, 519], [189, 185, 13]),
            ([435, 477, 559], [215, 107, 88]),
            ([244, 462, 691], [227, 0, 0]),
            ([389, 383, 347], [0, 194, 0]),
            ([172, 691, 498], [0, 0, 192]),
            ([527, 474, 646], [255, 0, 103]),
            ([636, 415, 388], [0, 255, 0]),
            ([474, 646, 501], [0, 139, 255]),
            ([705, 378, 523], [255, 255, 0]),
            ([620, 460, 582], [255, 163, 131]),
            ([333, 437, 781], [255, 0, 0]),
            ([552, 318, 265], [0, 255, 0]),
            ([227, 781, 490], [0, 0, 255]),
        ];
        for (transfer, rows, near) in [(Transfer::Hlg, HLG, 8), (Transfer::Pq, PQ, 3)] {
            let colors = Colors {
                matrix: Matrix::Bt2020,
                full_range: false,
                transfer,
                primaries: Primaries::Bt2020,
            };
            for &(signal, expected) in rows {
                let found = one(colors, signal);
                for (a, b) in found.iter().zip(expected) {
                    assert!(
                        a.abs_diff(b) <= near,
                        "{transfer:?} {signal:?}: {found:?} for {expected:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn only_what_is_shown_is_taken() {
        // 6 x 4 of which the 2 x 2 from (2, 2) on are shown, turned.
        let mut bytes = vec![16u8; 8 * 4];
        bytes.extend([128; 8 * 2]);
        for (k, value) in [(18, 60), (19, 110), (26, 160), (27, 210)] {
            bytes[k] = value;
        }
        let layout = Layout {
            deep: false,
            stride: 8,
            rows: 4,
            start: (2, 2),
            size: (2, 2),
        };
        let converter = Converter::new(ORDINARY);
        let turn = Turn::new([0.0, 1.0, -1.0, 0.0]).unwrap();
        let image = converter.convert(&bytes, &layout, turn).unwrap();
        let gray: Vec<u8> = image.pixels.iter().map(|p| p[0]).collect();
        assert_eq!(gray, [168, 51, 226, 109]);
        assert!(converter.convert(&bytes[1..], &layout, turn).is_none());
    }
}
