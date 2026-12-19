//! Ceres's trust region minimiser with its Levenberg-Marquardt strategy, step for step.

use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::line_search::{Sample, armijo};
use crate::problem::{CostFunction, Layout, Problem};
use crate::schur::Reduced;

const INITIAL_RADIUS: f64 = 1e4;
const MAX_RADIUS: f64 = 1e16;
const MIN_RADIUS: f64 = 1e-32;
const MIN_QUALITY: f64 = 1e-3;
const MIN_DIAGONAL: f64 = 1e-6;
const MAX_DIAGONAL: f64 = 1e32;

/// Ceres's defaults.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub max_iterations: usize,
    pub function_tolerance: f64,
    pub gradient_tolerance: f64,
    pub parameter_tolerance: f64,
    /// How many steps in a row may fail to be computed.
    pub max_invalid_steps: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_iterations: 50,
            function_tolerance: 1e-6,
            gradient_tolerance: 1e-10,
            parameter_tolerance: 1e-8,
            max_invalid_steps: 5,
        }
    }
}

/// The state after one iteration, as in Ceres's `IterationSummary`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Iteration {
    pub cost: f64,
    pub cost_change: f64,
    pub gradient_max_norm: f64,
    pub step_norm: f64,
    pub relative_decrease: f64,
    pub radius: f64,
    pub valid: bool,
    pub successful: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Termination {
    Convergence,
    NoConvergence,
    Failure,
}

#[derive(Clone, Debug)]
pub struct Summary {
    /// The start and then every iteration that did not end the solve.
    pub iterations: Vec<Iteration>,
    pub termination: Termination,
    pub message: &'static str,
    /// The number of residuals.
    pub residuals: usize,
    pub initial_cost: f64,
    pub final_cost: f64,
    pub total_time: Duration,
    pub jacobian_time: Duration,
    pub residual_time: Duration,
    pub linear_time: Duration,
}

/// Where the minimiser is: the parameters and what was evaluated there.
struct Point {
    x: Vec<f64>,
    cost: f64,
    residuals: Vec<f64>,
    /// By the scaled columns.
    jacobian: Vec<f64>,
    gradient: Vec<f64>,
}

struct Minimizer<'a, C> {
    problem: &'a Problem<C>,
    layout: Layout,
    /// Jacobi scaling, set from the first Jacobian.
    scale: Vec<f64>,
    jacobian_time: Duration,
    residual_time: Duration,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

