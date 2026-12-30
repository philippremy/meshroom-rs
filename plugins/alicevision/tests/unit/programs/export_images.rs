use super::*;
use av_camera::{CameraModel, DistortionKind};

#[test]
fn numbers_are_padded_after_their_sign() {
    assert_eq!(zero_padded(17, 5), "00017");
    assert_eq!(zero_padded(17, 1), "17");
    assert_eq!(zero_padded(-1, 10), "-000000001");
}

#[test]
fn the_range_is_cut_to_the_views() {
    assert_eq!(view_range(-1, 1, 41).unwrap(), Some((0, 41)));
    assert_eq!(view_range(40, 40, 41).unwrap(), Some((40, 41)));
    assert_eq!(view_range(0, 40, 41).unwrap(), Some((0, 40)));
    assert_eq!(view_range(41, 40, 41).unwrap(), None);
    assert!(view_range(-2, 1, 41).is_err());
}

fn camera(distortion: bool) -> Intrinsic {
    let mut camera = Intrinsic::new(
        CameraModel::Pinhole,
        distortion.then_some(DistortionKind::RadialK3),
        None,
        64,
        48,
    );
    camera.scale = av_camera_vector(60.0, 60.0);
    if let Some(d) = &mut camera.distortion {
        d.params = vec![-0.1, 0.0, 0.0];
    }
    camera
}

fn av_camera_vector(x: f64, y: f64) -> Vector2<f64> {
    Vector2::new(x, y)
}

#[test]
fn only_a_target_without_distortion_and_otherwise_equal_takes_the_short_way() {
    let source = camera(true);
    let target = camera(false);
    assert!(!full_transform_needed(&source, &target));
    assert!(full_transform_needed(&source, &source));
    let mut other = camera(false);
    other.scale = Vector2::new(61.0, 61.0);
    assert!(full_transform_needed(&source, &other));
}

#[test]
fn both_ways_agree_where_both_apply() {
    let source = camera(true);
    let target = camera(false);
    // A gradient, so that wrong positions show.
    let image: Vec<[f32; 4]> = (0..64 * 48)
        .map(|k| [(k % 64) as f32, (k / 64) as f32, 0.5, 1.0])
        .collect();
    let short = transform_distortion(&image, (64, 48), &source, &target, (0, 0), (64, 48));
    let full = transform_full(&image, (64, 48), &source, &target, (0, 0), (64, 48));
    let worst = short
        .iter()
        .zip(&full)
        .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
        .fold(0.0f32, f32::max);
    // The same positions, up to rounding, apart from where the full way averages.
    assert!(worst < 0.5, "{worst}");
}

#[test]
fn the_region_of_definition_holds_the_corners() {
    let source = camera(true);
    let target = camera(false);
    let (x0, x1, y0, y1) = region_of_definition(&source, &target);
    assert!(
        x0 <= 0 && x1 >= 64 && y0 <= 0 && y1 >= 48,
        "{x0} {x1} {y0} {y1}"
    );
}
