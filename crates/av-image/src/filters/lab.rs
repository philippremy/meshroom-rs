//! OpenCV's conversions between linear sRGB colors and CIE L\*a\*b\*, for floats and, in whole
//! numbers and so exactly the same, for bytes.

use std::sync::LazyLock;

/// From linear sRGB to XYZ, and back.
const TO_XYZ: [[f64; 3]; 3] = [
    [0.412453, 0.357580, 0.180423],
    [0.212671, 0.715160, 0.072169],
    [0.019334, 0.119193, 0.950227],
];
const FROM_XYZ: [[f64; 3]; 3] = [
    [3.240479, -1.53715, -0.498535],
    [-0.969256, 1.875991, 0.041556],
    [0.055648, -0.204043, 1.057311],
];
/// D65.
const WHITE: [f64; 3] = [0.950456, 1.0, 1.088754];

/// Where the cube root is replaced by a line, whose slope is the next.
const THRESHOLD: f32 = 0.008856;
const SLOPE: f32 = 7.787;
const OFFSET: f32 = 16.0 / 116.0;

/// L from 0 to 100, a and b, of a color from 0 to 1; what is outside is cut.
pub fn from_rgb(rgb: [f32; 3]) -> [f32; 3] {
    static MATRIX: LazyLock<[[f32; 3]; 3]> =
        LazyLock::new(|| std::array::from_fn(|i| TO_XYZ[i].map(|v| (v / WHITE[i]) as f32)));
    let [r, g, b] = rgb.map(|v| v.clamp(0.0, 1.0));
    let xyz = MATRIX.map(|m| r * m[0] + g * m[1] + b * m[2]);
    let [x, y, z] = xyz.map(|v| {
        if v > THRESHOLD {
            v.cbrt()
        } else {
            SLOPE * v + OFFSET
        }
    });
    let light = if xyz[1] > THRESHOLD {
        116.0 * y - 16.0
    } else {
        903.3 * xyz[1]
    };
    [light, 500.0 * (x - y), 200.0 * (y - z)]
}

/// The color, cut to 0 to 1.
pub fn to_rgb([light, a, b]: [f32; 3]) -> [f32; 3] {
    static MATRIX: LazyLock<[[f32; 3]; 3]> =
        LazyLock::new(|| FROM_XYZ.map(|row| std::array::from_fn(|i| (row[i] * WHITE[i]) as f32)));
    let (y, root) = if light <= 8.0 {
        let y = light / 903.3;
        (y, SLOPE * y + OFFSET)
    } else {
        let root = (light + 16.0) / 116.0;
        (root * root * root, root)
    };
    let [x, z] = [a / 500.0 + root, root - b / 200.0].map(|v| {
        if v <= 6.0 / 29.0 {
            (v - OFFSET) / SLOPE
        } else {
            v * v * v
        }
    });
    MATRIX.map(|m| (m[0] * x + m[1] * y + m[2] * z).clamp(0.0, 1.0))
}

/// `value` divided by a power of 2, rounded.
fn descale(value: i32, shift: u32) -> i32 {
    (value + (1 << (shift - 1))) >> shift
}

/// The bits after the point of the matrices, of the values' roots and of what is in between.
const MATRIX_BITS: u32 = 12;
const GAMMA_BITS: u32 = 3;
const ROOT_BITS: u32 = MATRIX_BITS + GAMMA_BITS;
const BASE: i32 = 1 << 14;

fn matrix(value: impl Fn(usize, usize) -> f64) -> [[i32; 3]; 3] {
    let scale = f64::from(1 << MATRIX_BITS);
    std::array::from_fn(|i| std::array::from_fn(|j| (scale * value(i, j)).round_ties_even() as i32))
}

/// The three as bytes, with 128 for an a or b of 0, of linear colors in bytes.
pub fn from_bytes(rgb: [u8; 3]) -> [u8; 3] {
    static MATRIX: LazyLock<[[i32; 3]; 3]> =
        LazyLock::new(|| matrix(|i, j| TO_XYZ[i][j] / WHITE[i]));
    static ROOTS: LazyLock<Vec<i32>> = LazyLock::new(|| {
        let unit = 1.0 / (255.0 * f64::from(1 << GAMMA_BITS));
        (0..256 * 3 / 2 * (1 << GAMMA_BITS))
            .map(|i| {
                let x = f64::from(i) * unit;
                let root = if x < 216.0 / 24389.0 {
                    x * (841.0 / 108.0) + 16.0 / 116.0
                } else {
                    x.cbrt()
                };
                (root * f64::from(1 << ROOT_BITS)).round_ties_even() as i32
            })
            .collect()
    });
    const LIGHT_SCALE: i32 = (116 * 255 + 50) / 100;
    const LIGHT_SHIFT: i32 = -((16 * 255 * (1 << ROOT_BITS) + 50) / 100);
    const MIDDLE: i32 = 128 * (1 << ROOT_BITS);

    let [r, g, b] = rgb.map(|v| i32::from(v) << GAMMA_BITS);
    let [x, y, z] =
        MATRIX.map(|m| ROOTS[descale(r * m[0] + g * m[1] + b * m[2], MATRIX_BITS) as usize]);
    [
        LIGHT_SCALE * y + LIGHT_SHIFT,
        500 * (x - y) + MIDDLE,
        200 * (y - z) + MIDDLE,
    ]
    .map(|v| descale(v, ROOT_BITS).clamp(0, 255) as u8)
}

