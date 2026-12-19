//! The damped normal equations, `(J'J + D²) y = J'r`, solved by taking the eliminated blocks out
//! first.
//!
//! With `J'J = [[E, W'], [W, F]]`, the eliminated blocks first, `E` falls apart into one small
//! matrix for each of them. What is left, `F - W E⁻¹ W'`, is solved by a dense Cholesky
//! factorisation. A sparse one would only change `Reduced::solve`.

use faer::Mat;
use faer::Par;
use faer::dyn_stack::{MemBuffer, MemStack};
use faer::linalg::cholesky::llt;
use rayon::prelude::*;

use crate::problem::{CostFunction, Layout, Problem};

/// A moving parameter block as one residual block sees it.
#[derive(Clone, Copy)]
struct Parameter {
    size: usize,
    /// Its entries, from the start of the residual block's.
    entry: usize,
    /// Its number among the kept blocks, and among those of the residual block's eliminated
    /// one. `None` if it is eliminated itself.
    kept: Option<(usize, usize)>,
}

struct Eliminated {
    column: usize,
    size: usize,
    /// The included residual blocks that depend on it.
    residuals: Vec<usize>,
    /// The kept blocks they depend on.
    kept: Vec<usize>,
    /// Where each of those starts within the rows of `W` and `Y`, and their total.
    starts: Vec<usize>,
}

struct Kept {
    column: usize,
    size: usize,
    /// Its first row in the reduced system.
    reduced: usize,
    /// The included residual blocks that depend on it, and its place in each.
    residuals: Vec<(usize, usize)>,
    /// The eliminated blocks it shares a residual block with, and its place in each.
    eliminated: Vec<(usize, usize)>,
}

/// Which blocks meet in which residual blocks. It does not change during a solve.
pub(crate) struct Reduced {
    eliminated: Vec<Eliminated>,
    kept: Vec<Kept>,
    /// The order of the reduced system.
    order: usize,
    /// The parameters of each included residual block, and where they start.
    parameters: Vec<Parameter>,
    starts: Vec<usize>,
    /// The eliminated block of each included residual block, `usize::MAX` without one.
    point: Vec<usize>,
}

/// What one eliminated block gives the reduced system.
struct Elimination {
    /// The inverse of its own matrix `E`.
    inverse: Vec<f64>,
    /// Its part of `W`, one row for each kept column it meets, and `W E⁻¹`.
    w: Vec<f64>,
    y: Vec<f64>,
    /// `E⁻¹ g`, with `g` its part of `J'r`.
    z: Vec<f64>,
}

/// The lower triangle of a small symmetric positive definite matrix, factorised in place.
fn cholesky(a: &mut [f64], n: usize) -> bool {
    for j in 0..n {
        let mut d = a[j * n + j];
        for k in 0..j {
            d -= a[j * n + k] * a[j * n + k];
        }
        if d.is_nan() || d <= 0.0 {
            return false;
        }
        let d = d.sqrt();
        a[j * n + j] = d;
        for i in j + 1..n {
            let mut v = a[i * n + j];
            for k in 0..j {
                v -= a[i * n + k] * a[j * n + k];
            }
            a[i * n + j] = v / d;
        }
    }
    true
}

/// The inverse of a small symmetric positive definite matrix, given by its lower triangle, as
/// Ceres computes it: a 3x3 one by cofactors, as Eigen does, and any other by Cholesky.
///
/// Cofactors lose more to rounding than a factorisation would on a nearly singular matrix,
/// which a point seen under a small angle gives. Upstream's solver does, and where the
/// adjustment is as badly posed as that, what it arrives at depends on it.
fn inverse(mut a: Vec<f64>, n: usize) -> Option<Vec<f64>> {
    if n == 3 {
        for i in 0..n {
            for j in i + 1..n {
                a[i * n + j] = a[j * n + i];
            }
        }
        let cofactor = |i: usize, j: usize| {
            let (i1, i2, j1, j2) = ((i + 1) % 3, (i + 2) % 3, (j + 1) % 3, (j + 2) % 3);
            a[i1 * 3 + j1] * a[i2 * 3 + j2] - a[i1 * 3 + j2] * a[i2 * 3 + j1]
        };
        let first = [cofactor(0, 0), cofactor(1, 0), cofactor(2, 0)];
        let scale = 1.0 / (first[0] * a[0] + first[1] * a[3] + first[2] * a[6]);
        let mut out = vec![0.0; 9];
        for i in 0..3 {
            out[i] = first[i] * scale;
            out[3 + i] = cofactor(i, 1) * scale;
            out[6 + i] = cofactor(i, 2) * scale;
        }
        return Some(out);
    }
    if !cholesky(&mut a, n) {
        return None;
    }
    let mut out = vec![0.0; n * n];
    for (i, column) in out.chunks_mut(n).enumerate() {
        column[i] = 1.0;
        substitute(&a, n, column);
    }
    Some(out)
}

