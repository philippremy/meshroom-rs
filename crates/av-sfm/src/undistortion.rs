//! Finding the undistortion of a lens, from pixels and where they belong without distortion.

use av_camera::{DistortionKind, Intrinsic, Undistortion, UndistortionKind};
use av_core::IndexT;
use av_sfmdata::SfmData;
use av_solver::{CostFunction, Loss, Options, Problem, Robust, Termination};
use nalgebra::{Matrix2, Vector2};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("only the distortion model radialk3 can be converted, not {0}")]
    Unsupported(DistortionKind),
    #[error("nothing is seen with it")]
    NoObservations,
    #[error("its distortion cannot be inverted for {bad} of {all} observations")]
    NotInvertible { bad: usize, all: usize },
    #[error("{0}")]
    Solver(&'static str),
    #[error("an undistortion was found, but half of the observations are off by more than {0:.3}")]
    Median(f64),
}

/// A pixel, and where it would be without the lens's distortion.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    pub distorted: Vector2<f64>,
    pub undistorted: Vector2<f64>,
    /// The octave of the feature: each one halves what the pair counts.
    pub scale: f64,
}

/// How far a pixel lands from where it belongs, by the offset of the distortion's centre and
/// the parameters of [`UndistortionKind::RadialK3`]. What is far from the image's centre
/// counts more.
struct Radial {
    pair: Pair,
    weight: f64,
    /// Those of the image it is for.
    model: Undistortion,
}

fn radial(model: &Undistortion, offset: &[f64], params: &[f64]) -> Undistortion {
    let mut found = model.clone();
    found.offset = Vector2::new(offset[0], offset[1]);
    found.params = params.to_vec();
    found
}

impl CostFunction for Radial {
    fn residual_size(&self) -> usize {
        2
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let model = radial(&self.model, parameters[0], parameters[1]);
        let error = model.undistort(self.pair.distorted) - self.pair.undistorted;
        residuals.copy_from_slice((error * self.weight).as_slice());
        let Some(jacobians) = jacobians else {
            return;
        };
        let by_pixel = model.undistort_derivative(self.pair.distorted);
        let by_offset = (Matrix2::identity() - by_pixel) * self.weight;
        let (width, height) = model.size();
        let center = Vector2::new(f64::from(width), f64::from(height)) * 0.5 + model.offset;
        let from_center = self.pair.distorted - center;
        let squared = from_center.norm_squared() / (model.diagonal * model.diagonal);
        for row in 0..2 {
            for column in 0..2 {
                jacobians[0][row * 2 + column] = by_offset[(row, column)];
            }
            let mut power = squared;
            for column in 0..3 {
                jacobians[1][row * 3 + column] = self.weight * from_center[row] * power;
                power *= squared;
            }
        }
    }
}

/// The undistortion for images of a size that takes the pixels closest to where they belong,
/// and the median of what is left, in pixels of the pairs' octaves.
pub fn estimate_radial(
    (width, height): (u32, u32),
    pairs: &[Pair],
) -> Result<(Undistortion, f64), Error> {
    if pairs.is_empty() {
        return Err(Error::NoObservations);
    }
    let model = Undistortion::new(UndistortionKind::RadialK3, width, height);
    let half = Vector2::new(f64::from(width), f64::from(height)) * 0.5;
    let mut problem = Problem::default();
    let offset = problem.add_block(&[0.0; 2]);
    let params = problem.add_block(&[0.0; 3]);
    let loss = Loss::new(Robust::Huber(2.0));
    for &pair in pairs {
        let place = (pair.distorted - half).component_div(&half);
        let far = place.x.abs().max(place.y.abs());
        let cost = Radial {
            pair,
            weight: far * far / pair.scale.exp2(),
            model: model.clone(),
        };
        problem.add_residual(cost, loss, &[offset, params]);
    }
    let options = Options {
        max_iterations: 1000,
        ..Options::default()
    };
    let summary = av_solver::solve(&mut problem, &options);
    if summary.termination == Termination::Failure {
        return Err(Error::Solver(summary.message));
    }
    let found = radial(&model, problem.values(offset), problem.values(params));
    let mut errors: Vec<f64> = (pairs.iter())
        .map(|p| (found.undistort(p.distorted) - p.undistorted).norm() / p.scale.exp2())
        .collect();
    errors.sort_by(f64::total_cmp);
    Ok((found, errors[errors.len() / 2]))
}

