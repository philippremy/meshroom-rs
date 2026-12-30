use av_camera::CameraModel;

use super::*;

fn camera(kind: UndistortionKind) -> Intrinsic {
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, Some(kind), 200, 100);
    camera.sensor_width = 36.0;
    camera.sensor_height = 18.0;
    camera.scale = Vector2::new(200.0, 200.0);
    let undistortion = camera.undistortion.as_mut().unwrap();
    undistortion.offset = Vector2::new(2.0, 1.0);
    undistortion.params[0] = 0.25;
    camera
}

fn lens_of(camera: &Intrinsic) -> Lens {
    lens(camera, camera.undistortion.as_ref().unwrap())
}

#[test]
fn a_still_node_has_the_numbers_of_the_lens() {
    let node = still_node(&lens_of(&camera(UndistortionKind::ClassicLd)));
    assert!(
        node.starts_with("LD_3DE_Classic_LD_Model {\ndirection undistort \ntde4_focal_length_cm ")
    );
    assert!(node.contains("tde4_filmback_width_cm 3.6000000000000001 \n"));
    assert!(node.contains("tde4_lens_center_offset_x_cm 0.036"));
    assert!(node.contains("tde4_lens_center_offset_y_cm -0.018"));
    assert!(node.ends_with(
        "Distortion 0.25 \nAnamorphic_Squeeze 1 \nCurvature_X 0 \nCurvature_Y 0 \n\
             Quartic_Distortion 0 \n}\n"
    ));
    let node = still_node(&lens_of(&camera(UndistortionKind::RadialK3)));
    assert!(node.starts_with(
        "LensDistortion2 {\n\n distortionModelPreset Custom\n distortionNumerator0 0.25\n\n "
    ));
    assert!(node.contains(" \"200 100 0 0 200 100 1 AV_undist_fmt \"\n\n distortionOrder"));
}

#[test]
fn a_fisheye_is_two_nodes_and_their_inverses() {
    let mut camera = camera(UndistortionKind::Anamorphic4Fisheye);
    let undistortion = camera.undistortion.as_mut().unwrap();
    undistortion.params[13] = 1.5;
    let focal = full(1.5 * undistortion.diagonal * 3.6 / 200.0);
    let node = still_node(&lens_of(&camera));
    assert!(node.starts_with("Group {\nname AV_3deanamorphic4fisheye\n"));
    assert!(node.ends_with("name Output1\n}\nend_group\n"));
    let order: Vec<_> = [
        "name Distort_Fisheye",
        "name Distort_Anamorphic",
        "push $AV_input",
        "name Undistort_Anamorphic",
        "name Undistort_Fisheye",
        "Switch {",
    ]
    .map(|part| node.find(part).unwrap())
    .to_vec();
    assert!(order.is_sorted());
    assert!(node.contains(&format!(
        "LD_3DE4_Radial_Fisheye_Equidistant_Degree_8 {{\ndirection distort \n\
             name Distort_Fisheye \ntde4_focal_length_cm {focal} \n"
    )));
    assert_eq!(node.matches("Cx02_Degree_2 0.25 \n").count(), 2);
}

#[test]
fn angles_are_written_in_degrees() {
    let mut camera = camera(UndistortionKind::Anamorphic4);
    camera.undistortion.as_mut().unwrap().params[10] = std::f64::consts::PI / 2.0;
    let node = still_node(&lens_of(&camera));
    assert!(node.contains("Lens_Rotation 90 \nSqueeze_X 1\nSqueeze_Y 1\n}"));
}

#[test]
fn an_animated_node_has_a_key_for_each_frame() {
    let mut second = camera(UndistortionKind::RadialK3);
    second.undistortion.as_mut().unwrap().params[0] = 0.5;
    let frames = BTreeMap::from([
        (12, lens_of(&second)),
        (7, lens_of(&camera(UndistortionKind::RadialK3))),
    ]);
    let node = animated_node(&frames).unwrap();
    assert!(node.contains("distortionNumerator0 {{curve x7 0.25 x12 0.5 }}\n"));
    assert!(node.contains(" centre {{curve x7 0.01"));
    assert!(node.contains(" } {curve x7 -0.00"));
}

#[test]
fn a_map_without_distortion_is_the_image_itself() {
    let map = st_map((5, 3), |p| p);
    assert_eq!(map[0], [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(map[14], [1.0, 0.0, 1.0, 0.0]);
    assert_eq!(map[7], [0.5, 0.5, 0.5, 0.5]);
}
