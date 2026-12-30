use super::*;

#[test]
fn takes_the_color_space_from_the_attribute_then_the_file_name() {
    let any = |_: &str| true;
    assert_eq!(source_space(None, "image.exr", any), "linear");
    assert_eq!(source_space(None, "shot_ACEScg_1.exr", any), "acescg");
    assert_eq!(source_space(None, "aces.EXR", any), "aces2065-1");
    assert_eq!(source_space(None, "aces.Exr", any), "linear");
    assert_eq!(source_space(Some("sRGB"), "aces.exr", any), "sRGB");
    assert_eq!(
        source_space(Some("unheard of"), "a.exr", |_| false),
        "linear"
    );
}
