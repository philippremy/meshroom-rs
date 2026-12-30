//! Approximate search with a forest of randomised k-d trees, as in FLANN, which upstream's
//! `ANN_L2` uses.
//!
//! Each tree splits the descriptors on one of the values that vary most, chosen at random,
//! so the trees err in different places. A search descends all of them, then keeps on with
//! the closest branch it passed by, until it has compared [`CHECKS`] descriptors.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use av_numeric::random::Mt19937;
use rayon::prelude::*;

use super::{Element, Neighbours, Two};

const TREES: usize = 4;
const CHECKS: usize = 128;
/// The points from which the mean and variance of a node are estimated.
const SAMPLE: usize = 100;
/// The split value is chosen among this many of the most varying ones.
const CANDIDATES: usize = 5;

enum Node {
    Split {
        dimension: u8,
        value: f32,
        /// The child for values above; the one below follows this node.
        above: u32,
    },
    Leaf(u32),
}

pub struct KdForest<'a, T: Element> {
    database: &'a [[T; 128]],
    norms: Vec<T::Norm>,
    nodes: Vec<Node>,
    roots: Vec<u32>,
}

/// A branch not yet visited, at least `distance` away.
#[derive(PartialEq)]
struct Branch {
    distance: f32,
    node: u32,
}

impl Eq for Branch {}

impl PartialOrd for Branch {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Branch {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.distance
            .total_cmp(&other.distance)
            .then(self.node.cmp(&other.node))
    }
}

/// What one thread reuses from query to query.
struct Scratch {
    /// The query that last compared each database descriptor.
    visited: Vec<u32>,
    stamp: u32,
    branches: BinaryHeap<Reverse<Branch>>,
    checks: usize,
    two: Two,
}

impl<'a, T: Element> KdForest<'a, T> {
    /// The trees depend only on the descriptors and the generator.
    pub fn new(database: &'a [[T; 128]], mut generator: Mt19937) -> Self {
        let mut forest = Self {
            database,
            norms: database.iter().map(T::norm).collect(),
            nodes: Vec::with_capacity(2 * TREES * database.len()),
            roots: Vec::with_capacity(TREES),
        };
        if database.is_empty() {
            return forest;
        }
        let mut indices: Vec<u32> = (0..database.len() as u32).collect();
        for _ in 0..TREES {
            generator.shuffle(&mut indices);
            forest.roots.push(forest.nodes.len() as u32);
            forest.divide(&mut indices, &mut generator);
        }
        forest
    }

    fn divide(&mut self, indices: &mut [u32], generator: &mut Mt19937) {
        if let &mut [only] = indices {
            self.nodes.push(Node::Leaf(only));
            return;
        }
        let (dimension, value) = self.split(indices, generator);
        let at = partition(self.database, indices, dimension, value);
        let node = self.nodes.len();
        self.nodes.push(Node::Leaf(0));
        let (below, above) = indices.split_at_mut(at);
        self.divide(below, generator);
        let next = self.nodes.len() as u32;
        self.divide(above, generator);
        self.nodes[node] = Node::Split {
            dimension: dimension as u8,
            value,
            above: next,
        };
    }

    fn split(&self, indices: &[u32], generator: &mut Mt19937) -> (usize, f32) {
        let sample = &indices[..indices.len().min(SAMPLE)];
        let mut mean = [0.0f32; 128];
        for &i in sample {
            for (sum, &v) in mean.iter_mut().zip(&self.database[i as usize]) {
                *sum += v.into();
            }
        }
        mean.iter_mut().for_each(|m| *m /= sample.len() as f32);
        let mut variance = [0.0f32; 128];
        for &i in sample {
            for ((sum, &v), m) in variance
                .iter_mut()
                .zip(&self.database[i as usize])
                .zip(&mean)
            {
                let d = v.into() - m;
                *sum += d * d;
            }
        }
        // The largest variances, in decreasing order.
        let mut top = [usize::MAX; CANDIDATES];
        for dimension in 0..128 {
            let mut current = dimension;
            for slot in &mut top {
                if *slot == usize::MAX {
                    *slot = current;
                    break;
                }
                if variance[current] > variance[*slot] {
                    std::mem::swap(slot, &mut current);
                }
            }
        }
        let dimension = top[generator.uniform(CANDIDATES as u32 - 1) as usize];
        (dimension, mean[dimension])
    }

    pub fn search(&self, queries: &[[T; 128]]) -> Vec<Option<Neighbours>> {
        let scratch = || Scratch {
            visited: vec![0; self.database.len()],
            stamp: 0,
            branches: BinaryHeap::new(),
            checks: 0,
            two: Two::NONE,
        };
        queries
            .par_iter()
            .with_min_len(64)
            .map_init(scratch, |scratch, query| self.nearest(query, scratch))
            .collect()
    }