impl<C: CostFunction> Minimizer<'_, C> {
    fn cost(&mut self, x: &[f64]) -> f64 {
        let start = Instant::now();
        let cost = self.problem.cost(&self.layout, x);
        self.residual_time += start.elapsed();
        cost
    }

    /// The columns of the block that starts at each entry: calls `visit` with each row's
    /// residual, its columns' first number and its entries.
    fn rows(&self, mut visit: impl FnMut(usize, usize, std::ops::Range<usize>)) {
        let layout = &self.layout;
        for (at, &residual) in layout.included.iter().enumerate() {
            let rows = layout.rows[at]..layout.rows[at + 1];
            let mut entry = layout.entries[at];
            for block in self.problem.moving(residual, layout) {
                let width = self.problem.blocks[block].tangent_size();
                for row in rows.clone() {
                    visit(row, layout.column[block], entry..entry + width);
                    entry += width;
                }
            }
        }
    }

    /// The point at `x`: residuals, gradient, and the Jacobian with its columns scaled.
    fn evaluate(&mut self, x: Vec<f64>) -> Point {
        let start = Instant::now();
        let layout = &self.layout;
        let mut residuals = vec![0.0; layout.rows[layout.included.len()]];
        let mut jacobian = vec![0.0; layout.entries[layout.included.len()]];
        let cost = self
            .problem
            .evaluate(layout, &x, &mut residuals, &mut jacobian);
        let mut gradient = vec![0.0; layout.columns];
        self.rows(|row, column, entries| {
            for (g, j) in gradient[column..].iter_mut().zip(&jacobian[entries]) {
                *g += j * residuals[row];
            }
        });
        if self.scale.is_empty() {
            let squares = self.column_squares(&jacobian);
            self.scale = squares.iter().map(|&s| 1.0 / (1.0 + s.sqrt())).collect();
        }
        self.scale_columns(&mut jacobian);
        self.jacobian_time += start.elapsed();
        Point {
            x,
            cost,
            residuals,
            jacobian,
            gradient,
        }
    }

    fn column_squares(&self, jacobian: &[f64]) -> Vec<f64> {
        let mut squares = vec![0.0; self.layout.columns];
        self.rows(|_, column, entries| {
            for (s, j) in squares[column..].iter_mut().zip(&jacobian[entries]) {
                *s += j * j;
            }
        });
        squares
    }

    fn scale_columns(&self, jacobian: &mut [f64]) {
        let mut rest = jacobian;
        let mut done = 0;
        let scale = &self.scale;
        self.rows(|_, column, entries| {
            let (head, tail) = std::mem::take(&mut rest).split_at_mut(entries.end - done);
            for (j, s) in head[entries.start - done..]
                .iter_mut()
                .zip(&scale[column..])
            {
                *j *= s;
            }
            done = entries.end;
            rest = tail;
        });
    }

    /// `(cost - ½|f + J step|²)`, the decrease the linear model promises.
    fn model_cost_change(&self, point: &Point, step: &[f64]) -> f64 {
        let mut model = vec![0.0; point.residuals.len()];
        self.rows(|row, column, entries| {
            model[row] += dot(&point.jacobian[entries], &step[column..]);
        });
        -model
            .iter()
            .zip(&point.residuals)
            .map(|(m, r)| m * (r + m / 2.0))
            .sum::<f64>()
    }

    fn plus(&self, x: &[f64], delta: &[f64]) -> Vec<f64> {
        let mut moved = vec![0.0; x.len()];
        self.problem.plus(&self.layout, x, delta, &mut moved);
        moved
    }

    /// The norm over the moving blocks of `a - b`.
    fn distance(&self, a: &[f64], b: &[f64]) -> f64 {
        self.moving_numbers()
            .map(|i| (a[i] - b[i]) * (a[i] - b[i]))
            .sum::<f64>()
            .sqrt()
    }

    fn moving_numbers(&self) -> impl Iterator<Item = usize> + '_ {
        self.layout.active.iter().flat_map(|&index| {
            let block = &self.problem.blocks[index];
            block.offset..block.offset + block.size
        })
    }

    /// How far a step down the gradient would go, within the bounds.
    fn gradient_max_norm(&self, point: &Point) -> f64 {
        let negative: Vec<f64> = point.gradient.iter().map(|g| -g).collect();
        let moved = self.plus(&point.x, &negative);
        self.moving_numbers()
            .map(|i| (point.x[i] - moved[i]).abs())
            .fold(0.0, f64::max)
    }

    /// The part of the step `delta` to take so that the cost decreases, within the bounds,
    /// and the cost there.
    fn search(&mut self, point: &Point, delta: &[f64]) -> Option<(f64, f64)> {
        let initial_gradient = dot(&point.gradient, delta);
        let initial = Sample {
            x: 0.0,
            value: point.cost,
            gradient: Some(initial_gradient),
        };
        let largest = delta.iter().fold(0.0f64, |m, d| m.max(d.abs()));
        // Both closures need the minimiser.
        let this = std::cell::RefCell::new(self);
        let scaled = |a: f64| -> Vec<f64> { delta.iter().map(|d| a * d).collect() };
        armijo(
            initial,
            initial_gradient,
            largest,
            |a| {
                let mut this = this.borrow_mut();
                let x = this.plus(&point.x, &scaled(a));
                this.cost(&x)
            },
            |a| {
                let mut this = this.borrow_mut();
                let x = this.plus(&point.x, &scaled(a));
                let there = this.evaluate(x);
                Some(dot(&there.gradient, delta)).filter(|g| g.is_finite())
            },
        )
    }
}

