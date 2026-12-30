use super::*;

#[test]
fn grouped_options_are_read_as_meshroom_writes_them() {
    assert_eq!(sharpen("False:3:1.0:0.0"), Ok(None));
    let expected = Sharpen {
        width: 5.0,
        contrast: 2.0,
        threshold: 0.1,
    };
    assert_eq!(sharpen("True:5:2.0:0.1"), Ok(Some(expected)));
    assert!(sharpen("True:5:2.0").is_err());
    assert!(sharpen("True:five:2.0:0").is_err());
    let found = bilateral("True:0:1.5:0.2").unwrap().unwrap();
    assert_eq!((found.diameter, found.space, found.color), (0, 1.5, 0.2));
    let salt = Noise::Salt {
        value: 1.0,
        portion: 0.1,
    };
    assert_eq!(noise("True:salt:1.0:0.1:False"), Ok(Some((salt, false))));
    assert_eq!(square("True:True"), Ok(Some(Square::ByHeight)));
    assert_eq!(square("False:True"), Ok(None));
}

#[test]
fn the_defaults_do_nothing() {
    command().debug_assert();
    let arguments = command().get_matches_from(["x", "-i", "a.sfm", "-o", "b"]);
    let steps = steps(&arguments, &SfmData::default()).unwrap();
    assert_eq!(format!("{steps:?}"), format!("{:?}", Steps::default()));
}
