use super::*;

#[test]
fn depths_are_looked_up_in_smaller_maps() {
    let map = av_image::Map {
        width: 2,
        height: 2,
        values: vec![1.0, 2.0, f32::INFINITY, 0.0],
    };
    let at = |x, y| depth_at(&map, (200, 100), [x, y]);
    assert_eq!(at(99.9, 49.9), Some(1.0));
    assert_eq!(at(100.0, 0.0), Some(2.0));
    assert_eq!(at(0.0, 50.0), None);
    assert_eq!(at(150.0, 75.0), None);
    assert_eq!(at(200.0, 0.0), None);
    assert_eq!(at(-0.1, 0.0), None);
}
