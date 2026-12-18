//! Keeps the matches that agree with the geometry of the two views.

mod growing;
pub mod guided;
mod provisional_lm;

use av_camera::{Intrinsic, Projection};
use av_core::IndexT;
use av_features::DescriberType;
use av_multiview::kernels::{
    EssentialKernel, PlanarKernel, Problem, SphericalKernel, transfer_distance,
};
use av_robust::random::Mt19937;
use av_robust::{ContrarioKernel, Kernel, acransac, lo_ransac};
use av_sfmdata::SfmData;
use nalgebra::{Matrix3, Vector2};
use rayon::prelude::*;

use crate::matches::{IndMatch, MatchesPerDesc, PairwiseMatches, count};
use crate::regions::AllRegions;

av_core::named_enum! {
    /// The relation between two views that matches must agree with.
    FilterKind as "geometric filter type" {
        NoFiltering = "no_filtering",
        Fundamental = "fundamental_matrix",
        FundamentalDistorted = "fundamental_with_distortion",
        Essential = "essential_matrix",
        Homography = "homography_matrix",
        HomographyGrowing = "homography_growing",
        Rotation = "rotation_matrix",
    }
}

av_core::named_enum! {
    Estimator as "robust estimator" {
        AcRansac = "acransac",
        LoRansac = "loransac",
    }
}

/// The distance ratio of guided matching.
const GUIDED_RATIO: f64 = 0.6;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub kind: FilterKind,
    /// For the fundamental matrix; the other relations are estimated by AC-RANSAC only.
    pub estimator: Estimator,
    /// The largest error of an inlier, in pixels. Infinite leaves it to AC-RANSAC.
    pub max_error: f64,
    pub iterations: usize,
    /// Once the relation is known, matches again among the features that agree with it.
    pub guided: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the rotation_matrix filter cannot be estimated from matches, it needs known poses")]
    Rotation,
    #[error("LO-RANSAC needs a finite --geometricError")]
    UnboundedLoRansac,
    #[error(
        "LO-RANSAC supports neither fundamental_with_distortion nor pairs of equidistant cameras"
    )]
    UnsupportedLoRansac,
    #[error("view {0} is not in the scene")]
    MissingView(IndexT),
}

/// One view of a pair.
struct Side<'a> {
    view: IndexT,
    camera: Option<&'a Intrinsic>,
    size: (u64, u64),
}

impl<'a> Side<'a> {
    fn new(sfm: &'a SfmData, view: IndexT) -> Result<Self, Error> {
        let entry = sfm.views.get(&view).ok_or(Error::MissingView(view))?;
        let camera = entry
            .intrinsic
            .and_then(|id| sfm.intrinsics.get(&id))
            .filter(|c| c.width != 0 && c.height != 0 && c.scale.x > 0.0);
        Ok(Self {
            view,
            camera,
            size: (entry.image.width, entry.image.height),
        })
    }

    fn equidistant(&self) -> Option<&'a Intrinsic> {
        self.camera
            .filter(|c| matches!(c.projection, Projection::Equidistant(_)))
    }

    fn pinhole(&self) -> Option<&'a Intrinsic> {
        self.camera
            .filter(|c| matches!(c.projection, Projection::Pinhole))
    }

    /// Where the features of one type are, without distortion.
    fn positions(&self, regions: &AllRegions, kind: DescriberType) -> Vec<Vector2<f64>> {
        let features = &regions[&kind][&self.view].features;
        features
            .iter()
            .map(|f| self.undistorted(Vector2::new(f64::from(f.x), f64::from(f.y))))
            .collect()
    }

    fn undistorted(&self, p: Vector2<f64>) -> Vector2<f64> {
        match self.camera {
            Some(camera) if camera.has_distortion() => camera.undistorted_pixel(p),
            _ => p,
        }
    }
}

/// The relation found for a pair.
enum Model {
    /// Between pixels without distortion.
    Fundamental(Matrix3<f64>),
    /// Between the rays of equidistant cameras.
    Spherical,
    Essential {
        /// The fundamental matrix, when both cameras are pinhole cameras.
        fundamental: Matrix3<f64>,
    },
    Homography(Matrix3<f64>),
}

struct Found {
    inliers: Vec<usize>,
    model: Model,
    /// The error bound the inliers meet, in pixels.
    precision: f64,
    /// How many points determine the model.
    min_samples: usize,
}