/// The linear colors in bytes.
pub fn to_bytes([light, a, b]: [u8; 3]) -> [u8; 3] {
    static MATRIX: LazyLock<[[i32; 3]; 3]> =
        LazyLock::new(|| matrix(|i, j| FROM_XYZ[i][j] * WHITE[j]));
    /// The Y of each L, and its root.
    static LIGHT: LazyLock<Vec<(i32, i32)>> = LazyLock::new(|| {
        let base = f64::from(BASE);
        (0..256)
            .map(|i| {
                let l = f64::from(i);
                let (y, root) = if i <= 20 {
                    (
                        l * base * 180.0 / (17.0 * 29.0 * 29.0 * 29.0),
                        base * (16.0 / 116.0 + l * 5.0 / (3.0 * 17.0 * 29.0)),
                    )
                } else {
                    let root = l * 100.0 * base / (255.0 * 116.0) + 16.0 * base / 116.0;
                    (root * root * root / (base * base), root)
                };
                (y.round_ties_even() as i32, root.round_ties_even() as i32)
            })
            .collect()
    });
    /// The bits after the point of the result, and those the matrix's has more.
    const BITS: u32 = 12;
    const SHIFT: u32 = MATRIX_BITS + 14 - BITS;

    let (y, root) = LIGHT[usize::from(light)];
    let (a, b) = (i32::from(a), i32::from(b));
    let a = ((5 * a * 53687 + (1 << 7)) >> 13) - 128 * BASE / 500;
    let b = ((b * 41943 + (1 << 4)) >> 9) - 128 * BASE / 200 + 1;
    let [x, z] = [root + a, root - b].map(|v| {
        if v <= 3390 {
            v * 108 / 841 - BASE * 16 / 116 * 108 / 841
        } else {
            v * v / BASE * v / BASE
        }
    });
    MATRIX.map(|m| {
        let v = descale(m[0] * x + m[1] * y + m[2] * z, SHIFT).clamp(0, (1 << BITS) - 1);
        ((v * 255) >> BITS) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_come_back() {
        for rgb in [
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.002, 0.5, 0.9],
            [0.7, 0.01, 0.3],
        ] {
            let back = to_rgb(from_rgb(rgb));
            for (a, b) in rgb.iter().zip(back) {
                assert!((a - b).abs() < 1e-3, "{rgb:?} {back:?}");
            }
        }
        assert!((from_rgb([1.0; 3])[0] - 100.0).abs() < 1e-3);
    }

    #[test]
    fn bytes_are_those_of_opencv() {
        for (rgb, lab, back) in BYTES {
            assert_eq!(from_bytes(rgb), lab, "{rgb:?}");
            assert_eq!(to_bytes(lab), back, "{lab:?}");
        }
    }

    /// Colors, OpenCV's bytes for them, and the colors it makes of those again.
    const BYTES: [([u8; 3], [u8; 3], [u8; 3]); 10] = [
        ([0, 0, 0], [0, 128, 128], [0, 0, 0]),
        ([255, 255, 255], [255, 128, 128], [254, 254, 254]),
        ([255, 0, 0], [136, 208, 195], [254, 0, 0]),
        ([0, 255, 0], [224, 42, 211], [0, 254, 0]),
        ([0, 0, 255], [82, 207, 20], [0, 0, 254]),
        ([1, 2, 3], [17, 126, 122], [0, 2, 3]),
        ([171, 206, 5], [225, 101, 209], [172, 207, 5]),
        ([161, 73, 250], [179, 171, 84], [163, 72, 248]),
        ([11, 0, 12], [28, 162, 105], [10, 0, 12]),
        ([249, 45, 229], [177, 196, 88], [251, 44, 229]),
    ];
}
