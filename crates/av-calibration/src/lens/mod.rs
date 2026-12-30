//! Calibrating the distortion of a lens from images of checkerboards, of which nothing else needs
//! to be known.
//!
//! What is straight in the scene must be straight in the image without the distortion, so first
//! the model is fitted to the lines of the boards: rows, columns and diagonals. That does not show
//! how much an anamorphic lens squeezes the image, as lines stay straight then. For it the boards
//! are placed in space, with squares that are square.

mod boards;
mod lines;

use std::f64::consts::FRAC_PI_2;

use av_camera::{InitMode, Intrinsic, Projection, Undistortion, UndistortionKind};
use av_solver::{CostFunction, Manifold, Options, Summary, Termination};
use nalgebra::Vector2;

use crate::checkerboard::Checkerboards;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("only the lens of a pinhole camera can be calibrated")]
    NotPinhole,
    #[error("the model {0} cannot be calibrated")]
    Unsupported(UndistortionKind),
    #[error("no line of a checkerboard is long enough")]
    NoLines,
    #[error("the solver failed: {0}")]
    Solver(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub kind: UndistortionKind,
    /// How many times as wide as high the pixels are.
    pub pixel_aspect: f64,
    /// Whether the images already have square pixels again.
    pub desqueezed: bool,
    /// Whether to find the squeeze of an anamorphic lens too.
    pub squeeze: bool,
    /// Whether the centre of the distortion is that of the image.
    pub lock_center: bool,
}

/// How far, in pixels, corners are from where the model wants them. Corners found only in a
/// smaller image count less.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Statistics {
    pub mean: f64,
    pub deviation: f64,
    pub median: f64,
    /// Nine of ten are below.
    pub last_decile: f64,
    pub max: f64,
}

impl Statistics {
    fn of(mut errors: Vec<f64>) -> Self {
        if errors.is_empty() {
            return Self::default();
        }
        errors.sort_by(f64::total_cmp);
        let count = errors.len();
        let mean = errors.iter().sum::<f64>() / count as f64;
        let squares = errors.iter().map(|e| e * e).sum::<f64>() / count as f64;
        Self {
            mean,
            deviation: (squares - mean * mean).max(0.0).sqrt(),
            median: errors[count / 2],
            last_decile: errors[(count as f64 * 0.9) as usize],
            max: errors[count - 1],
        }
    }

    fn log(&self) {
        tracing::info!(
            "Distances in pixels: mean {:.4} (deviation {:.4}), median {:.4}, last decile {:.4}, \
             largest {:.4}",
            self.mean,
            self.deviation,
            self.median,
            self.last_decile,
            self.max
        );
    }
}