/// Matches must be this many more than a model needs, counting each as its describer type
/// weighs: more than 50 SIFT matches for a fundamental matrix.
fn has_strong_support(matches: &MatchesPerDesc, min_samples: usize) -> bool {
    let score: f32 = matches
        .iter()
        .map(|(&kind, m)| support_weight(kind) * m.len() as f32)
        .sum();
    score > min_samples as f32
}

fn support_weight(kind: DescriberType) -> f32 {
    use DescriberType::{AprilTag16h5, Cctag3, Cctag4};
    match kind {
        Cctag3 | Cctag4 | AprilTag16h5 => 1.0,
        _ => 0.14,
    }
}

/// Filters the matches of every pair. `base_seed` and the pair seed its random numbers, so
/// that the result does not depend on the order the pairs are handled in.
pub fn filter(
    options: &Options,
    sfm: &SfmData,
    regions: &AllRegions,
    putative: &PairwiseMatches,
    base_seed: u32,
) -> Result<PairwiseMatches, Error> {
    match options.kind {
        FilterKind::NoFiltering => return Ok(putative.clone()),
        FilterKind::Rotation => return Err(Error::Rotation),
        _ => {}
    }
    let filtered: Vec<Option<((IndexT, IndexT), MatchesPerDesc)>> = putative
        .par_iter()
        .map(|(&pair, matches)| {
            let sides = [Side::new(sfm, pair.0)?, Side::new(sfm, pair.1)?];
            let mut generator = Mt19937::from_seed_sequence(&[base_seed, pair.0, pair.1]);
            let inliers = if options.kind == FilterKind::HomographyGrowing {
                Some(growing::filter(regions, pair, matches))
            } else {
                filter_pair(options, &sides, regions, matches, &mut generator)?
            };
            Ok(inliers.map(|inliers| (pair, inliers)))
        })
        .collect::<Result<_, Error>>()?;
    let mut result: PairwiseMatches = filtered.into_iter().flatten().collect();
    if options.kind == FilterKind::Essential {
        // Pairs that overlap too little are unreliable.
        result.retain(|pair, matches| {
            let kept = count(matches);
            let ratio = kept as f32 / count(&putative[pair]) as f32;
            kept >= 50 && ratio >= 0.3
        });
    }
    Ok(result)
}