    fn nearest(&self, query: &[T; 128], scratch: &mut Scratch) -> Option<Neighbours> {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: the processor has the instructions.
            return unsafe { self.nearest_avx2(query, scratch) };
        }
        self.traverse(query, scratch)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    fn nearest_avx2(&self, query: &[T; 128], scratch: &mut Scratch) -> Option<Neighbours> {
        self.traverse(query, scratch)
    }

    #[inline(always)]
    fn traverse(&self, query: &[T; 128], scratch: &mut Scratch) -> Option<Neighbours> {
        scratch.stamp = scratch.stamp.wrapping_add(1);
        if scratch.stamp == 0 {
            scratch.visited.fill(0);
            scratch.stamp = 1;
        }
        scratch.branches.clear();
        scratch.checks = 0;
        scratch.two = Two::NONE;
        let norm = T::norm(query);
        let values: [f32; 128] = query.map(Into::into);
        for &root in &self.roots {
            self.descend(root, 0.0, query, norm, &values, scratch);
        }
        while let Some(Reverse(branch)) = scratch.branches.pop() {
            if scratch.checks >= CHECKS && scratch.two.is_full() {
                break;
            }
            self.descend(branch.node, branch.distance, query, norm, &values, scratch);
        }
        scratch.two.neighbours()
    }

    /// Goes down to the leaf on the query's side, remembering the other branches.
    #[inline(always)]
    fn descend(
        &self,
        mut node: u32,
        distance: f32,
        query: &[T; 128],
        norm: T::Norm,
        values: &[f32; 128],
        scratch: &mut Scratch,
    ) {
        if scratch.two.second < distance {
            return;
        }
        loop {
            match self.nodes[node as usize] {
                Node::Split {
                    dimension,
                    value,
                    above,
                } => {
                    let difference = values[usize::from(dimension)] - value;
                    let below = node + 1;
                    let (near, far) = if difference < 0.0 {
                        (below, above)
                    } else {
                        (above, below)
                    };
                    let further = distance + difference * difference;
                    if further < scratch.two.second || !scratch.two.is_full() {
                        scratch.branches.push(Reverse(Branch {
                            distance: further,
                            node: far,
                        }));
                    }
                    node = near;
                }
                Node::Leaf(index) => {
                    let i = index as usize;
                    if scratch.visited[i] == scratch.stamp
                        || (scratch.checks >= CHECKS && scratch.two.is_full())
                    {
                        return;
                    }
                    scratch.visited[i] = scratch.stamp;
                    scratch.checks += 1;
                    let d = T::distance(query, norm, &self.database[i], self.norms[i]);
                    scratch.two.add(d, index);
                    return;
                }
            }
        }
    }
}

/// Reorders `indices` so that those below the split come first, and returns how many go to
/// the lower child: near half where many values equal the split.
fn partition<T: Element>(
    database: &[[T; 128]],
    indices: &mut [u32],
    dimension: usize,
    value: f32,
) -> usize {
    let key = |i: u32| -> f32 { database[i as usize][dimension].into() };
    let group = |indices: &mut [u32], test: &dyn Fn(f32) -> bool| {
        let mut end = 0;
        for k in 0..indices.len() {
            if test(key(indices[k])) {
                indices.swap(k, end);
                end += 1;
            }
        }
        end
    };
    let below = group(indices, &|v| v < value);
    let up_to = below + group(&mut indices[below..], &|v| v <= value);
    let count = indices.len();
    let half = count / 2;
    if below == count || up_to == 0 {
        half
    } else {
        half.clamp(below, up_to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::exact::Exact;
    use crate::search::exact::tests::random_descriptors;

    #[test]
    fn finds_near_copies() {
        let database = random_descriptors(3000, 1);
        // Queries that differ from a database descriptor in a few values.
        let queries: Vec<[u8; 128]> = database
            .iter()
            .step_by(10)
            .map(|d| {
                let mut q = *d;
                q.iter_mut()
                    .step_by(9)
                    .for_each(|v| *v = v.wrapping_add(20));
                q
            })
            .collect();
        let forest = KdForest::new(&database, Mt19937::new(7));
        let found = forest.search(&queries);
        let exact = Exact::new(&database).search(&queries);
        let right = found
            .iter()
            .zip(&exact)
            .filter(|(a, b)| a.unwrap().index == b.unwrap().index)
            .count();
        assert!(
            right * 10 >= queries.len() * 7,
            "{right} of {}",
            queries.len()
        );
    }

    #[test]
    fn small_and_uniform_databases_work() {
        for count in [0, 1, 2, 7] {
            let database = vec![[9u8; 128]; count];
            let found = KdForest::new(&database, Mt19937::new(1)).search(&[[0u8; 128]]);
            assert_eq!(found[0].is_some(), count >= 2);
        }
    }
}
