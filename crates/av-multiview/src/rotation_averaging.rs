//! The rotations of cameras from the relative rotations of pairs of them. Ports
//! `multiview/rotationAveraging`.

use std::collections::BTreeMap;

use av_camera::{inverse_left_jacobian, left_jacobian, rotation_exp, rotation_vector};
use av_core::IndexT;
use av_graph::largest_component;
use av_numeric::svd::svd;
use av_solver::{CostFunction, Loss, Options, Problem, Robust, Termination};
use nalgebra::{DMatrix, DVector, Matrix3, Vector3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Of the errors' absolute values, then reweighted least squares (Chatterjee and Govindu,
    /// "Efficient and Robust Large-Scale Rotation Averaging").
    L1,
    /// Least squares over matrices (Martinec, "Robust Multiview Reconstruction", 6.7.2), then
    /// refined over rotations with a robust loss.
    L2,
}

/// A measured rotation from the frame of one camera to that of another.
#[derive(Clone, Copy, Debug)]
pub struct Relation {
    pub first: IndexT,
    pub second: IndexT,
    pub second_from_first: Matrix3<f64>,
    pub weight: f64,
}

/// A relation between cameras numbered from 0.
#[derive(Clone, Copy)]
struct Link {
    i: usize,
    j: usize,
    rotation: Matrix3<f64>,
    weight: f64,
}

/// How far the rotation between two views, `[rotation vector, ...]` each, is from a given one:
/// the rotation vector of `R2 R1' M'`, times a weight.
pub struct RelativeRotation {
    pub second_from_first: Matrix3<f64>,
    pub weight: f64,
}

impl CostFunction for RelativeRotation {
    fn residual_size(&self) -> usize {
        3
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let turns = [
            Vector3::from_column_slice(&parameters[0][..3]),
            Vector3::from_column_slice(&parameters[1][..3]),
        ];
        let between = rotation_exp(&turns[1]) * rotation_exp(&turns[0]).transpose();
        let error = rotation_vector(&(between * self.second_from_first.transpose()));
        residuals.copy_from_slice((error * self.weight).as_slice());
        let Some(jacobians) = jacobians else {
            return;
        };
        let by_turn = inverse_left_jacobian(&error) * self.weight;
        let by = [
            -by_turn * between * left_jacobian(&turns[0]),
            by_turn * left_jacobian(&turns[1]),
        ];
        for (block, by) in by.iter().enumerate() {
            let width = parameters[block].len();
            for i in 0..3 {
                for j in 0..3 {
                    jacobians[block][i * width + j] = by[(i, j)];
                }
            }
        }
    }
}

/// The rotation of every camera, up to one common rotation. Only cameras of the largest part
/// that the relations connect get one: how the others are turned to them is not known.
/// `None` if the relations have no solution.
pub fn average(relations: &[Relation], method: Method) -> Option<BTreeMap<IndexT, Matrix3<f64>>> {
    average_until(relations, method, &Options::default())
}

/// As `average`, with `options` for when the refinement of `Method::L2` ends.
pub fn average_until(
    relations: &[Relation],
    method: Method,
    options: &Options,
) -> Option<BTreeMap<IndexT, Matrix3<f64>>> {
    let pairs: Vec<_> = relations.iter().map(|r| (r.first, r.second)).collect();
    let cameras: BTreeMap<IndexT, usize> = largest_component(&pairs).into_iter().zip(0..).collect();
    let links: Vec<Link> = relations
        .iter()
        .filter(|r| r.first != r.second && r.weight > 0.0)
        .filter_map(|r| {
            Some(Link {
                i: *cameras.get(&r.first)?,
                j: *cameras.get(&r.second)?,
                rotation: r.second_from_first,
                weight: r.weight,
            })
        })
        .collect();
    if links.is_empty() {
        return None;
    }
    let rotations = match method {
        Method::L1 => {
            let mut rotations = along_spanning_tree(&links, cameras.len());
            refine_l1(&links, &mut rotations).then_some(rotations)?
        }
        Method::L2 => {
            let rotations = least_squares(&links, cameras.len())?;
            refine_l2(&links, &rotations, options)?
        }
    };
    Some(cameras.into_keys().zip(rotations).collect())
}

