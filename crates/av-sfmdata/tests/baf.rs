//! Bundle Adjustment Files.

use std::fs;
use std::path::PathBuf;

use av_camera::{CameraModel, Intrinsic};
use av_features::DescriberType;
use av_sfmdata::{CameraPose, ImageInfo, Landmark, Observation, Parts, Pose, SfmData, View};
use nalgebra::{Matrix3, Vector2, Vector3};

fn scene() -> SfmData {
    let mut data = SfmData::default();
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 4000, 3000);
    camera.scale = Vector2::new(5000.5, 5001.25);
    camera.offset = Vector2::new(1.5, -2.0);
    data.intrinsics.insert(100, camera);
    for (id, pose) in [(1, Some(10)), (2, None)] {
        let view = View {
            id,
            pose,
            rig: None,
            frame: None,
            image_group: None,
            intrinsic: Some(100),
            resection: None,
            independent_pose: true,
            image: ImageInfo {
                path: format!("/images/{id}.jpg"),
                ..ImageInfo::default()
            },
            ancestors: Vec::new(),
        };
        data.views.insert(id, view);
    }
    data.poses.insert(
        10,
        CameraPose {
            pose: Pose {
                rotation: Matrix3::new(0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0),
                center: Vector3::new(1.0 / 3.0, -2.5, 3.0),
            },
            locked: false,
            rotation_only: false,
            removable: true,
            uncertainty: [0.0; 6],
        },
    );
    let seen = Observation {
        feature: Some(4),
        position: Vector2::new(10.5, 20.25),
        scale: 1.0,
        depth: -1.0,
    };
    data.landmarks.insert(
        7,
        Landmark {
            describer: DescriberType::Sift,
            parallax_robust: false,
            locked: false,
            reference_view: None,
            color: [255; 3],
            position: Vector3::new(0.5, -1.5, 2.25),
            observations: [(1, seen)].into(),
        },
    );
    data
}

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_scene_is_written_with_its_image_list() {
    let folder = folder("baf");
    let path = folder.join("scene.baf");
    av_sfmdata::save(&scene(), &path, Parts::ALL).unwrap();

    let expected = "1\n2\n1\n\
                    5000.5 5001.25 1.5 -2 \n\
                    0 1 0 -1 0 0 0 0 1 0.3333333333333333 -2.5 3 \n\
                    1 0 0 0 1 0 0 0 1 0 0 0 \n\
                    0.5 -1.5 2.25 1 100 10 10.5 20.25 \n";
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    assert_eq!(
        fs::read_to_string(folder.join("scene_imgList.txt")).unwrap(),
        "/images/1.jpg 100 10\n/images/2.jpg 100 4294967295\n"
    );
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    assert!(av_sfmdata::load(&path).is_err());
}

#[test]
fn a_file_that_cannot_be_written_is_an_error() {
    let path = folder("baf-nowhere").join("missing").join("scene.baf");
    assert!(av_sfmdata::save(&scene(), &path, Parts::ALL).is_err());
}
