//! A bounding volume hierarchy over triangles (upstream: Geogram's `MeshFacetsAABB`). It finds
//! the triangle nearest to a point, for pushing visibility from reference points to a mesh, and
//! the first triangle a ray meets, for tracking a camera against a mesh.

use nalgebra::Vector3;

use crate::closest::point_triangle;
use crate::mesh::Mesh;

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

struct Tree {
    /// Triangle indices, grouped by leaf.
    order: Vec<u32>,
    nodes: Vec<Node>,
}

pub struct TriangleBvh<'a> {
    points: &'a [Vector3<f64>],
    triangles: &'a [[u32; 3]],
    tree: Tree,
}

impl Tree {
    fn new(points: &[Vector3<f64>], triangles: &[[u32; 3]]) -> Self {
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
        Self { order, nodes }
    }
}

impl<'a> TriangleBvh<'a> {
    pub fn new(points: &'a [Vector3<f64>], triangles: &'a [[u32; 3]]) -> Self {
        Self {
            points,
            triangles,
            tree: Tree::new(points, triangles),
        }
    }

    fn corners(&self, t: u32) -> [Vector3<f64>; 3] {
        self.triangles[t as usize].map(|i| self.points[i as usize])
    }

    /// The triangle nearest to `p`, the squared distance to it and the nearest point of it. Of
    /// equally near ones the lowest index.
    pub fn nearest(&self, p: &Vector3<f64>) -> Option<(u32, f64)> {
        let Tree { order, nodes } = &self.tree;
        if nodes.is_empty() {
            return None;
        }
        let mut best: Option<(u32, f64)> = None;
        let mut stack = vec![0u32];
        while let Some(index) = stack.pop() {
            let node = &nodes[index as usize];
            if let Some((_, d)) = best
                && box_distance(node, p) > d
            {
                continue;
            }
            if node.count > 0 {
                let range = node.first as usize..(node.first + node.count) as usize;
                for &t in &order[range] {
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
                let dl = box_distance(&nodes[left as usize], p);
                let dr = box_distance(&nodes[right as usize], p);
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

/// Where a ray meets a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub point: Vector3<f64>,
    /// Of the triangle, of length 1, on the side its corners go around anticlockwise.
    pub normal: Vector3<f64>,
}

/// A mesh to send rays against (upstream's `MeshIntersection`).
pub struct RayMesh {
    mesh: Mesh,
    tree: Tree,
}

impl RayMesh {
    pub fn new(mesh: Mesh) -> Self {
        let tree = Tree::new(&mesh.points, &mesh.triangles);
        Self { mesh, tree }
    }

    /// The first triangle ahead of `origin`, seen from either side. Of equally near ones the
    /// lowest index.
    pub fn hit(&self, origin: &Vector3<f64>, direction: &Vector3<f64>) -> Option<Hit> {
        let Tree { order, nodes } = &self.tree;
        let inverse = direction.map(|d| 1.0 / d);
        let enters = |index: u32| entry(&nodes[index as usize], origin, &inverse);
        let mut best: Option<(f64, u32, Vector3<f64>)> = None;
        let mut stack = Vec::with_capacity(64);
        if !nodes.is_empty() {
            stack.extend(enters(0).map(|t| (t, 0u32)));
        }
        while let Some((from, index)) = stack.pop() {
            if best.is_some_and(|(t, ..)| from > t) {
                continue;
            }
            let node = &nodes[index as usize];
            if node.count > 0 {
                let range = node.first as usize..(node.first + node.count) as usize;
                for &k in &order[range] {
                    let corners = self.mesh.triangles[k as usize];
                    let corners = corners.map(|i| self.mesh.points[i as usize]);
                    if let Some((t, normal)) = ray_triangle(origin, direction, &corners)
                        && best.is_none_or(|(bt, bk, _)| t < bt || (t == bt && k < bk))
                    {
                        best = Some((t, k, normal));
                    }
                }
            } else {
                let (left, right) = (index + 1, node.first);
                let mut children = [
                    enters(left).map(|t| (t, left)),
                    enters(right).map(|t| (t, right)),
                ];
                // The nearer child last, so it is looked at first.
                if let [Some(a), Some(b)] = children
                    && a.0 <= b.0
                {
                    children.swap(0, 1);
                }
                stack.extend(children.into_iter().flatten());
            }
        }
        best.map(|(t, _, normal)| Hit {
            point: origin + direction * t,
            normal: normal.normalize(),
        })
    }
}

/// Where a ray enters a node's box, 0 if it starts in it. The box is taken a little larger, so
/// that rounding does not lose triangles on its sides.
fn entry(node: &Node, origin: &Vector3<f64>, inverse: &Vector3<f64>) -> Option<f64> {
    const SLACK: f64 = 1.0 + 1e-12;
    let (mut from, mut to) = (0.0f64, f64::INFINITY);
    for c in 0..3 {
        // Along the box's sides, on which rounding has no part.
        if inverse[c].is_infinite() {
            if origin[c] < node.min[c] || origin[c] > node.max[c] {
                return None;
            }
            continue;
        }
        let a = (node.min[c] - origin[c]) * inverse[c];
        let b = (node.max[c] - origin[c]) * inverse[c];
        from = from.max(a.min(b));
        to = to.min(a.max(b) * SLACK);
    }
    (from <= to).then_some(from)
}

/// How far along the ray the triangle is, and its normal, as Geogram works them out.
fn ray_triangle(
    origin: &Vector3<f64>,
    direction: &Vector3<f64>,
    [a, b, c]: &[Vector3<f64>; 3],
) -> Option<(f64, Vector3<f64>)> {
    let (e1, e2) = (b - a, c - a);
    let normal = e1.cross(&e2);
    let determinant = -direction.dot(&normal);
    if determinant.abs() < 1e-20 {
        return None;
    }
    let from_corner = origin - a;
    let across = from_corner.cross(direction);
    let u = e2.dot(&across) / determinant;
    let v = -e1.dot(&across) / determinant;
    let t = from_corner.dot(&normal) / determinant;
    (t >= 0.0 && u >= 0.0 && v >= 0.0 && u + v <= 1.0).then_some((t, normal))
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
#[path = "../tests/unit/bvh.rs"]
mod tests;