/// Minimises the sum of `|w (Rj - Rij Ri)|²` over matrices, and takes the rotations nearest to
/// the solution. The first is the identity.
fn least_squares(links: &[Link], count: usize) -> Option<Vec<Matrix3<f64>>> {
    let mut normal = DMatrix::zeros(3 * count, 3 * count);
    for link in links {
        let squared = link.weight * link.weight;
        let cross = link.rotation * squared;
        let mut add = |row: usize, column: usize, m: &Matrix3<f64>| {
            let mut view = normal.fixed_view_mut::<3, 3>(3 * row, 3 * column);
            view += m;
        };
        add(
            link.i,
            link.i,
            &(link.rotation.transpose() * link.rotation * squared),
        );
        add(link.j, link.j, &(Matrix3::identity() * squared));
        add(link.j, link.i, &-cross);
        add(link.i, link.j, &-cross.transpose());
    }
    // Of a symmetric positive matrix, the singular vectors are the eigenvectors.
    let found = svd(&normal)?;
    let last = 3 * count - 1;
    let mut rotations = Vec::with_capacity(count);
    for camera in 0..count {
        let columns = [last, last - 1, last - 2]
            .map(|c| found.v.fixed_view::<3, 1>(3 * camera, c).into_owned());
        let nearest = svd(&Matrix3::from_columns(&columns))?;
        rotations.push(nearest.u() * nearest.v.transpose());
    }
    // This also makes rotations of what may all be reflections.
    let first = rotations[0].transpose();
    for rotation in &mut rotations {
        *rotation *= first;
    }
    Some(rotations)
}

/// Minimises the angles between the rotations and the relations.
fn refine_l2(
    links: &[Link],
    rotations: &[Matrix3<f64>],
    options: &Options,
) -> Option<Vec<Matrix3<f64>>> {
    /// About 2 degrees.
    const WIDTH: f64 = 0.03;
    let mut problem = Problem::default();
    let blocks: Vec<_> = rotations
        .iter()
        .map(|r| problem.add_block(rotation_vector(r).as_slice()))
        .collect();
    for link in links {
        let cost = RelativeRotation {
            second_from_first: link.rotation,
            weight: link.weight,
        };
        let loss = Loss::new(Robust::SoftLOne(link.weight * WIDTH));
        problem.add_residual(cost, loss, &[blocks[link.i], blocks[link.j]]);
    }
    let options = Options {
        max_invalid_steps: 10,
        ..*options
    };
    let summary = av_solver::solve(&mut problem, &options);
    (summary.termination != Termination::Failure).then(|| {
        blocks
            .iter()
            .map(|&block| rotation_exp(&Vector3::from_column_slice(problem.values(block))))
            .collect()
    })
}

/// Each rotation from that of its neighbour in the tree of the relations with most weight,
/// starting from the first camera, which gets the identity.
fn along_spanning_tree(links: &[Link], count: usize) -> Vec<Matrix3<f64>> {
    let mut order: Vec<&Link> = links.iter().collect();
    order.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    let mut part: Vec<usize> = (0..count).collect();
    let mut tree: Vec<Vec<(usize, Matrix3<f64>)>> = vec![Vec::new(); count];
    for link in order {
        let (a, b) = (part[link.i], part[link.j]);
        if a != b {
            for p in &mut part {
                if *p == b {
                    *p = a;
                }
            }
            tree[link.i].push((link.j, link.rotation));
            tree[link.j].push((link.i, link.rotation.transpose()));
        }
    }
    let mut rotations = vec![None; count];
    rotations[0] = Some(Matrix3::identity());
    let mut open = vec![0];
    while let Some(camera) = open.pop() {
        for (next, turn) in &tree[camera] {
            if rotations[*next].is_none() {
                rotations[*next] = rotations[camera].map(|r| turn * r);
                open.push(*next);
            }
        }
    }
    rotations
        .into_iter()
        .map(|r| r.unwrap_or_else(Matrix3::identity))
        .collect()
}

