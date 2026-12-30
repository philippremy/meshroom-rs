use super::*;

fn scene(paths: &[&str]) -> SfmData {
    let mut data = SfmData::default();
    for (id, path) in (0..).zip(paths) {
        let mut view = new_view(Path::new(path)).unwrap();
        view.id = id;
        view.pose = Some(id);
        data.views.insert(id, view);
    }
    data
}

#[test]
fn numbers_in_names() {
    assert_eq!(number_in_name("12"), Some(12));
    assert_eq!(number_in_name("cam_3"), Some(3));
    assert_eq!(number_in_name("IMG_0042-preview"), Some(42));
    assert_eq!(number_in_name("left"), None);
}

#[test]
fn rigs_from_folders() {
    let mut data = scene(&[
        "/s/rig/0/1.jpg",
        "/s/rig/0/2.jpg",
        "/s/rig/1/1.jpg",
        "/s/rig/1/2.jpg",
        "/s/other/0/1.jpg",
    ]);
    detect_rigs_and_frames(&mut data).unwrap();
    assert_eq!(data.rigs.len(), 1);
    assert_eq!(data.rigs.values().next().unwrap().sub_poses.len(), 2);
    assert_eq!(data.views[&3].rig.unwrap().sub_pose, 1);
    assert_eq!(data.views[&3].frame, Some(2));
    assert_eq!(data.views[&4].rig, None);
    check_rig_frames(&data).unwrap();

    let mut wrong = scene(&["/s/rig/5/1.jpg"]);
    assert!(detect_rigs_and_frames(&mut wrong).is_err());
}

#[test]
fn one_pose_for_a_series() {
    let mut data = scene(&[
        "/s/ps_1/c.jpg",
        "/s/ps_1/a.jpg",
        "/s/ps_1/b.jpg",
        "/s/hdr_2/x.jpg",
        "/s/hdr_2/Ambient.jpg",
        "/s/plain/y.jpg",
    ]);
    group_poses(&mut data);
    let poses: Vec<_> = data.views.values().map(|v| v.pose).collect();
    assert_eq!(poses, [2, 2, 2, 4, 4, 5].map(Some));
}