/// `out = row' m` for a square matrix `m`.
fn times(row: &[f64], m: &[f64], out: &mut [f64]) {
    for (j, out) in out.iter_mut().enumerate() {
        *out = row
            .iter()
            .enumerate()
            .map(|(i, v)| v * m[i * row.len() + j])
            .sum();
    }
}

/// Solves `L L' x = b` in place.
fn substitute(l: &[f64], n: usize, b: &mut [f64]) {
    for i in 0..n {
        for k in 0..i {
            b[i] -= l[i * n + k] * b[k];
        }
        b[i] /= l[i * n + i];
    }
    for i in (0..n).rev() {
        for k in i + 1..n {
            b[i] -= l[k * n + i] * b[k];
        }
        b[i] /= l[i * n + i];
    }
}

impl Reduced {
    pub fn new<C: CostFunction>(problem: &Problem<C>, layout: &Layout) -> Self {
        let mut eliminated = Vec::new();
        let mut kept = Vec::new();
        let mut order = 0;
        // The number of each block among those of its kind.
        let mut number = vec![usize::MAX; problem.blocks.len()];
        for &index in &layout.active {
            let block = &problem.blocks[index];
            let size = block.tangent_size();
            let column = layout.column[index];
            if block.eliminated {
                number[index] = eliminated.len();
                eliminated.push(Eliminated {
                    column,
                    size,
                    residuals: Vec::new(),
                    kept: Vec::new(),
                    starts: vec![0],
                });
            } else {
                number[index] = kept.len();
                kept.push(Kept {
                    column,
                    size,
                    reduced: order,
                    residuals: Vec::new(),
                    eliminated: Vec::new(),
                });
                order += size;
            }
        }

        let mut parameters = Vec::new();
        let mut starts = vec![0];
        let mut points = Vec::new();
        for (at, &residual) in layout.included.iter().enumerate() {
            let rows = layout.rows[at + 1] - layout.rows[at];
            let point = problem
                .moving(residual, layout)
                .find(|&b| problem.blocks[b].eliminated)
                .map(|b| number[b]);
            if let Some(point) = point {
                eliminated[point].residuals.push(at);
            }
            points.push(point.unwrap_or(usize::MAX));
            let mut entry = 0;
            for index in problem.moving(residual, layout) {
                let block = &problem.blocks[index];
                let size = block.tangent_size();
                let place = if block.eliminated {
                    assert_eq!(
                        Some(number[index]),
                        point,
                        "a residual block depends on two eliminated blocks"
                    );
                    None
                } else {
                    let k = number[index];
                    let local = point.map_or(0, |point| {
                        let group = &mut eliminated[point];
                        group.kept.iter().position(|&x| x == k).unwrap_or_else(|| {
                            kept[k].eliminated.push((point, group.kept.len()));
                            group.kept.push(k);
                            group
                                .starts
                                .push(group.starts[group.starts.len() - 1] + size);
                            group.kept.len() - 1
                        })
                    });
                    kept[k].residuals.push((at, parameters.len() - starts[at]));
                    Some((k, local))
                };
                parameters.push(Parameter {
                    size,
                    entry,
                    kept: place,
                });
                entry += rows * size;
            }
            starts.push(parameters.len());
        }
        Self {
            eliminated,
            kept,
            order,
            parameters,
            starts,
            point: points,
        }
    }

    fn parameters(&self, at: usize) -> &[Parameter] {
        &self.parameters[self.starts[at]..self.starts[at + 1]]
    }