/// The camera with the undistortion found from what its images show.
pub fn calibrate(
    camera: &Intrinsic,
    views: &[&Checkerboards],
    settings: &Settings,
) -> Result<(Intrinsic, Statistics), Error> {
    if camera.projection != Projection::Pinhole {
        return Err(Error::NotPinhole);
    }
    let mut model = Undistortion::new(settings.kind, camera.width, camera.height);
    model.set_pixel_aspect_ratio(settings.pixel_aspect);
    model.set_desqueezed(settings.desqueezed);

    let lines: Vec<lines::Line> = views.iter().flat_map(|view| lines::of(view)).collect();
    if lines.is_empty() {
        return Err(Error::NoLines);
    }

    // The coefficients to find at each stage, the coarse ones first. The squeeze is not among
    // them: straight lines say nothing about it.
    let polynomial = |count: usize| (0..count).collect::<Vec<_>>();
    let mut stages = match settings.kind {
        UndistortionKind::Anamorphic4 | UndistortionKind::Anamorphic4Fisheye => {
            vec![polynomial(4), polynomial(10), polynomial(11)]
        }
        UndistortionKind::ClassicLd => vec![vec![0, 2, 3, 4], polynomial(5)],
        UndistortionKind::Radial4 => vec![vec![0], polynomial(6)],
        kind @ UndistortionKind::RadialK3 => return Err(Error::Unsupported(kind)),
    };
    let is_fisheye = settings.kind == UndistortionKind::Anamorphic4Fisheye;
    if is_fisheye {
        model.params[FISHEYE_FOCAL] = first_focal(camera, &model, &lines);
        for stage in &mut stages[1..] {
            stage.push(FISHEYE_FOCAL);
        }
    }

    let mut statistics = Statistics::default();
    let last = stages.len() - 1;
    for (i, free) in stages.iter().enumerate() {
        // Far from the solution the centre would drift away.
        let lock_center = settings.lock_center || i < last;
        statistics = lines::fit(&mut model, &lines, free, lock_center)?;
        statistics.log();
    }

    if settings.squeeze && is_anamorphic(settings.kind) {
        let boards: Vec<boards::Points> = views.iter().flat_map(|view| boards::of(view)).collect();
        let mut everything = polynomial(12);
        if is_fisheye {
            everything.push(FISHEYE_FOCAL);
        }
        // The turn of the lens and the squeeze first.
        for free in [vec![TURN, SQUEEZE], everything] {
            statistics = boards::fit(&mut model, &boards, &free, settings.lock_center)?;
            statistics.log();
        }
    }

    let mut camera = camera.clone();
    camera.distortion = None;
    camera.distortion_initialization_mode = InitMode::Calibrated;
    camera.undistortion = Some(model);
    Ok((camera, statistics))
}

fn is_anamorphic(kind: UndistortionKind) -> bool {
    matches!(
        kind,
        UndistortionKind::Anamorphic4 | UndistortionKind::Anamorphic4Fisheye
    )
}

/// Which parameter of the fisheye model is its focal length.
const FISHEYE_FOCAL: usize = 13;

/// How wide the image is without the squeeze, on the sensor.
fn filmback(camera: &Intrinsic, model: &Undistortion) -> f64 {
    if model.is_desqueezed() {
        camera.sensor_width
    } else {
        camera.sensor_width * model.pixel_aspect_ratio()
    }
}

/// The focal length in millimetres that a fisheye model stands for, if the sensor is known.
pub fn equivalent_focal(camera: &Intrinsic) -> Option<f64> {
    let model = (camera.undistortion.as_ref())
        .filter(|model| model.kind == UndistortionKind::Anamorphic4Fisheye)?;
    let pixels = model.params.get(FISHEYE_FOCAL)? * model.diagonal;
    let size = f64::from(camera.width.max(camera.height));
    (camera.sensor_width > 0.0).then(|| pixels / size * filmback(camera, model))
}

/// How much an anamorphic model widens the image besides its pixels' aspect ratio.
pub fn squeeze(model: &Undistortion) -> Option<f64> {
    is_anamorphic(model.kind).then(|| model.params[SQUEEZE])
}

/// Where to start looking for the fisheye's focal length: at the one the images say, but with
/// every corner well in front of the camera.
fn first_focal(camera: &Intrinsic, model: &Undistortion, lines: &[lines::Line]) -> f64 {
    let millimetres = camera.initial_focal_length();
    let focal = if millimetres > 0.0 && camera.sensor_width > 0.0 {
        let size = f64::from(camera.width.max(camera.height));
        millimetres / filmback(camera, model) * size / model.diagonal
    } else {
        tracing::warn!(
            "The focal length or the size of the sensor is unknown: the search for the lens's \
             focal length starts at a field of view of about 115 degrees."
        );
        1.0
    };
    let (width, height) = model.size();
    let center = Vector2::new(f64::from(width), f64::from(height)) * 0.5;
    let ratio = if model.is_desqueezed() {
        1.0
    } else {
        model.pixel_aspect_ratio()
    };
    let radius = (lines.iter().flatten())
        .map(|point| {
            let p = point.position - center;
            p.x.hypot(p.y / ratio) / model.diagonal
        })
        .fold(0.0, f64::max);
    let smallest = radius / (0.8 * FRAC_PI_2);
    if focal < smallest {
        tracing::warn!(
            "With the focal length of the images some corners are too far from the axis: the \
             search starts at {smallest:.4} instead of {focal:.4}."
        );
    }
    focal.max(smallest)
}

