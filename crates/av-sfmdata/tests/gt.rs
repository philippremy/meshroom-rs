//! Ground truth datasets.

use std::fs;
use std::path::PathBuf;

use nalgebra::{Matrix3, Vector2, Vector3};

/// As much of a PNG file as its size is read from.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 0, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

const CAMERA: &str = "1000 0 40  0 1100 25  0 0 1\n0 0 0\n\
                      0 1 0  -1 0 0  0 0 1\n1 2 3\n60 40\n";

fn dataset(name: &str, images: &[&str], cameras: &[(&str, &[u8])]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("images")).unwrap();
    fs::create_dir_all(root.join("gt_dense_cameras")).unwrap();
    for image in images {
        fs::write(root.join("images").join(image), png(64, 48)).unwrap();
    }
    for (camera, content) in cameras {
        fs::write(root.join("gt_dense_cameras").join(camera), content).unwrap();
    }
    root
}

#[test]
fn camera_files_give_views_poses_and_intrinsics() {
    let root = dataset(
        "gt",
        &["a12b3.png"],
        &[("a12b3.png.camera", CAMERA.as_bytes())],
    );
    let data = av_sfmdata::load(&root).unwrap();

    let view = &data.views[&12];
    assert_eq!((view.image.width, view.image.height), (64, 48));
    assert!(view.image.path.ends_with("images/a12b3.png"));
    let camera = &data.intrinsics[&view.intrinsic.unwrap()];
    assert_eq!((camera.width, camera.height), (60, 40));
    assert_eq!(camera.scale, Vector2::new(1000.0, 1100.0));
    assert_eq!(camera.offset, Vector2::new(10.0, 5.0));
    let pose = &data.poses[&12].pose;
    assert_eq!(pose.center, Vector3::new(1.0, 2.0, 3.0));
    // The file holds the camera to world rotation.
    assert_eq!(
        pose.rotation,
        Matrix3::new(0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0)
    );
}

#[test]
fn projection_matrices_are_preferred() {
    // K [I | -C], column by column.
    let matrix: Vec<u8> = [
        1000.0, 0.0, 0.0, 0.0, 1100.0, 0.0, 40.0, 25.0, 1.0, -1120.0, -2275.0, -3.0f64,
    ]
    .iter()
    .flat_map(|v| v.to_le_bytes())
    .collect();
    let root = dataset(
        "gt-matrices",
        &["1.png"],
        &[("1.png.bin", &matrix), ("1.png.camera", b"broken")],
    );
    let data = av_sfmdata::load(&root).unwrap();
    let camera = &data.intrinsics[&0];
    // The calibration is for the image as it is.
    assert_eq!((camera.width, camera.height), (64, 48));
    assert_eq!(camera.offset, Vector2::new(8.0, 1.0));
    assert_eq!(data.poses[&1].pose.rotation, Matrix3::identity());
    assert!((data.poses[&1].pose.center - Vector3::new(1.0, 2.0, 3.0)).norm() < 1e-12);
}

#[test]
fn broken_datasets_are_errors() {
    let camera = CAMERA.as_bytes();
    for (name, images, cameras) in [
        ("gt-empty", vec![], vec![]),
        ("gt-no-image", vec![], vec![("1.png.camera", camera)]),
        (
            "gt-no-number",
            vec!["a.png"],
            vec![("a.png.camera", camera)],
        ),
        (
            "gt-short",
            vec!["1.png"],
            vec![("1.png.camera", &b"1 2 3"[..])],
        ),
        (
            "gt-short-matrix",
            vec!["1.png"],
            vec![("1.png.bin", &b"1234"[..])],
        ),
        (
            "gt-same-number",
            vec!["a1.png", "b1.png"],
            vec![("a1.png.camera", camera), ("b1.png.camera", camera)],
        ),
    ] {
        let root = dataset(name, &images, &cameras);
        assert!(av_sfmdata::load(&root).is_err(), "{name}");
    }
    let empty = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    assert!(av_sfmdata::load(&empty).is_err());
}