    /// The elimination of one block: its own matrix `E`, inverted, against every kept block it
    /// meets.
    fn eliminate(
        &self,
        group: &Eliminated,
        layout: &Layout,
        residuals: &[f64],
        jacobian: &[f64],
        damping: &[f64],
    ) -> Option<Elimination> {
        let n = group.size;
        let width = group.starts[group.starts.len() - 1];
        let mut e = vec![0.0; n * n];
        let mut g = vec![0.0; n];
        let mut w = vec![0.0; width * n];
        for i in 0..n {
            e[i * n + i] = damping[group.column + i];
        }
        for &at in &group.residuals {
            let r = &residuals[layout.rows[at]..layout.rows[at + 1]];
            let j = &jacobian[layout.entries[at]..layout.entries[at + 1]];
            let parameters = self.parameters(at);
            let Some(own) = parameters.iter().find(|p| p.kept.is_none()) else {
                continue;
            };
            let je = &j[own.entry..own.entry + r.len() * n];
            for (row, &value) in r.iter().enumerate() {
                let je = &je[row * n..][..n];
                for a in 0..n {
                    g[a] += je[a] * value;
                    for b in 0..=a {
                        e[a * n + b] += je[a] * je[b];
                    }
                }
                for parameter in parameters {
                    let Some((_, local)) = parameter.kept else {
                        continue;
                    };
                    let jc = &j[parameter.entry + row * parameter.size..][..parameter.size];
                    let w = &mut w[group.starts[local] * n..];
                    for (a, &c) in jc.iter().enumerate() {
                        for b in 0..n {
                            w[a * n + b] += c * je[b];
                        }
                    }
                }
            }
        }
        let inverse = inverse(e, n)?;
        let mut y = vec![0.0; w.len()];
        for (row, out) in w.chunks(n).zip(y.chunks_mut(n)) {
            times(row, &inverse, out);
        }
        let mut z = vec![0.0; n];
        times(&g, &inverse, &mut z);
        Some(Elimination { inverse, w, y, z })
    }

    /// The eliminated block as a residual block sees it, if it depends on one.
    fn own(&self, at: usize) -> Option<Parameter> {
        self.parameters(at)
            .iter()
            .copied()
            .find(|p| p.kept.is_none())
    }

    /// The rows of the reduced system that belong to one kept block, up to the diagonal, and the
    /// right hand side there.
    #[allow(clippy::too_many_arguments)]
    fn assemble(
        &self,
        block: &Kept,
        layout: &Layout,
        residuals: &[f64],
        jacobian: &[f64],
        damping: &[f64],
        eliminations: &[Elimination],
        s: &mut [f64],
        b: &mut [f64],
    ) {
        let order = self.order;
        for a in 0..block.size {
            s[a * order + block.reduced + a] = damping[block.column + a];
        }
        for &(at, place) in &block.residuals {
            let r = &residuals[layout.rows[at]..layout.rows[at + 1]];
            let j = &jacobian[layout.entries[at]..layout.entries[at + 1]];
            let parameters = self.parameters(at);
            let own = parameters[place];
            let point = self.own(at).map(|e| (e, &eliminations[self.point[at]].z));
            for (row, &value) in r.iter().enumerate() {
                // What is left of the residual once the point has taken its share.
                let left = point.map_or(value, |(e, z)| {
                    let je = &j[e.entry + row * e.size..][..e.size];
                    value - je.iter().zip(z).map(|(u, v)| u * v).sum::<f64>()
                });
                let jc = &j[own.entry + row * own.size..][..own.size];
                for (a, &c) in jc.iter().enumerate() {
                    b[a] += c * left;
                }
                for other in parameters {
                    let Some((k, _)) = other.kept else {
                        continue;
                    };
                    let to = self.kept[k].reduced;
                    if to > block.reduced {
                        continue;
                    }
                    let jo = &j[other.entry + row * other.size..][..other.size];
                    for (a, &c) in jc.iter().enumerate() {
                        for (d, &o) in jo.iter().enumerate() {
                            s[a * order + to + d] += c * o;
                        }
                    }
                }
            }
        }
        for &(point, local) in &block.eliminated {
            let group = &self.eliminated[point];
            let done = &eliminations[point];
            let n = group.size;
            let y = &done.y[group.starts[local] * n..];
            for a in 0..block.size {
                let y = &y[a * n..][..n];
                for (&k, &start) in group.kept.iter().zip(&group.starts) {
                    let other = &self.kept[k];
                    if other.reduced > block.reduced {
                        continue;
                    }
                    let out = &mut s[a * order + other.reduced..][..other.size];
                    let w = &done.w[start * n..][..other.size * n];
                    // A point has three coordinates, and this is where the time goes.
                    if let Ok(y) = <&[f64; 3]>::try_from(y) {
                        for (out, w) in out.iter_mut().zip(w.as_chunks::<3>().0) {
                            *out -= y[0] * w[0] + y[1] * w[1] + y[2] * w[2];
                        }
                    } else {
                        for (out, w) in out.iter_mut().zip(w.chunks(n)) {
                            *out -= y.iter().zip(w).map(|(u, v)| u * v).sum::<f64>();
                        }
                    }
                }
            }
        }
    }