/// The linear system for small turns `x` of all cameras but the first: `w (xj - xi)` for every
/// relation. A row has three numbers, one for each axis, and so has a column.
struct System<'a> {
    links: &'a [Link],
    /// Between 0 and 1. Upstream leaves the weights out here, but not on the other side.
    weights: Vec<f64>,
    /// Of the columns.
    len: usize,
}

impl System<'_> {
    fn apply(&self, x: &DVector<f64>) -> DVector<f64> {
        let mut out = DVector::zeros(3 * self.links.len());
        for (row, (link, w)) in self.links.iter().zip(&self.weights).enumerate() {
            for axis in 0..3 {
                let of = |camera: usize| match camera {
                    0 => 0.0,
                    c => x[3 * (c - 1) + axis],
                };
                out[3 * row + axis] = w * (of(link.j) - of(link.i));
            }
        }
        out
    }

    fn apply_transposed(&self, y: &DVector<f64>) -> DVector<f64> {
        let mut out = DVector::zeros(self.len);
        for (row, (link, w)) in self.links.iter().zip(&self.weights).enumerate() {
            for axis in 0..3 {
                let value = w * y[3 * row + axis];
                if link.j > 0 {
                    out[3 * (link.j - 1) + axis] += value;
                }
                if link.i > 0 {
                    out[3 * (link.i - 1) + axis] -= value;
                }
            }
        }
        out
    }

    /// The solution of `A' D A x = b` for a diagonal `D`. The axes do not mix.
    fn solve(&self, diagonal: &DVector<f64>, b: &DVector<f64>) -> Option<DVector<f64>> {
        let count = self.len / 3;
        let mut x = DVector::zeros(self.len);
        for axis in 0..3 {
            let mut normal = DMatrix::<f64>::zeros(count, count);
            for (row, (link, w)) in self.links.iter().zip(&self.weights).enumerate() {
                let value = w * w * diagonal[3 * row + axis];
                for camera in [link.i, link.j] {
                    if camera > 0 {
                        normal[(camera - 1, camera - 1)] += value;
                    }
                }
                if link.i > 0 && link.j > 0 {
                    normal[(link.i - 1, link.j - 1)] -= value;
                    normal[(link.j - 1, link.i - 1)] -= value;
                }
            }
            let side = DVector::from_fn(count, |k, _| b[3 * k + axis]);
            let found = match normal.clone().cholesky() {
                Some(factors) => factors.solve(&side),
                None => normal.lu().solve(&side)?,
            };
            for k in 0..count {
                x[3 * k + axis] = found[k];
            }
        }
        x.iter().all(|v| v.is_finite()).then_some(x)
    }
}