/// Ceres's `TrustRegionStepEvaluator` for monotonic steps: how good a step was, as the decrease
/// it gave over the decrease promised, also over all steps since the reference point.
struct StepEvaluator {
    minimum: f64,
    current: f64,
    reference: f64,
    candidate: f64,
    reference_change: f64,
    candidate_change: f64,
}

impl StepEvaluator {
    fn new(cost: f64) -> Self {
        Self {
            minimum: cost,
            current: cost,
            reference: cost,
            candidate: cost,
            reference_change: 0.0,
            candidate_change: 0.0,
        }
    }

    fn quality(&self, cost: f64, model_change: f64) -> f64 {
        if cost >= f64::MAX {
            return -f64::MAX;
        }
        let relative = (self.current - cost) / model_change;
        let historical = (self.reference - cost) / (self.reference_change + model_change);
        relative.max(historical)
    }

    fn accept(&mut self, cost: f64, model_change: f64) {
        self.current = cost;
        self.candidate_change += model_change;
        self.reference_change += model_change;
        let mut nonmonotonic = 1;
        if cost < self.minimum {
            self.minimum = cost;
            nonmonotonic = 0;
            self.candidate = cost;
            self.candidate_change = 0.0;
        } else if cost > self.candidate {
            self.candidate = cost;
            self.candidate_change = 0.0;
        }
        if nonmonotonic == 0 {
            self.reference = self.candidate;
            self.reference_change = self.candidate_change;
        }
    }
}

