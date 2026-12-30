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