/// Minimises the sum of `|y - A x|` from `x = 0`, by a primal-dual interior point method (the
/// `l1decode_pd` of l1-magic, by Candès and Romberg).
fn minimise_l1(system: &System, y: &DVector<f64>) -> Option<DVector<f64>> {
    const GAP: f64 = 1e-3;
    const ITERATIONS: usize = 50;
    const BACKTRACKS: usize = 32;
    let rows = y.len();
    let mut x = DVector::zeros(system.len);
    let largest = y.amax();
    // Rounding errors: nothing to correct, and the start below would divide by zero.
    if largest < 1e-12 {
        return Some(x);
    }
    let mut ax = DVector::zeros(rows);
    let mut u = y.map(|v| v.abs() * 0.95 + largest * 0.10);
    let mut below = -y - &u;
    let mut above = y - &u;
    let mut dual1 = below.map(|v| -1.0 / v);
    let mut dual2 = above.map(|v| -1.0 / v);
    let mut atv = system.apply_transposed(&(&dual1 - &dual2));

    let residual = |below: &DVector<f64>,
                    above: &DVector<f64>,
                    dual1: &DVector<f64>,
                    dual2: &DVector<f64>,
                    atv: &DVector<f64>,
                    inverse: f64| {
        let dual: f64 = dual1
            .iter()
            .zip(dual2)
            .map(|(a, b)| (1.0 - a - b).powi(2))
            .sum();
        let central = |f: &DVector<f64>, l: &DVector<f64>| -> f64 {
            f.iter()
                .zip(l)
                .map(|(f, l)| (-l * f - inverse).powi(2))
                .sum()
        };
        (atv.norm_squared() + dual + central(below, dual1) + central(above, dual2)).sqrt()
    };

    for _ in 0..ITERATIONS {
        let gap = -(below.dot(&dual1) + above.dot(&dual2));
        if gap < GAP {
            break;
        }
        let inverse = gap / (10.0 * 2.0 * rows as f64);
        let before = residual(&below, &above, &dual1, &dual2, &atv, inverse);

        let push1 = below.map(|v| -inverse / v);
        let push2 = above.map(|v| -inverse / v);
        let w2 = (&push1 + &push2).add_scalar(-1.0);
        let ratio1 = dual1.component_div(&below);
        let ratio2 = dual2.component_div(&above);
        let sum = -(&ratio1 + &ratio2);
        let difference = &ratio1 - &ratio2;
        let scaled = difference.component_div(&sum);
        let diagonal = &sum - difference.component_mul(&scaled);
        let w1 = system.apply_transposed(&(&push2 - &push1 - scaled.component_mul(&w2)));
        let dx = system.solve(&diagonal, &w1)?;
        let adx = system.apply(&dx);
        let du = (&w2 - difference.component_mul(&adx)).component_div(&sum);
        let d1 = -ratio1.component_mul(&(&adx - &du)) - &dual1 + push1;
        let d2 = ratio2.component_mul(&(&adx + &du)) - &dual2 + push2;
        let atdv = system.apply_transposed(&(&d1 - &d2));

        // As far as the multipliers stay positive and the constraints kept.
        let mut step = 1.0f64;
        for i in 0..rows {
            for (value, change) in [
                (dual1[i], -d1[i]),
                (dual2[i], -d2[i]),
                (-below[i], adx[i] - du[i]),
                (-above[i], -adx[i] - du[i]),
            ] {
                if change > 0.0 {
                    step = step.min(value / change);
                }
            }
        }
        step *= 0.99;

        dual1 += &d1 * step;
        dual2 += &d2 * step;
        let mut backtracks = 0;
        loop {
            let next = (&x + &dx * step, &u + &du * step, &ax + &adx * step);
            below = &next.2 - y - &next.1;
            above = y - &next.2 - &next.1;
            let next_atv = &atv + &atdv * step;
            let now = residual(&below, &above, &dual1, &dual2, &next_atv, inverse);
            if now <= (1.0 - 0.01 * step) * before {
                (x, u, ax) = next;
                atv = next_atv;
                break;
            }
            step *= 0.5;
            backtracks += 1;
            if backtracks > BACKTRACKS {
                // As far as rounding lets it come.
                return Some(x);
            }
        }
    }
    Some(x)
}

/// Least squares with the weights `s² / (e² + s²)` of the errors `e`.
fn minimise_reweighted(system: &System, y: &DVector<f64>) -> Option<DVector<f64>> {
    const EPSILON: f64 = 1e-5;
    let width = 5f64.to_radians().powi(2);
    let mut x = DVector::zeros(system.len);
    let mut change = f64::MAX;
    for _ in 0..33 {
        let errors = system.apply(&x) - y;
        // In radians, whatever the relations' weights.
        let factors = DVector::from_fn(y.len(), |i, _| {
            let error = errors[i] / system.weights[i / 3];
            width / (error * error + width)
        });
        let next = system.solve(
            &factors,
            &system.apply_transposed(&factors.component_mul(y)),
        )?;
        let before = change;
        change = (&next - &x).norm();
        x = next;
        if change <= EPSILON || (before - change) / change <= 1e-2 {
            break;
        }
    }
    Some(x)
}