/// A corner of a board, and what one pixel there counts.
#[derive(Clone, Copy, Debug)]
struct Point {
    position: Vector2<f64>,
    weight: f64,
}

/// Which parameters of the anamorphic models are the turn of the lens and its squeeze.
const TURN: usize = 10;
const SQUEEZE: usize = 11;

/// How far, in radians, a lens may well be turned: less costs next to nothing, more a lot.
const LIKELY_TURN: f64 = 0.3;

/// What a fit wants, and with it a lens that is hardly turned: if little is seen of its image, one
/// turned by 90 degrees, with other coefficients and squeeze, does as well.
enum Wish<C> {
    Fit(C),
    /// By the model's parameters.
    Upright,
}

impl<C: CostFunction> CostFunction for Wish<C> {
    fn residual_size(&self) -> usize {
        match self {
            Self::Fit(cost) => cost.residual_size(),
            Self::Upright => 1,
        }
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        if let Self::Fit(cost) = self {
            cost.evaluate(parameters, residuals, jacobians);
            return;
        }
        let turn = parameters[0][TURN] / LIKELY_TURN;
        residuals[0] = turn.powi(3);
        if let Some(jacobians) = jacobians {
            jacobians[0][TURN] = 3.0 * turn * turn / LIKELY_TURN;
        }
    }
}

/// Lets only some of a block's numbers change.
struct Subset {
    size: usize,
    free: Vec<usize>,
}

impl Manifold for Subset {
    fn tangent_size(&self) -> usize {
        self.free.len()
    }

    fn plus(&self, x: &[f64], delta: &[f64], moved: &mut [f64]) {
        moved.copy_from_slice(x);
        for (&i, d) in self.free.iter().zip(delta) {
            moved[i] += d;
        }
    }

    fn plus_jacobian(&self, _x: &[f64], jacobian: &mut [f64]) {
        jacobian.fill(0.0);
        for (column, &i) in self.free.iter().enumerate() {
            debug_assert!(i < self.size);
            jacobian[i * self.free.len() + column] = 1.0;
        }
    }
}

/// Runs a fit until the step to a rectilinear image, if the model has one, no longer changes what
/// each point counts. `weigh` says that for a model, and `fit` improves the model with it.
fn with_scaling<W>(
    model: &mut Undistortion,
    weigh: impl Fn(&Undistortion) -> Vec<W>,
    change: impl Fn(&W, &W) -> f64,
    mut fit: impl FnMut(&mut Undistortion, &[W]) -> Result<(), Error>,
) -> Result<(), Error> {
    let rounds = if model.kind == UndistortionKind::Anamorphic4Fisheye {
        3
    } else {
        1
    };
    let mut weights = weigh(model);
    for round in 1..=rounds {
        fit(model, &weights)?;
        if round < rounds {
            let next = weigh(model);
            let largest = (weights.iter().zip(&next))
                .map(|(a, b)| change(a, b))
                .fold(0.0, f64::max);
            if largest < 1e-3 {
                break;
            }
            weights = next;
        }
    }
    Ok(())
}

/// Tighter than usual, as the last digits cost next to nothing here.
fn options() -> Options {
    Options {
        max_iterations: 1000,
        function_tolerance: 1e-10,
        ..Options::default()
    }
}

fn check(summary: &Summary) -> Result<(), Error> {
    if summary.termination == Termination::Failure || !summary.final_cost.is_finite() {
        return Err(Error::Solver(summary.message));
    }
    tracing::debug!(
        "{} after {} iterations, cost {} to {}",
        summary.message,
        summary.iterations.len(),
        summary.initial_cost,
        summary.final_cost
    );
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/lens/mod.rs"]
mod tests;
