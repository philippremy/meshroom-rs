//! "Mapping Colour in Image Stitching Applications", Hasler and Süsstrunk 2004: a response with
//! one parameter for each channel.

use std::f64::consts::PI;

use av_solver::{CostFunction, Loss, Options, Problem, Termination, solve};
use rayon::prelude::*;

use crate::sampling::Sample;
use crate::{Curve, Error};

/// The largest parameter tried.
const LIMIT: f64 = 0.999;

/// The response of `a`, between -1 and 1, to `x`; that of `-a` is its inverse.
pub fn laguerre_function(a: f64, x: f64) -> f64 {
    let (sin, cos) = (PI * x).sin_cos();
    x + 2.0 / PI * (a * sin / (1.0 - a * cos)).atan()
}

/// Its derivatives by `a` and `x`.
fn derivatives(a: f64, x: f64) -> (f64, f64) {
    let (sin, cos) = (PI * x).sin_cos();
    let (top, bottom) = (a * sin, 1.0 - a * cos);
    let scale = 2.0 / PI / (top * top + bottom * bottom);
    (
        scale * (bottom * sin + top * cos),
        1.0 + scale * PI * (bottom * a * cos - top * a * sin),
    )
}

/// How far the response, applied to the light one image tells, is from the value in the other,
/// both ways.
struct Pair {
    values: [f64; 2],
    /// The second exposure by the first.
    ratio: f64,
}

impl CostFunction for Pair {
    fn residual_size(&self) -> usize {
        2
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        mut jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let a = parameters[0][0];
        for (i, ratio) in [self.ratio, 1.0 / self.ratio].into_iter().enumerate() {
            let (from, to) = (self.values[i], self.values[1 - i]);
            let light = laguerre_function(-a, from) * ratio;
            residuals[i] = laguerre_function(a, light) - to;
            if let Some(jacobians) = jacobians.as_deref_mut() {
                let (by_a, by_light) = derivatives(a, light);
                jacobians[0][i] = by_a - by_light * ratio * derivatives(-a, from).0;
            }
        }
    }
}

/// Where to start for these pairs: the best of evenly spaced parameters. From 0, where upstream
/// starts, the first step can lead to another minimum, close to 1.
fn best_start(pairs: &[Pair]) -> f64 {
    let cost = |a: f64| -> f64 {
        pairs
            .iter()
            .map(|pair| {
                let mut residuals = [0.0; 2];
                pair.evaluate(&[&[a]], &mut residuals, None);
                residuals[0] * residuals[0] + residuals[1] * residuals[1]
            })
            .sum()
    };
    (-19..20)
        .into_par_iter()
        .map(|i| f64::from(i) / 20.0)
        .map(|a| (cost(a), a))
        .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.abs().total_cmp(&y.1.abs())))
        .expect("there are parameters")
        .1
}

/// The response as a table of `quantization` entries.
pub fn laguerre(groups: &[Vec<Sample>], quantization: usize) -> Result<Curve, Error> {
    let mut problem = Problem::default();
    let mut parameters = [None; 3];
    for (channel, parameter) in parameters.iter_mut().enumerate() {
        let pairs: Vec<Pair> = groups
            .iter()
            .flatten()
            .flat_map(|sample| sample.descriptions.windows(2))
            .map(|pair| Pair {
                values: [0, 1].map(|i: usize| f64::from(pair[i].color[channel])),
                ratio: f64::from(pair[1].exposure) / f64::from(pair[0].exposure),
            })
            .collect();
        if pairs.is_empty() {
            return Err(Error::NoSamples);
        }
        let block = problem.add_block(&[best_start(&pairs)]);
        // The function only rises within these.
        problem.set_bounds(block, 0, -LIMIT, LIMIT);
        for pair in pairs {
            problem.add_residual(pair, Loss::SQUARED, &[block]);
        }
        *parameter = Some(block);
    }
    let parameters = parameters.map(|p| p.expect("every channel has one"));
    let options = Options {
        max_iterations: 100,
        function_tolerance: 1e-16,
        parameter_tolerance: 1e-16,
        ..Options::default()
    };
    let summary = solve(&mut problem, &options);
    if summary.termination == Termination::Failure {
        return Err(Error::Calibration(summary.message));
    }
    let found = parameters.map(|p| problem.values(p)[0]);
    tracing::info!("Laguerre parameters: {found:?}");
    if found.iter().any(|a| a.abs() >= LIMIT) {
        return Err(Error::Calibration(
            "it is not one the laguerre method can describe",
        ));
    }
    let last = (quantization - 1) as f64;
    Ok(Curve {
        channels: found.map(|a| {
            (0..quantization)
                .map(|i| laguerre_function(-a, i as f64 / last) as f32)
                .collect()
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derivatives_match_differences() {
        for a in [-0.9, -0.3, 0.0, 0.5, 0.8] {
            for x in [0.0, 0.2, 0.5, 0.9, 1.0] {
                let h = 1e-6;
                let f = laguerre_function;
                let (by_a, by_x) = derivatives(a, x);
                assert!((by_a - (f(a + h, x) - f(a - h, x)) / (2.0 * h)).abs() < 1e-7);
                assert!((by_x - (f(a, x + h) - f(a, x - h)) / (2.0 * h)).abs() < 1e-7);
                assert!((f(-a, f(a, x)) - x).abs() < 1e-12);
            }
        }
    }
}
