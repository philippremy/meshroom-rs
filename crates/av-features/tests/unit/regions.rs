use super::*;

#[test]
fn written_files_read_back() {
    let folder = std::env::current_dir()
        .unwrap()
        .join("../../tmp/test-regions");
    fs::create_dir_all(&folder).unwrap();
    let (feat, desc) = (folder.join("1.sift.feat"), folder.join("1.sift.desc"));
    let regions = Regions {
        features: vec![PointFeature {
            x: 1.5,
            y: 2.0,
            scale: 3.25,
            orientation: -0.5,
        }],
        descriptors: Descriptors::Floats(vec![[0.25; 128]]),
    };
    regions.write_features(&feat).unwrap();
    regions.write_descriptors(&desc).unwrap();
    assert_eq!(Regions::load(&feat, &desc, true).unwrap(), regions);
    assert!(Regions::load(&feat, &desc, false).is_err());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn numbers_print_as_in_cpp() {
    let printed = |value: f32| {
        let mut out = String::new();
        push_general(&mut out, value);
        out
    };
    for (value, text) in [
        (0.0, "0"),
        (-0.0, "-0"),
        (1.0, "1"),
        (2.5, "2.5"),
        (-2.891_234_5, "-2.89123"),
        (1234.5678, "1234.57"),
        (100_000.0, "100000"),
        (999_999.5, "1e+06"),
        (1_234_567.0, "1.23457e+06"),
        (0.0001, "0.0001"),
        (0.000_012_5, "1.25e-05"),
        (-9.999_999e-5, "-0.0001"),
    ] {
        assert_eq!(printed(value), text, "{value}");
    }
}
