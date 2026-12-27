//! Robust estimation and graph helpers.
//!
//! Ports the upstream modules: robustEstimation, graph.

mod acransac;
pub mod graph;
mod loransac;
mod max_flow;
pub mod random;

pub use acransac::{Estimate, acransac};
pub use loransac::lo_ransac;
pub use max_flow::MaxFlow;

/// A model to be estimated from data points, most of which may not fit it.
pub trait Kernel {
    type Model: Clone;

    /// How many points determine a model.
    fn min_samples(&self) -> usize;
    /// How many models one such sample can give.
    fn max_models(&self) -> usize;
    /// The number of data points.
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// The models through the given points, appended to `models`.
    fn fit(&self, sample: &[usize], models: &mut Vec<Self::Model>);
    /// The squared error of one point.
    fn error(&self, index: usize, model: &Self::Model) -> f64;
    /// The squared errors of all points.
    fn errors(&self, model: &Self::Model, errors: &mut Vec<f64>) {
        errors.clear();
        errors.extend((0..self.len()).map(|i| self.error(i, model)));
    }
    /// Turns a model of the normalised points into one of the original points.
    fn unnormalize(&self, model: &mut Self::Model);
}

/// What the a-contrario estimation needs to know of the errors.
pub trait ContrarioKernel: Kernel {
    /// Log10 of the probability that a random point is within a distance of one of the model.
    fn log_alpha0(&self) -> f64;
    /// 1 for a distance to a line, 2 for a distance to a point.
    fn error_dimension(&self) -> f64;
    /// The factor from pixels to the units of [`Kernel::error`].
    fn threshold_normalizer(&self) -> f64;
    /// From an error of [`Kernel::errors`] back to the threshold reported.
    fn unnormalize_error(&self, error: f64) -> f64;
    /// The distance that an error stands for. Errors are squared distances unless a kernel
    /// says otherwise.
    fn distance(&self, error: f64) -> f64 {
        error.sqrt()
    }
    /// The largest error that is within `precision`.
    fn largest_error(&self, precision: f64) -> f64 {
        precision * precision * self.threshold_normalizer() * self.threshold_normalizer()
    }
}

/// A kernel that can also fit a model to many points by least squares.
pub trait LeastSquaresKernel: Kernel {
    /// How many points the least squares fit needs.
    fn min_samples_least_squares(&self) -> usize;
    fn fit_least_squares(
        &self,
        indices: &[usize],
        weights: Option<&[f64]>,
        models: &mut Vec<Self::Model>,
    );
}
