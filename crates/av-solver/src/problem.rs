//! Parameter blocks, residual blocks, and their evaluation.

use rayon::prelude::*;

/// The most parameter blocks one residual block can depend on.
pub const MAX_BLOCKS: usize = 8;

/// How many residual blocks one task evaluates.
const CHUNK: usize = 512;

/// How a parameter block takes a step. The step has `tangent_size` numbers, at most as many as
/// the block.
pub trait Manifold: Send + Sync {
    fn tangent_size(&self) -> usize;

    /// The block `x` moved by `delta`.
    fn plus(&self, x: &[f64], delta: &[f64], moved: &mut [f64]);

    /// The derivative of `plus` by `delta` at zero: a row for each number of the block, row
    /// after row.
    fn plus_jacobian(&self, x: &[f64], jacobian: &mut [f64]);
}

pub trait CostFunction: Send + Sync {
    fn residual_size(&self) -> usize;

    /// The residuals at `parameters`, one slice for each block, and if asked their derivatives:
    /// for each block a row per residual, row after row. The Jacobians come zeroed.
    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        jacobians: Option<&mut [&mut [f64]]>,
    );
}

/// The function `rho` of a residual block's squared norm that its cost is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Robust {
    /// The squared norm itself.
    None,
    /// Huber's function of the given width.
    Huber(f64),
    /// Ceres's `SoftLOneLoss`: `2 a² (sqrt(1 + s / a²) - 1)` for the width `a`.
    SoftLOne(f64),
}

/// What a residual block counts for: `weight * rho(s)` of its squared norm `s`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loss {
    pub robust: Robust,
    pub weight: f64,
}

impl Loss {
    pub const SQUARED: Self = Self::new(Robust::None);

    pub const fn new(robust: Robust) -> Self {
        Self {
            robust,
            weight: 1.0,
        }
    }

    /// `rho(s)` and its derivative.
    ///
    /// The second derivatives are never positive, so Triggs' correction comes down to scaling
    /// residuals and Jacobians by the square root of the first.
    fn evaluate(&self, s: f64) -> (f64, f64) {
        let (value, slope) = match self.robust {
            Robust::Huber(a) if s > a * a => {
                let r = s.sqrt();
                (2.0 * a * r - a * a, (a / r).max(f64::MIN_POSITIVE))
            }
            Robust::SoftLOne(a) => {
                let b = a * a;
                let root = (1.0 + s / b).sqrt();
                (2.0 * b * (root - 1.0), (1.0 / root).max(f64::MIN_POSITIVE))
            }
            _ => (s, 1.0),
        };
        (self.weight * value, self.weight * slope)
    }
}

/// A parameter block of a `Problem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockId(pub(crate) u32);

pub(crate) struct Block {
    pub offset: usize,
    pub size: usize,
    pub manifold: Option<Box<dyn Manifold>>,
    /// Lower and upper bounds, or empty.
    pub bounds: Vec<(f64, f64)>,
    pub constant: bool,
    pub eliminated: bool,
}

impl Block {
    pub fn tangent_size(&self) -> usize {
        self.manifold
            .as_ref()
            .map_or(self.size, |m| m.tangent_size())
    }

    pub fn is_active(&self) -> bool {
        !self.constant && self.tangent_size() > 0
    }
}

struct Residual<C> {
    cost: C,
    loss: Loss,
    blocks: [u32; MAX_BLOCKS],
    count: u8,
}

impl<C> Residual<C> {
    fn blocks(&self) -> &[u32] {
        &self.blocks[..usize::from(self.count)]
    }
}

pub struct Problem<C> {
    pub(crate) values: Vec<f64>,
    pub(crate) blocks: Vec<Block>,
    residuals: Vec<Residual<C>>,
}

/// Where everything is in the vectors of a solve.
pub(crate) struct Layout {
    /// The blocks that move.
    pub active: Vec<usize>,
    /// The first column of each block, `usize::MAX` if it does not move.
    pub column: Vec<usize>,
    pub columns: usize,
    /// The residual blocks that depend on a moving block.
    pub included: Vec<usize>,
    /// The others, whose cost is fixed.
    fixed: Vec<usize>,
    /// The first residual of each included block, and the total.
    pub rows: Vec<usize>,
    /// The first Jacobian entry of each included block, and the total. A block's Jacobian holds,
    /// for each of its moving parameter blocks in turn, rows of as many entries as the block has
    /// tangent numbers.
    pub entries: Vec<usize>,
}

