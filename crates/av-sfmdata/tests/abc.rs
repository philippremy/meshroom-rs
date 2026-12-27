//! Alembic files written by older versions of upstream load as the same scene as their `.sfm`
//! twins. The files are in upstream's sources (`sfmDataIO/compatibilityData`), which are not
//! part of this repository: the test passes without them.

use std::path::{Path, PathBuf};

use av_sfmdata::{SfmData, load};

fn folder() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folder = root.join("tmp/upstream/AliceVision/src/aliceVision/sfmDataIO/compatibilityData");
    folder.is_dir().then_some(folder)
}

/// Values the Alembic file keeps in single precision, and the flag upstream's own test does
/// not compare either.
fn assert_same(abc: &SfmData, json: &SfmData, version: &str) {
    assert_eq!(abc.views, json.views, "{version}: views");
    // The scales of the `.sfm` come from millimetres and differ in the last bits.
    let mut intrinsics = abc.intrinsics.clone();
    assert_eq!(
        intrinsics.len(),
        json.intrinsics.len(),
        "{version}: intrinsics"
    );
    for (id, expected) in &json.intrinsics {
        let got = intrinsics.get_mut(id).expect("an intrinsic");
        assert!(
            (got.scale - expected.scale).norm() < 1e-9 * expected.scale.norm(),
            "{version}"
        );
        got.scale = expected.scale;
        got.initial_scale = expected.initial_scale;
    }
    assert_eq!(intrinsics, json.intrinsics, "{version}: intrinsics");
    assert_eq!(
        abc.image_groups, json.image_groups,
        "{version}: image groups"
    );
    assert_eq!(abc.ancestors, json.ancestors, "{version}: ancestors");
    assert_eq!(abc.rigs.len(), json.rigs.len(), "{version}: rigs");
    assert_eq!(abc.poses.len(), json.poses.len(), "{version}: poses");
    for (id, pose) in &json.poses {
        let got = &abc.poses[id];
        assert!(
            (got.pose.rotation - pose.pose.rotation).norm() < 1e-6,
            "{version}: pose {id}"
        );
        assert!(
            (got.pose.center - pose.pose.center).norm() < 1e-6,
            "{version}: pose {id}"
        );
        assert_eq!(got.locked, pose.locked, "{version}: pose {id}");
    }
    assert_eq!(
        abc.landmarks.len(),
        json.landmarks.len(),
        "{version}: landmarks"
    );
    for (id, landmark) in &json.landmarks {
        let got = &abc.landmarks[id];
        assert!(
            (got.position - landmark.position).norm() < 1e-5,
            "{version}: landmark {id}"
        );
        assert_eq!(
            got.describer, landmark.describer,
            "{version}: landmark {id}"
        );
        assert_eq!(got.color, landmark.color, "{version}: landmark {id}");
        assert_eq!(
            got.observations.keys().collect::<Vec<_>>(),
            landmark.observations.keys().collect::<Vec<_>>(),
            "{version}: landmark {id}"
        );
    }
    assert_eq!(
        abc.survey_points.len(),
        json.survey_points.len(),
        "{version}: surveys"
    );
}

#[test]
fn old_files_load() {
    let Some(folder) = folder() else {
        eprintln!("upstream's compatibility files are not there: skipped");
        return;
    };
    for version in [
        "1.2.0", "1.2.1", "1.2.2", "1.2.3", "1.2.4", "1.2.5", "1.2.6", "1.2.8", "1.2.11", "1.2.12",
        "1.2.14",
    ] {
        let abc = load(&folder.join(format!("scene_v{version}.abc"))).unwrap();
        let json = load(&folder.join(format!("scene_v{version}.json"))).unwrap();
        assert_same(&abc, &json, version);
    }
}
