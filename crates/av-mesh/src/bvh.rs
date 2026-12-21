//! A bounding volume hierarchy over triangles that finds the triangle nearest to a point, for
//! pushing visibility from reference points to a mesh (upstream: Geogram's `MeshFacetsAABB`).

use nalgebra::Vector3;

use crate::closest::point_triangle;

/// Triangles in a leaf, at most.
const LEAF: usize = 4;

#[derive(Clone, Copy)]
struct Node {
    min: [f64; 3],
    max: [f64; 3],
    /// For a leaf, the first of its triangles in the order; for an inner node, the right child
    /// (the left one follows the node).
    first: u32,
    /// The number of triangles, zero for an inner node.
    count: u32,
}

pub struct TriangleBvh<'a> {
    points: &'a [Vector3<f64>],
    triangles: &'a [[u32; 3]],
    /// Triangle indices, grouped by leaf.
    order: Vec<u32>,
    nodes: Vec<Node>,
}

impl<'a> TriangleBvh<'a> {
    pub fn new(points: &'a [Vector3<f64>], triangles: &'a [[u32; 3]]) -> Self {
        let boxes: Vec<([f64; 3], [f64; 3])> = triangles
            .iter()
            .map(|t| {
                let mut min = [f64::INFINITY; 3];
                let mut max = [f64::NEG_INFINITY; 3];
                for &i in t {
                    let p = points[i as usize];
                    for c in 0..3 {
                        min[c] = min[c].min(p[c]);
                        max[c] = max[c].max(p[c]);
                    }
                }
                (min, max)
            })
            .collect();
        let mut order: Vec<u32> = (0..triangles.len() as u32).collect();
        let mut nodes = Vec::with_capacity(2 * triangles.len() / LEAF + 1);
        if !triangles.is_empty() {
            build(&boxes, &mut order, 0, triangles.len(), &mut nodes);
        }
        Self {
            points,
            triangles,
            order,
            nodes,
        }
    }

    fn corners(&self, t: u32) -> [Vector3<f64>; 3] {
        self.triangles[t as usize].map(|i| self.points[i as usize])
    }

    /// The triangle nearest to `p`, the squared distance to it and the nearest point of it. Of
    /// equally near ones the lowest index.
    pub fn nearest(&self, p: &Vector3<f64>) -> Option<(u32, f64)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best: Option<(u32, f64)> = None;
        let mut stack = vec![0u32];
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index as usize];
            if let Some((_, d)) = best
                && box_distance(node, p) > d
            {
                continue;
            }
            if node.count > 0 {
                let range = node.first as usize..(node.first + node.count) as usize;
                for &t in &self.order[range] {
                    let [a, b, c] = self.corners(t);
                    let (d, _, _) = point_triangle(p, &a, &b, &c);
                    let better = match best {
                        None => true,
                        Some((bt, bd)) => d < bd || (d == bd && t < bt),
                    };
                    if better {
                        best = Some((t, d));
                    }
                }
            } else {
                // The nearer child last, so it is looked at first.
                let (left, right) = (index + 1, node.first);
                let dl = box_distance(&self.nodes[left as usize], p);
                let dr = box_distance(&self.nodes[right as usize], p);
                if dl <= dr {
                    stack.extend([right, left]);
                } else {
                    stack.extend([left, right]);
                }
            }
        }
        best
    }
}

fn box_distance(node: &Node, p: &Vector3<f64>) -> f64 {
    (0..3)
        .map(|c| {
            let outside = (node.min[c] - p[c]).max(p[c] - node.max[c]).max(0.0);
            outside * outside
        })
        .sum()
}

/// Builds the node of `order[from..to]` and its children after it.
fn build(
    boxes: &[([f64; 3], [f64; 3])],
    order: &mut [u32],
    from: usize,
    to: usize,
    nodes: &mut Vec<Node>,
) -> usize {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for &t in &order[from..to] {
        let (lo, hi) = boxes[t as usize];
        for c in 0..3 {
            min[c] = min[c].min(lo[c]);
            max[c] = max[c].max(hi[c]);
        }
    }
    let index = nodes.len();
    nodes.push(Node {
        min,
        max,
        first: from as u32,
        count: (to - from) as u32,
    });
    if to - from <= LEAF {
        return index;
    }
    // Split at the median of the centres along the longest side.
    let axis = (0..3)
        .max_by(|&a, &b| (max[a] - min[a]).total_cmp(&(max[b] - min[b])))
        .unwrap_or(0);
    let centre = |t: u32| boxes[t as usize].0[axis] + boxes[t as usize].1[axis];
    let middle = from + (to - from) / 2;
    order[from..to].select_nth_unstable_by(middle - from, |&a, &b| {
        centre(a).total_cmp(&centre(b)).then(a.cmp(&b))
    });
    build(boxes, order, from, middle, nodes);
    let right = build(boxes, order, middle, to, nodes);
    nodes[index].first = right as u32;
    nodes[index].count = 0;
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_triangle_is_the_one_brute_force_finds() {
        let mut seed = 99u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let points: Vec<Vector3<f64>> = (0..300)
            .map(|_| Vector3::new(next() * 10.0, next() * 10.0, next() * 2.0))
            .collect();
        let triangles: Vec<[u32; 3]> = (0..500)
            .map(|_| {
                let a = (next() * 299.0) as u32;
                [a, (a + 1 + (next() * 5.0) as u32) % 300, (a + 7) % 300]
            })
            .collect();
        let bvh = TriangleBvh::new(&points, &triangles);
        for _ in 0..300 {
            let q = Vector3::new(next() * 12.0 - 1.0, next() * 12.0 - 1.0, next() * 6.0 - 2.0);
            let brute = triangles
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let [a, b, c] = t.map(|k| points[k as usize]);
                    (i as u32, point_triangle(&q, &a, &b, &c).0)
                })
                .min_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)))
                .unwrap();
            assert_eq!(bvh.nearest(&q), Some(brute));
        }
    }

    #[test]
    fn no_triangles_have_no_nearest() {
        let bvh = TriangleBvh::new(&[], &[]);
        assert_eq!(bvh.nearest(&Vector3::zeros()), None);
    }
}