/// Replaces the distortion of a camera by an undistortion that does the same where the scene's
/// landmarks are seen.
pub fn replace_distortion(sfm: &mut SfmData, id: IndexT) -> Result<(), Error> {
    let camera = &sfm.intrinsics[&id];
    match &camera.distortion {
        Some(distortion) if distortion.kind == DistortionKind::RadialK3 => (),
        Some(distortion) => return Err(Error::Unsupported(distortion.kind)),
        None => return Ok(()),
    }
    let distorted_pixel = |camera: &Intrinsic, p: Vector2<f64>| {
        camera.camera_to_image(camera.add_distortion(camera.image_to_camera(p)))
    };
    let mut pairs = Vec::new();
    let mut bad = 0;
    for landmark in sfm.landmarks.values() {
        for (view, observation) in &landmark.observations {
            if sfm.views.get(view).and_then(|view| view.intrinsic) != Some(id) {
                continue;
            }
            let distorted = observation.position;
            let undistorted = camera.undistorted_pixel(distorted);
            let off = (distorted_pixel(camera, undistorted) - distorted).norm();
            if off <= 1e-3 {
                pairs.push(Pair {
                    distorted,
                    undistorted,
                    scale: observation.scale,
                });
            } else {
                bad += 1;
            }
        }
    }
    let all = bad + pairs.len();
    if 10 * bad > all {
        return Err(Error::NotInvertible { bad, all });
    }
    let (found, median) = estimate_radial((camera.width, camera.height), &pairs)?;
    tracing::info!("half of the observations are off by less than {median:.4}");
    if median > 1.0 {
        return Err(Error::Median(median));
    }
    if let Some(camera) = sfm.intrinsics.get_mut(&id) {
        camera.distortion = None;
        camera.undistortion = Some(found);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (1920, 1080);

    fn truth() -> Undistortion {
        let mut truth = Undistortion::new(UndistortionKind::RadialK3, SIZE.0, SIZE.1);
        truth.offset = Vector2::new(12.0, -7.0);
        truth.params = vec![0.08, -0.03, 0.01];
        truth
    }

    fn pairs() -> Vec<Pair> {
        let truth = truth();
        (0..20 * 12)
            .map(|k| {
                let distorted =
                    Vector2::new(f64::from(k % 20) * 100.0 + 10.0, f64::from(k / 20) * 95.0);
                Pair {
                    distorted,
                    undistorted: truth.undistort(distorted),
                    scale: 0.0,
                }
            })
            .collect()
    }

    #[test]
    fn the_derivatives_are_those_of_the_residual() {
        let cost = Radial {
            pair: pairs()[33],
            weight: 0.7,
            model: truth(),
        };
        let at = [[3.0, -4.0, 0.0], [0.05, 0.02, -0.01]];
        let evaluate = |at: &[[f64; 3]; 2]| {
            let mut out = [0.0; 2];
            cost.evaluate(&[&at[0][..2], &at[1]], &mut out, None);
            out
        };
        let (mut by_offset, mut by_params) = ([0.0; 4], [0.0; 6]);
        cost.evaluate(
            &[&at[0][..2], &at[1]],
            &mut [0.0; 2],
            Some(&mut [&mut by_offset, &mut by_params]),
        );
        for (block, column) in [(0, 0), (0, 1), (1, 0), (1, 1), (1, 2)] {
            let step = if block == 0 { 1e-3 } else { 1e-6 };
            let (mut low, mut high) = (at, at);
            low[block][column] -= step;
            high[block][column] += step;
            let (low, high) = (evaluate(&low), evaluate(&high));
            for row in 0..2 {
                let expected = (high[row] - low[row]) / (2.0 * step);
                let got = if block == 0 {
                    by_offset[row * 2 + column]
                } else {
                    by_params[row * 3 + column]
                };
                assert!((got - expected).abs() < 1e-4 * expected.abs().max(1.0));
            }
        }
    }

    #[test]
    fn a_lens_is_found_from_its_pairs() {
        let (found, median) = estimate_radial(SIZE, &pairs()).unwrap();
        assert!(median < 1e-3, "{median}");
        let truth = truth();
        for pair in pairs() {
            let off = found.undistort(pair.distorted) - truth.undistort(pair.distorted);
            assert!(off.norm() < 0.02, "{off}");
        }
        assert!(estimate_radial(SIZE, &[]).is_err());
    }
}