/// The residuals and the Jacobian by the tangent numbers, loss applied, as sparse rows.
#[derive(Debug)]
pub struct Linearization {
    pub cost: f64,
    pub residuals: Vec<f64>,
    pub columns: usize,
    /// Where each row starts in `indices` and `values`, and their length.
    pub offsets: Vec<usize>,
    pub indices: Vec<usize>,
    pub values: Vec<f64>,
}

impl<C> Default for Problem<C> {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            blocks: Vec::new(),
            residuals: Vec::new(),
        }
    }
}

impl<C: CostFunction> Problem<C> {
    pub fn add_block(&mut self, values: &[f64]) -> BlockId {
        self.blocks.push(Block {
            offset: self.values.len(),
            size: values.len(),
            manifold: None,
            bounds: Vec::new(),
            constant: false,
            eliminated: false,
        });
        self.values.extend_from_slice(values);
        BlockId(self.blocks.len() as u32 - 1)
    }

    fn block(&mut self, id: BlockId) -> &mut Block {
        &mut self.blocks[id.0 as usize]
    }

    pub fn set_manifold(&mut self, id: BlockId, manifold: Box<dyn Manifold>) {
        self.block(id).manifold = Some(manifold);
    }

    pub fn set_constant(&mut self, id: BlockId) {
        self.block(id).constant = true;
    }

    /// Takes the block out of the linear systems by the Schur complement. No residual block may
    /// depend on two such blocks.
    pub fn set_eliminated(&mut self, id: BlockId) {
        self.block(id).eliminated = true;
    }

    /// Bounds on one number of a block. Either may be infinite.
    pub fn set_bounds(&mut self, id: BlockId, index: usize, lower: f64, upper: f64) {
        let block = self.block(id);
        if block.bounds.is_empty() {
            block.bounds = vec![(f64::NEG_INFINITY, f64::INFINITY); block.size];
        }
        block.bounds[index] = (lower, upper);
    }

    pub fn add_residual(&mut self, cost: C, loss: Loss, blocks: &[BlockId]) {
        let mut ids = [0; MAX_BLOCKS];
        for (to, from) in ids.iter_mut().zip(blocks) {
            *to = from.0;
        }
        assert!(blocks.len() <= MAX_BLOCKS);
        self.residuals.push(Residual {
            cost,
            loss,
            blocks: ids,
            count: blocks.len() as u8,
        });
    }

    pub fn values(&self, id: BlockId) -> &[f64] {
        let block = &self.blocks[id.0 as usize];
        &self.values[block.offset..block.offset + block.size]
    }

