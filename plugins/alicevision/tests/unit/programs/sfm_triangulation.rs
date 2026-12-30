use av_features::{DescriberType, PointFeature};

use super::*;

#[test]
fn tracks_get_the_places_of_their_features() {
    let sift = DescriberType::Sift;
    let point = |x: f32| PointFeature {
        x,
        y: 2.0 * x,
        scale: 3.0,
        orientation: 0.0,
    };
    let features: Features = [
        ((1, sift), vec![point(1.0), point(2.0)]),
        ((4, sift), vec![point(5.0)]),
    ]
    .into();
    let track = |features: &[(IndexT, u32)]| Track {
        describer: sift,
        features: features.to_vec(),
    };
    let tracks = with_features(vec![track(&[(1, 1), (4, 0)])], &features, false).unwrap();
    let coords: Vec<_> = (tracks[&0].observations.iter())
        .map(|(view, o)| (*view, o.feature, o.coords, o.scale))
        .collect();
    assert_eq!(coords, [(1, 1, [2.0, 4.0], 0.0), (4, 0, [5.0, 10.0], 0.0)]);
    assert!(with_features(vec![track(&[(1, 2)])], &features, false).is_none());
}