    /// `y` with `(J'J + diag(damping)) y = J'r`, or `None` if the matrix is not positive
    /// definite to the machine.
    pub fn solve(
        &self,
        layout: &Layout,
        residuals: &[f64],
        jacobian: &[f64],
        damping: &[f64],
    ) -> Option<Vec<f64>> {
        let eliminations: Vec<Elimination> = self
            .eliminated
            .par_iter()
            .with_min_len(64)
            .map(|group| self.eliminate(group, layout, residuals, jacobian, damping))
            .collect::<Option<_>>()?;

        let order = self.order;
        let mut s = vec![0.0; order * order];
        let mut b = vec![0.0; order];
        let mut tasks = Vec::new();
        let (mut rows, mut rhs) = (s.as_mut_slice(), b.as_mut_slice());
        for block in &self.kept {
            let (head, tail) = rows.split_at_mut(block.size * order);
            rows = tail;
            let (side, tail) = rhs.split_at_mut(block.size);
            rhs = tail;
            tasks.push((block, head, side));
        }
        tasks.into_par_iter().for_each(|(block, s, b)| {
            self.assemble(
                block,
                layout,
                residuals,
                jacobian,
                damping,
                &eliminations,
                s,
                b,
            );
        });

        if order > 0 {
            let mut matrix = Mat::<f64>::from_fn(order, order, |i, j| s[i * order + j]);
            let mut memory = MemBuffer::new(llt::factor::cholesky_in_place_scratch::<f64>(
                order,
                Par::Seq,
                Default::default(),
            ));
            llt::factor::cholesky_in_place(
                matrix.as_mut(),
                Default::default(),
                Par::Seq,
                MemStack::new(&mut memory),
                Default::default(),
            )
            .ok()?;
            llt::solve::solve_in_place(
                matrix.as_ref(),
                faer::MatMut::from_column_major_slice_mut(&mut b, order, 1),
                Par::Seq,
                MemStack::new(&mut memory),
            );
        }

        let mut y = vec![0.0; layout.columns];
        for block in &self.kept {
            y[block.column..][..block.size].copy_from_slice(&b[block.reduced..][..block.size]);
        }
        let points: Vec<Vec<f64>> = self
            .eliminated
            .par_iter()
            .with_min_len(256)
            .zip(&eliminations)
            .map(|(group, done)| {
                let n = group.size;
                // `g` of what the kept blocks' step leaves of the residuals.
                let mut g = vec![0.0; n];
                for &at in &group.residuals {
                    let r = &residuals[layout.rows[at]..layout.rows[at + 1]];
                    let j = &jacobian[layout.entries[at]..layout.entries[at + 1]];
                    let Some(own) = self.own(at) else {
                        continue;
                    };
                    for (row, &value) in r.iter().enumerate() {
                        let mut left = value;
                        for parameter in self.parameters(at) {
                            let Some((k, _)) = parameter.kept else {
                                continue;
                            };
                            let jc = &j[parameter.entry + row * parameter.size..][..parameter.size];
                            let x = &b[self.kept[k].reduced..][..parameter.size];
                            left -= jc.iter().zip(x).map(|(u, v)| u * v).sum::<f64>();
                        }
                        let je = &j[own.entry + row * n..][..n];
                        for (g, &e) in g.iter_mut().zip(je) {
                            *g += e * left;
                        }
                    }
                }
                let mut x = vec![0.0; n];
                for (x, row) in x.iter_mut().zip(done.inverse.chunks(n)) {
                    *x = row.iter().zip(&g).map(|(u, v)| u * v).sum();
                }
                x
            })
            .collect();
        for (group, x) in self.eliminated.iter().zip(points) {
            y[group.column..][..group.size].copy_from_slice(&x);
        }
        y.iter().all(|v| v.is_finite()).then_some(y)
    }
}