    /// The moving parameter blocks of an included residual block, in its order.
    pub(crate) fn moving<'a>(
        &'a self,
        residual: usize,
        layout: &'a Layout,
    ) -> impl Iterator<Item = usize> + 'a {
        self.residuals[residual]
            .blocks()
            .iter()
            .map(|&b| b as usize)
            .filter(|&b| layout.column[b] != usize::MAX)
    }

    pub(crate) fn layout(&self) -> Layout {
        let mut column = vec![usize::MAX; self.blocks.len()];
        let (mut active, mut columns) = (Vec::new(), 0);
        for (index, block) in self.blocks.iter().enumerate() {
            if block.is_active() {
                active.push(index);
                column[index] = columns;
                columns += block.tangent_size();
            }
        }
        let (mut included, mut fixed) = (Vec::new(), Vec::new());
        let (mut rows, mut entries) = (vec![0], vec![0]);
        for (index, residual) in self.residuals.iter().enumerate() {
            let width: usize = residual
                .blocks()
                .iter()
                .filter(|&&b| column[b as usize] != usize::MAX)
                .map(|&b| self.blocks[b as usize].tangent_size())
                .sum();
            if width == 0 {
                fixed.push(index);
                continue;
            }
            let size = residual.cost.residual_size();
            included.push(index);
            rows.push(rows[rows.len() - 1] + size);
            entries.push(entries[entries.len() - 1] + size * width);
        }
        Layout {
            active,
            column,
            columns,
            included,
            fixed,
            rows,
            entries,
        }
    }

    /// `x` moved by `delta`, which has a number for every column, within the bounds.
    pub(crate) fn plus(&self, layout: &Layout, x: &[f64], delta: &[f64], moved: &mut [f64]) {
        moved.copy_from_slice(x);
        for &index in &layout.active {
            let block = &self.blocks[index];
            let span = block.offset..block.offset + block.size;
            let step = &delta[layout.column[index]..][..block.tangent_size()];
            match &block.manifold {
                Some(manifold) => manifold.plus(&x[span.clone()], step, &mut moved[span.clone()]),
                None => {
                    for ((to, from), d) in moved[span.clone()]
                        .iter_mut()
                        .zip(&x[span.clone()])
                        .zip(step)
                    {
                        *to = from + d;
                    }
                }
            }
            for (value, &(lower, upper)) in moved[span].iter_mut().zip(&block.bounds) {
                *value = value.max(lower).min(upper);
            }
        }
    }

    /// Whether a moving block has bounds.
    pub(crate) fn is_constrained(&self, layout: &Layout) -> bool {
        layout.active.iter().any(|&index| {
            self.blocks[index]
                .bounds
                .iter()
                .any(|&(l, u)| l > f64::NEG_INFINITY || u < f64::INFINITY)
        })
    }

    fn parameters<'a>(&self, residual: &Residual<C>, x: &'a [f64]) -> [&'a [f64]; MAX_BLOCKS] {
        let mut parameters: [&[f64]; MAX_BLOCKS] = [&[]; MAX_BLOCKS];
        for (to, &b) in parameters.iter_mut().zip(residual.blocks()) {
            let block = &self.blocks[b as usize];
            *to = &x[block.offset..block.offset + block.size];
        }
        parameters
    }

    /// The costs of `residuals`, each written to its place.
    fn costs(&self, x: &[f64], residuals: &[usize]) -> Vec<f64> {
        let mut costs = vec![0.0; residuals.len()];
        costs
            .par_chunks_mut(CHUNK)
            .zip(residuals.par_chunks(CHUNK))
            .for_each(|(costs, residuals)| {
                let mut values = Vec::new();
                for (cost, &index) in costs.iter_mut().zip(residuals) {
                    let residual = &self.residuals[index];
                    values.clear();
                    values.resize(residual.cost.residual_size(), 0.0);
                    let parameters = self.parameters(residual, x);
                    residual.cost.evaluate(
                        &parameters[..residual.blocks().len()],
                        &mut values,
                        None,
                    );
                    let s = values.iter().map(|v| v * v).sum();
                    *cost = 0.5 * residual.loss.evaluate(s).0;
                }
            });
        costs
    }

    /// The cost of the included residual blocks, added up in their order.
    pub(crate) fn cost(&self, layout: &Layout, x: &[f64]) -> f64 {
        self.costs(x, &layout.included).iter().sum()
    }

    pub(crate) fn fixed_cost(&self, layout: &Layout, x: &[f64]) -> f64 {
        self.costs(x, &layout.fixed).iter().sum()
    }

    /// The residuals and Jacobian at `x`, loss applied, and the cost.
    pub(crate) fn evaluate(
        &self,
        layout: &Layout,
        x: &[f64],
        residuals: &mut [f64],
        jacobian: &mut [f64],
    ) -> f64 {
        let manifolds: Vec<Vec<f64>> = self
            .blocks
            .iter()
            .map(|block| match &block.manifold {
                Some(manifold) if block.is_active() => {
                    let mut derivative = vec![0.0; block.size * manifold.tangent_size()];
                    manifold.plus_jacobian(
                        &x[block.offset..block.offset + block.size],
                        &mut derivative,
                    );
                    derivative
                }
                _ => Vec::new(),
            })
            .collect();

        let mut costs = vec![0.0; layout.included.len()];
        let mut tasks = Vec::new();
        let (mut residuals, mut jacobian) = (residuals, jacobian);
        for (number, costs) in costs.chunks_mut(CHUNK).enumerate() {
            let first = number * CHUNK;
            let last = first + costs.len();
            let (r, rest) = residuals.split_at_mut(layout.rows[last] - layout.rows[first]);
            residuals = rest;
            let (j, rest) = jacobian.split_at_mut(layout.entries[last] - layout.entries[first]);
            jacobian = rest;
            tasks.push((first, costs, r, j));
        }
        tasks
            .into_par_iter()
            .for_each(|(first, costs, residuals, jacobian)| {
                let mut ambient = Vec::new();
                for (offset, cost) in costs.iter_mut().enumerate() {
                    let at = first + offset;
                    let r = &mut residuals[layout.rows[at] - layout.rows[first]
                        ..layout.rows[at + 1] - layout.rows[first]];
                    let j = &mut jacobian[layout.entries[at] - layout.entries[first]
                        ..layout.entries[at + 1] - layout.entries[first]];
                    *cost = self.evaluate_one(
                        layout.included[at],
                        layout,
                        x,
                        &manifolds,
                        &mut ambient,
                        r,
                        j,
                    );
                }
            });
        costs.iter().sum()
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate_one(
        &self,
        index: usize,
        layout: &Layout,
        x: &[f64],
        manifolds: &[Vec<f64>],
        ambient: &mut Vec<f64>,
        residuals: &mut [f64],
        jacobian: &mut [f64],
    ) -> f64 {
        let residual = &self.residuals[index];
        let blocks = residual.blocks();
        let rows = residuals.len();
        let parameters = self.parameters(residual, x);

        let total = blocks
            .iter()
            .map(|&b| rows * self.blocks[b as usize].size)
            .sum();
        ambient.clear();
        ambient.resize(total, 0.0);
        let mut jacobians: [&mut [f64]; MAX_BLOCKS] = Default::default();
        let mut rest = ambient.as_mut_slice();
        for (to, &b) in jacobians.iter_mut().zip(blocks) {
            let (head, tail) = rest.split_at_mut(rows * self.blocks[b as usize].size);
            *to = head;
            rest = tail;
        }
        residual.cost.evaluate(
            &parameters[..blocks.len()],
            residuals,
            Some(&mut jacobians[..blocks.len()]),
        );

        // By the tangent numbers, of the moving blocks only.
        let mut at = 0;
        for (from, &b) in jacobians.iter().zip(blocks) {
            let b = b as usize;
            if layout.column[b] == usize::MAX {
                continue;
            }
            let block = &self.blocks[b];
            let width = block.tangent_size();
            let to = &mut jacobian[at..at + rows * width];
            at += rows * width;
            if block.manifold.is_none() {
                to.copy_from_slice(from);
                continue;
            }
            let derivative = &manifolds[b];
            for row in 0..rows {
                for column in 0..width {
                    to[row * width + column] = (0..block.size)
                        .map(|k| from[row * block.size + k] * derivative[k * width + column])
                        .sum();
                }
            }
        }

        let s = residuals.iter().map(|v| v * v).sum();
        let (value, slope) = residual.loss.evaluate(s);
        let scale = slope.sqrt();
        residuals.iter_mut().for_each(|v| *v *= scale);
        jacobian.iter_mut().for_each(|v| *v *= scale);
        0.5 * value
    }

    /// The problem as it stands.
    pub fn linearize(&self) -> Linearization {
        let layout = self.layout();
        let mut residuals = vec![0.0; layout.rows[layout.included.len()]];
        let mut jacobian = vec![0.0; layout.entries[layout.included.len()]];
        let cost = self.evaluate(&layout, &self.values, &mut residuals, &mut jacobian);
        let (mut offsets, mut indices, mut values) = (vec![0], Vec::new(), Vec::new());
        for (at, &residual) in layout.included.iter().enumerate() {
            let rows = layout.rows[at + 1] - layout.rows[at];
            for row in 0..rows {
                let mut entry = layout.entries[at];
                for block in self.moving(residual, &layout) {
                    let width = self.blocks[block].tangent_size();
                    for column in 0..width {
                        indices.push(layout.column[block] + column);
                        values.push(jacobian[entry + row * width + column]);
                    }
                    entry += rows * width;
                }
                offsets.push(values.len());
            }
        }
        Linearization {
            cost,
            residuals,
            columns: layout.columns,
            offsets,
            indices,
            values,
        }
    }
}
