use super::*;

#[test]
fn smoothing_mirrors_at_the_borders() {
    let ramp = Raster::from_fn(6, 5, |x, y| [x as f32 + 10.0 * y as f32]);
    let smooth = ramp.smoothed();
    assert!((smooth.at(3, 2)[0] - 23.0).abs() < 1e-5);
    // 2 1 0 1 2 weighted 1 4 6 4 1.
    assert!((smooth.at(0, 2)[0] - 20.75).abs() < 1e-5);
    assert!((smooth.at(5, 2)[0] - 24.25).abs() < 1e-5);
    assert!((smooth.at(3, 4)[0] - 35.5).abs() < 1e-5);
    let flat = Raster::filled(9, 7, [0.5; 3]);
    assert_eq!(flat.smoothed(), flat);
    assert_eq!(flat.halved(5, 4).doubled(9, 7).at(4, 2), [0.5; 3]);
    assert_eq!(flat.halved(5, 4).doubled(9, 7).at(3, 2), [0.0; 3]);
}

#[test]
fn regions_widen_to_whole_steps() {
    let region = Region {
        left: -3,
        top: 8,
        width: 12,
        height: 8,
    };
    let wide = region.widened(8, 1);
    assert_eq!((wide.left, wide.right()), (-16, 24));
    assert_eq!((wide.top, wide.bottom()), (0, 24));
    assert_eq!(region.union(&Region::default()), region);
    assert!(region.common(&region.moved(12)).is_empty());
}