/// Minimises the cost of the problem, leaving its blocks at the best point found.
pub fn solve<C: CostFunction>(problem: &mut Problem<C>, options: &Options) -> Summary {
    let start = Instant::now();
    let layout = problem.layout();
    let reduced = Reduced::new(problem, &layout);
    let constrained = problem.is_constrained(&layout);
    let residuals = layout.rows[layout.included.len()];
    let fixed_cost = problem.fixed_cost(&layout, &problem.values);
    let mut linear_time = Duration::ZERO;

    let mut minimizer = Minimizer {
        problem,
        layout,
        scale: Vec::new(),
        jacobian_time: Duration::ZERO,
        residual_time: Duration::ZERO,
    };
    let mut x = minimizer.problem.values.clone();
    if constrained {
        // The start is brought within the bounds.
        x = minimizer.plus(&x, &vec![0.0; minimizer.layout.columns]);
    }
    let mut point = minimizer.evaluate(x);
    let initial_cost = point.cost + fixed_cost;

    let mut radius = INITIAL_RADIUS;
    let mut decrease = 2.0;
    let mut diagonal: Vec<f64> = Vec::new();
    let mut evaluator = StepEvaluator::new(point.cost);
    let mut iterations = Vec::new();
    let mut invalid = 0;
    let mut succeeded_once = false;
    let mut iteration = Iteration {
        cost: initial_cost,
        gradient_max_norm: minimizer.gradient_max_norm(&point),
        valid: true,
        successful: true,
        ..Iteration::default()
    };
    let mut best = point.x.clone();
    let mut best_cost = point.cost;

    let (termination, message) = loop {
        // The end of the last iteration.
        if iteration.successful && point.cost < best_cost {
            best_cost = point.cost;
            best.copy_from_slice(&point.x);
        }
        iteration.radius = radius;
        iterations.push(iteration);
        if iterations.len() > options.max_iterations {
            break (Termination::NoConvergence, "maximum number of iterations");
        }
        if iteration.successful && iteration.gradient_max_norm <= options.gradient_tolerance {
            break (Termination::Convergence, "gradient tolerance");
        }
        if radius <= MIN_RADIUS {
            break (Termination::Convergence, "minimum trust region radius");
        }
        let previous_gradient = iteration.gradient_max_norm;
        iteration = Iteration::default();

        // The step of the linear model, kept within the radius by damping.
        let time = Instant::now();
        if diagonal.is_empty() {
            diagonal = minimizer
                .column_squares(&point.jacobian)
                .iter()
                .map(|s| s.clamp(MIN_DIAGONAL, MAX_DIAGONAL))
                .collect();
        }
        // Ceres takes the square root and the solver squares it again.
        let damping: Vec<f64> = diagonal
            .par_iter()
            .map(|d| {
                let root = (d / radius).sqrt();
                root * root
            })
            .collect();
        let step = reduced
            .solve(
                &minimizer.layout,
                &point.residuals,
                &point.jacobian,
                &damping,
            )
            .map(|y| y.iter().map(|v| -v).collect::<Vec<f64>>());
        let model_change = step
            .as_ref()
            .map_or(0.0, |step| minimizer.model_cost_change(&point, step));
        linear_time += time.elapsed();

        let Some(step) = step.filter(|_| model_change > 0.0) else {
            invalid += 1;
            if invalid >= options.max_invalid_steps {
                break (Termination::Failure, "too many steps could not be computed");
            }
            radius /= decrease;
            decrease *= 2.0;
            iteration.cost = point.cost + fixed_cost;
            iteration.gradient_max_norm = previous_gradient;
            continue;
        };
        invalid = 0;
        iteration.valid = true;

        let mut delta: Vec<f64> = step
            .iter()
            .zip(&minimizer.scale)
            .map(|(s, c)| s * c)
            .collect();
        let mut searched = None;
        if constrained && let Some((part, cost)) = minimizer.search(&point, &delta) {
            delta.iter_mut().for_each(|d| *d *= part);
            searched = Some(cost);
        }
        let candidate = minimizer.plus(&point.x, &delta);
        let mut candidate_cost = searched.unwrap_or_else(|| minimizer.cost(&candidate));
        if !candidate_cost.is_finite() {
            candidate_cost = f64::MAX;
        }

        if succeeded_once {
            let x_norm = minimizer
                .moving_numbers()
                .map(|i| point.x[i] * point.x[i])
                .sum::<f64>()
                .sqrt();
            iteration.step_norm = minimizer.distance(&point.x, &candidate);
            if iteration.step_norm
                <= options.parameter_tolerance * (x_norm + options.parameter_tolerance)
            {
                break (Termination::Convergence, "parameter tolerance");
            }
        }
        iteration.cost_change = point.cost - candidate_cost;
        if iteration.cost_change.abs() <= options.function_tolerance * point.cost {
            break (Termination::Convergence, "function tolerance");
        }

        iteration.relative_decrease = evaluator.quality(candidate_cost, model_change);
        if iteration.relative_decrease > MIN_QUALITY {
            succeeded_once = true;
            point = minimizer.evaluate(candidate);
            iteration.successful = true;
            iteration.cost = point.cost + fixed_cost;
            iteration.gradient_max_norm = minimizer.gradient_max_norm(&point);
            let good = 2.0 * iteration.relative_decrease - 1.0;
            radius = (radius / (1.0 - good.powi(3)).max(1.0 / 3.0)).min(MAX_RADIUS);
            decrease = 2.0;
            diagonal.clear();
            evaluator.accept(candidate_cost, model_change);
        } else {
            iteration.cost = candidate_cost + fixed_cost;
            iteration.gradient_max_norm = previous_gradient;
            radius /= decrease;
            decrease *= 2.0;
        }
    };

    let summary = Summary {
        iterations,
        termination,
        message,
        residuals,
        initial_cost,
        final_cost: best_cost + fixed_cost,
        total_time: start.elapsed(),
        jacobian_time: minimizer.jacobian_time,
        residual_time: minimizer.residual_time,
        linear_time,
    };
    problem.values = best;
    summary
}
