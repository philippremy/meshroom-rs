//! Sparse nonlinear least squares, for bundle adjustment.
//!
//! It takes the place of Ceres, and takes the steps Ceres takes: a Levenberg-Marquardt trust
//! region on Jacobian columns scaled once, Huber's loss by Triggs' correction, a projected line
//! search where parameters have bounds, and Ceres's stopping rules. Blocks marked as eliminated
//! (the points) are taken out of each linear system by the Schur complement.
//!
//! Results do not depend on the number of threads.

mod line_search;
mod minimize;
mod problem;
mod schur;

pub use minimize::{Iteration, Options, Summary, Termination, solve};
pub use problem::{
    BlockId, CostFunction, Linearization, Loss, MAX_BLOCKS, Manifold, Problem, Robust,
};
