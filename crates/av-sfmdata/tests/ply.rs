//! Point clouds written to and read from PLY files.

use std::fs;
use std::path::PathBuf;

use av_features::DescriberType;
use av_sfmdata::{Landmark, Parts, SfmData};
use nalgebra::Vector3;

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn scene() -> SfmData {
    let mut data = SfmData::default();
    let landmark = Landmark {
        describer: DescriberType::Sift,
        parallax_robust: false,
        locked: false,
        reference_view: None,
        color: [1, 128, 255],
        position: Vector3::new(0.5, -1.5, 2.25),
        observations: Default::default(),
    };
    data.landmarks.insert(7, landmark);
    data
}

#[test]
fn points_are_read_with_y_and_z_flipped() {
    let folder = folder("ply-round-trip");
    for name in ["cloud.ply", "cloud.bin.ply"] {
        let path = folder.join(name);
        av_sfmdata::save(&scene(), &path, Parts::ALL).unwrap();

        let text = fs::read(&path).unwrap();
        assert_eq!(text.windows(5).any(|w| w == b"ascii"), name == "cloud.ply");

        let read = av_sfmdata::load(&path).unwrap();
        let point = &read.landmarks[&0];
        assert_eq!(point.position, Vector3::new(0.5, 1.5, -2.25));
        assert_eq!(point.color, [1, 128, 255]);
        assert_eq!(point.describer, DescriberType::Unknown);
    }
}

#[test]
fn a_cloud_needs_structure_or_extrinsics() {
    let path = folder("ply-nothing").join("cloud.ply");
    let parts = Parts {
        structure: false,
        extrinsics: false,
        ..Parts::ALL
    };
    assert!(av_sfmdata::save(&scene(), &path, parts).is_err());
    assert!(!path.exists());
}

#[test]
fn broken_files_are_errors() {
    let folder = folder("ply-broken");
    let header = "ply\nformat ascii 1.0\nelement vertex 2\nproperty float x\nproperty float y\n";
    for (name, content) in [
        (
            "short.ply",
            format!("{header}property float z\nend_header\n0 0 0\n"),
        ),
        ("flat.ply", format!("{header}end_header\n0 0\n1 1\n")),
        ("other.ply", "not a point cloud".to_owned()),
    ] {
        let path = folder.join(name);
        fs::write(&path, content).unwrap();
        assert!(av_sfmdata::load(&path).is_err(), "{name}");
    }
}
