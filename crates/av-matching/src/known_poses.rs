//! Matching between views whose cameras and poses are known: a feature's match lies on its
//! epipolar line.
//!
//! Upstream finds the features near a line by sorting lines into buckets along the image
//! border, which misses some. Here every feature of the other view is tested, which is the
//! criterion upstream's buckets approximate.

use av_camera::Intrinsic;
use av_core::IndexT;
use av_sfmdata::{Pose, SfmData};
use av_system::progress::Progress;
use nalgebra::{Matrix3, Vector2};
use rayon::prelude::*;

use crate::geometry::guided;
use crate::matches::{MatchesPerDesc, PairwiseMatches};
use crate::pairs::Pairs;
use crate::regions::AllRegions;

/// The distance ratio, as upstream sets it for this step.
const RATIO: f64 = 0.8;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("matching from known poses needs pinhole cameras, which view {0} has not")]
    NotPinhole(IndexT),
}

/// Whether the view has both an intrinsic and a pose.
pub fn is_posed(sfm: &SfmData, view: IndexT) -> bool {
    sfm.views
        .get(&view)
        .is_some_and(|v| sfm.camera(v).is_some())
}

fn camera(sfm: &SfmData, view: IndexT) -> Result<(&Intrinsic, Pose), Error> {
    sfm.views
        .get(&view)
        .and_then(|v| sfm.camera(v))
        .filter(|(c, _)| matches!(c.projection, av_camera::Projection::Pinhole))
        .ok_or(Error::NotPinhole(view))
}

/// F with `y' F x = 0` for a point `x` of the first view and `y` of the second.
fn fundamental(first: &(&Intrinsic, Pose), second: &(&Intrinsic, Pose)) -> Option<Matrix3<f64>> {
    let (a, b) = (&first.1, &second.1);
    // The motion from the first camera to the second.
    let rotation = b.rotation * a.rotation.transpose();
    let translation = b.rotation * (a.center - b.center);
    let t = translation;
    let cross = Matrix3::new(0.0, -t.z, t.y, t.z, 0.0, -t.x, -t.y, t.x, 0.0);
    let inverse_first = first.0.calibration_matrix().try_inverse()?;
    let inverse_second = second.0.calibration_matrix().try_inverse()?;
    Some(inverse_second.transpose() * cross * rotation * inverse_first)
}

/// Matches of every pair, all of whose views must be posed. `max_error` is the largest
/// distance to the epipolar line, in pixels.
pub fn match_pairs(
    sfm: &SfmData,
    pairs: &Pairs,
    regions: &AllRegions,
    max_error: f64,
    progress: &Progress,
) -> Result<PairwiseMatches, Error> {
    pairs
        .par_iter()
        .map(|&pair| {
            let first = camera(sfm, pair.0)?;
            let second = camera(sfm, pair.1)?;
            let mut matches = MatchesPerDesc::new();
            // Two views from one point have no epipolar lines.
            let f = fundamental(&first, &second).filter(|f| f.iter().any(|&v| v != 0.0));
            for (&kind, views) in regions {
                let (Some(x), Some(y)) = (views.get(&pair.0), views.get(&pair.1)) else {
                    continue;
                };
                let positions = |camera: &Intrinsic, features: &[av_features::PointFeature]| {
                    features
                        .iter()
                        .map(|p| {
                            let p = Vector2::new(p.x.into(), p.y.into());
                            camera.undistorted_pixel(p)
                        })
                        .collect::<Vec<_>>()
                };
                let found = f.map_or_else(Vec::new, |f| {
                    guided::by_descriptors(
                        &f,
                        &positions(first.0, &x.features),
                        &positions(second.0, &y.features),
                        &x.descriptors,
                        &y.descriptors,
                        max_error * max_error,
                        RATIO * RATIO,
                    )
                });
                matches.insert(kind, found);
            }
            progress.add(1);
            Ok((pair, matches))
        })
        .collect()
}