/// Corrects the rotations by small turns until they no longer change. The first stays.
fn refine_l1(links: &[Link], rotations: &mut [Matrix3<f64>]) -> bool {
    let largest = links.iter().map(|l| l.weight).fold(0.0, f64::max);
    let system = System {
        links,
        weights: links.iter().map(|l| l.weight / largest).collect(),
        len: 3 * (rotations.len() - 1),
    };
    type Minimise = fn(&System, &DVector<f64>) -> Option<DVector<f64>>;
    for minimise in [minimise_l1 as Minimise, minimise_reweighted] {
        let mut size = f64::MAX;
        for _ in 0..32 {
            let mut errors = DVector::zeros(3 * links.len());
            for (row, (link, w)) in links.iter().zip(&system.weights).enumerate() {
                let off = rotations[link.j].transpose() * link.rotation * rotations[link.i];
                errors
                    .fixed_rows_mut::<3>(3 * row)
                    .copy_from(&(rotation_vector(&off) * *w));
            }
            let Some(x) = minimise(&system, &errors) else {
                return false;
            };
            let before = size;
            size = x.norm();
            if before < size {
                break;
            }
            for (k, rotation) in rotations.iter_mut().skip(1).enumerate() {
                *rotation *= rotation_exp(&x.fixed_rows::<3>(3 * k).into_owned());
            }
            if size <= 1e-5 || (before - size) / size <= 1e-2 {
                break;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(count: u32) -> BTreeMap<IndexT, Matrix3<f64>> {
        (0..count)
            .map(|k| {
                let t = f64::from(k);
                let turn = Vector3::new(
                    0.3 * t.sin(),
                    std::f64::consts::TAU / f64::from(count) * t,
                    0.1 * t,
                );
                (10 * k, rotation_exp(&turn))
            })
            .collect()
    }

    fn between(
        rotations: &BTreeMap<IndexT, Matrix3<f64>>,
        first: IndexT,
        second: IndexT,
        weight: f64,
    ) -> Relation {
        Relation {
            first,
            second,
            second_from_first: rotations[&second] * rotations[&first].transpose(),
            weight,
        }
    }

    /// The largest angle between the relative rotations found and those meant.
    fn error(
        found: &BTreeMap<IndexT, Matrix3<f64>>,
        meant: &BTreeMap<IndexT, Matrix3<f64>>,
    ) -> f64 {
        let (first, start) = found.first_key_value().unwrap();
        let shift = start.transpose() * meant[first];
        found
            .iter()
            .map(|(id, r)| rotation_vector(&(r * shift * meant[id].transpose())).norm())
            .fold(0.0, f64::max)
    }

    #[test]
    fn exact_relations_give_the_rotations() {
        let meant = ring(9);
        let ids: Vec<IndexT> = meant.keys().copied().collect();
        let mut relations = Vec::new();
        for k in 0..9 {
            for step in [1, 2] {
                let weight = (20 * k + 5 * step) as f64;
                relations.push(between(&meant, ids[k], ids[(k + step) % 9], weight));
            }
        }
        // Two alone, which nothing connects to the others.
        relations.push(Relation {
            first: 1000,
            second: 1001,
            ..relations[0]
        });
        for method in [Method::L1, Method::L2] {
            let found = average(&relations, method).unwrap();
            assert_eq!(found.len(), 9);
            assert!(error(&found, &meant) < 1e-7, "{method:?}");
        }
        // A single pair, where nothing is left to correct.
        for method in [Method::L1, Method::L2] {
            assert!(error(&average(&relations[..1], method).unwrap(), &meant) < 1e-7);
        }
        assert!(average(&[], Method::L2).is_none());
    }

    #[test]
    fn wrong_relations_do_not_pull_the_rotations() {
        let meant = ring(8);
        let ids: Vec<IndexT> = meant.keys().copied().collect();
        for (weight, wrong_weight) in [(1.0, 0.5), (300.0, 40.0)] {
            let mut relations = Vec::new();
            for k in 0..8 {
                for step in [1, 2, 3] {
                    relations.push(between(&meant, ids[k], ids[(k + step) % 8], weight));
                }
            }
            for wrong in [0, 9] {
                relations[wrong].second_from_first = rotation_exp(&Vector3::new(0.6, 0.1, 0.0));
                relations[wrong].weight = wrong_weight;
            }
            let l1 = error(&average(&relations, Method::L1).unwrap(), &meant);
            assert!(l1 < 1e-2, "{l1} with weights of {weight}");
            let l2 = error(&average(&relations, Method::L2).unwrap(), &meant);
            assert!(l2 < 2e-2, "{l2} with weights of {weight}");
        }
    }
}
