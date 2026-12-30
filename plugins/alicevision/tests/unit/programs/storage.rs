use super::*;

#[test]
fn metadata_become_attributes() {
    let of = |pairs: &[(&str, &str)]| {
        header(
            pairs
                .iter()
                .map(|(a, b)| ((*a).into(), (*b).into()))
                .collect(),
        )
    };
    let (attributes, ratio) = of(&[
        ("PixelAspectRatio", "1.5"),
        ("raw:flip", "3"),
        ("ExposureTime", "0.01"),
    ]);
    assert_eq!(ratio, 1.5);
    assert!(attributes.contains_key("AliceVision:raw:flip"));
    assert!(matches!(attributes["ExposureTime"], Attribute::Float(v) if v == 0.01));
    assert_eq!(of(&[("PixelAspectRatio", "wide")]).1, 1.0);
}