/// The inliers of one pair, if a relation with enough support is found.
fn filter_pair(
    options: &Options,
    sides: &[Side<'_>; 2],
    regions: &AllRegions,
    matches: &MatchesPerDesc,
    generator: &mut Mt19937,
) -> Result<Option<MatchesPerDesc>, Error> {
    let mut x = Vec::new();
    let mut y = Vec::new();
    let mut origin: Vec<(DescriberType, IndMatch)> = Vec::new();
    for (&kind, matches) in matches {
        let first = &regions[&kind][&sides[0].view].features;
        let second = &regions[&kind][&sides[1].view].features;
        for &m in matches {
            let (a, b) = (first[m.i as usize], second[m.j as usize]);
            x.push(sides[0].undistorted(Vector2::new(a.x.into(), a.y.into())));
            y.push(sides[1].undistorted(Vector2::new(b.x.into(), b.y.into())));
            origin.push((kind, m));
        }
    }
    if x.is_empty() {
        return Ok(None);
    }

    let Some(mut found) = estimate(options, sides, &x, &y, generator)? else {
        return Ok(None);
    };
    let mut indices = std::mem::take(&mut found.inliers);
    indices.sort_unstable();
    let mut inliers = MatchesPerDesc::new();
    for i in indices {
        let (kind, m) = origin[i];
        inliers.entry(kind).or_default().push(m);
    }
    if !has_strong_support(&inliers, found.min_samples) {
        return Ok(None);
    }
    if options.guided
        && found.precision.is_finite()
        && let Some(guided) = guided_matches(&found, sides, regions, matches)
    {
        inliers = guided;
    }
    Ok(Some(inliers))
}

fn contrario<K: ContrarioKernel>(
    kernel: &K,
    options: &Options,
    generator: &mut Mt19937,
    model: impl Fn(K::Model) -> Model,
) -> Option<Found> {
    let estimate = acransac(kernel, generator, options.iterations, options.max_error);
    let found = model(estimate.model?);
    (!estimate.inliers.is_empty()).then(|| Found {
        inliers: estimate.inliers,
        model: found,
        precision: estimate.threshold,
        min_samples: kernel.min_samples(),
    })
}

fn estimate(
    options: &Options,
    sides: &[Side<'_>; 2],
    x: &[Vector2<f64>],
    y: &[Vector2<f64>],
    generator: &mut Mt19937,
) -> Result<Option<Found>, Error> {
    let sizes = [sides[0].size, sides[1].size];
    let found = match options.kind {
        FilterKind::Fundamental | FilterKind::FundamentalDistorted => {
            let distorted = options.kind == FilterKind::FundamentalDistorted;
            let spherical = sides[0].equidistant().zip(sides[1].equidistant());
            if options.estimator == Estimator::LoRansac {
                if distorted || spherical.is_some() {
                    return Err(Error::UnsupportedLoRansac);
                }
                if !options.max_error.is_finite() {
                    return Err(Error::UnboundedLoRansac);
                }
                let kernel = PlanarKernel::new(Problem::Fundamental, x, y, sizes).symmetric();
                let threshold = (options.max_error * kernel.threshold_normalizer()).powi(2);
                let (model, inliers) = lo_ransac(&kernel, threshold, generator);
                model.filter(|_| !inliers.is_empty()).map(|model| Found {
                    inliers,
                    model: Model::Fundamental(model),
                    precision: options.max_error,
                    min_samples: kernel.min_samples(),
                })
            } else if let Some((first, second)) = spherical {
                let rays = |camera: &Intrinsic, points: &[Vector2<f64>]| {
                    points
                        .iter()
                        .map(|&p| camera.unit_sphere_ray(camera.image_to_camera(p)))
                        .collect()
                };
                let kernel = SphericalKernel::new(rays(first, x), rays(second, y));
                contrario(&kernel, options, generator, |_| Model::Spherical)
            } else {
                let problem = if distorted {
                    Problem::FundamentalDistorted
                } else {
                    Problem::Fundamental
                };
                let kernel = PlanarKernel::new(problem, x, y, sizes);
                contrario(&kernel, options, generator, Model::Fundamental)
            }
        }
        FilterKind::Essential => {
            let Some((first, second)) = sides[0].pinhole().zip(sides[1].pinhole()) else {
                return Ok(None);
            };
            let calibrations = [first.calibration_matrix(), second.calibration_matrix()];
            match EssentialKernel::new(x, y, calibrations, sides[1].size) {
                Some(kernel) => contrario(&kernel, options, generator, |e| Model::Essential {
                    fundamental: kernel.fundamental(&e),
                }),
                None => None,
            }
        }
        FilterKind::Homography => {
            let kernel = PlanarKernel::new(Problem::Homography, x, y, sizes);
            contrario(&kernel, options, generator, Model::Homography)
        }
        FilterKind::NoFiltering | FilterKind::HomographyGrowing | FilterKind::Rotation => None,
    };
    Ok(found)
}

/// Matches found again among the features that agree with the relation; `None` where
/// guided matching does not apply.
fn guided_matches(
    found: &Found,
    sides: &[Side<'_>; 2],
    regions: &AllRegions,
    putative: &MatchesPerDesc,
) -> Option<MatchesPerDesc> {
    let max_error = found.precision * found.precision;
    let kinds: Vec<DescriberType> = regions
        .iter()
        .filter(|(_, views)| views.contains_key(&sides[0].view))
        .map(|(&kind, _)| kind)
        .collect();
    let mut result = MatchesPerDesc::new();
    for kind in kinds {
        let x = sides[0].positions(regions, kind);
        let y = sides[1].positions(regions, kind);
        let matches = match found.model {
            Model::Spherical => return None,
            Model::Fundamental(f) | Model::Essential { fundamental: f } => guided::by_descriptors(
                &f,
                &x,
                &y,
                &regions[&kind][&sides[0].view].descriptors,
                &regions[&kind][&sides[1].view].descriptors,
                max_error,
                GUIDED_RATIO * GUIDED_RATIO,
            ),
            // Homographies are matched on positions alone.
            Model::Homography(h) => {
                if !putative.contains_key(&kind) && count(putative) == 0 {
                    continue;
                }
                let mut matches = guided::by_transfer(&h, &x, &y, max_error);
                crate::matches::deduplicate(
                    &mut matches,
                    &regions[&kind][&sides[0].view].features,
                    &regions[&kind][&sides[1].view].features,
                    // These have no distance ratio: the closest to where the homography
                    // puts it wins.
                    |m| transfer_distance(&h, x[m.i as usize], y[m.j as usize]),
                );
                matches
            }
        };
        result.insert(kind, matches);
    }
    Some(result)
}
