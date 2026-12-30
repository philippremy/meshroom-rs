//! Marching a ray through the tetrahedra: upstream's `TetrahedronsRayMarching`.
//!
//! The ray starts at a vertex of the tetrahedralisation and goes towards (or away from) another;
//! each step finds the next vertex, edge or facet of a cell it crosses.

use nalgebra::Vector3;

use crate::tetra::{Edge, Facet, Index, Tetrahedralization};

/// What a ray meets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Geometry {
    None,
    Vertex(Index),
    Edge(Edge),
    Facet(Facet),
}

/// Upstream asks Eigen vectors for their `size()` where it means their length, and gets their
/// number of coefficients. That makes two tests of its ray marching constants: a step is only
/// "ambiguous" if the cell's edges are over 300 long, and the farthest of several ambiguous hits
/// is never chosen, the first is. Kept, as the intended behaviour has never run.
const EIGEN_SIZE: f64 = 3.0;

pub struct RayMarching<'a, 'b> {
    tetrahedra: &'b Tetrahedralization<'a>,
    origin: Vector3<f64>,
    direction: Vector3<f64>,
    intersection: Geometry,
    previous_intersection: Geometry,
    point: Vector3<f64>,
    previous_point: Vector3<f64>,
    facets: usize,
    vertices: usize,
    edges: usize,
}

const EPSILON_FACTOR: f64 = 1e-4;

impl<'a, 'b> RayMarching<'a, 'b> {
    /// A ray from vertex `origin`, towards vertex `destination`, or away from it.
    pub fn new(
        tetrahedra: &'b Tetrahedralization<'a>,
        origin: Index,
        destination: Index,
        away: bool,
    ) -> Self {
        let vertices = tetrahedra.vertices();
        let origin_point = vertices[origin as usize];
        let mut direction = (vertices[destination as usize] - origin_point).normalize();
        if away {
            direction = -direction;
        }
        Self {
            tetrahedra,
            origin: origin_point,
            direction,
            intersection: Geometry::Vertex(origin),
            previous_intersection: Geometry::None,
            point: origin_point,
            previous_point: origin_point,
            facets: 0,
            vertices: 0,
            edges: 0,
        }
    }

    pub fn point(&self) -> Vector3<f64> {
        self.point
    }

    pub fn previous_intersection(&self) -> Geometry {
        self.previous_intersection
    }

    /// The next vertex, edge or facet the ray meets; after a facet, the same one seen from the
    /// cell beyond. `Geometry::None` where it stops.
    pub fn advance(&mut self) -> Geometry {
        self.previous_intersection = self.intersection;
        self.previous_point = self.point;

        match self.previous_intersection {
            Geometry::Facet(_) => {
                self.intersection = self.next_from_facet();
                self.facets += 1;
            }
            Geometry::Edge(_) => {
                self.intersection = self.next_from_edge();
                self.edges += 1;
            }
            Geometry::Vertex(_) => {
                self.intersection = self.next_from_vertex();
                self.vertices += 1;
            }
            Geometry::None => return Geometry::None,
        }

        let stuck = |count: usize, limit: usize| count > limit;
        match self.previous_intersection {
            Geometry::Facet(_) if stuck(self.facets, 10000) => return Geometry::None,
            Geometry::Vertex(_) if stuck(self.vertices, 1000) => return Geometry::None,
            Geometry::Edge(_) if stuck(self.edges, 1000) => return Geometry::None,
            _ => {}
        }

        // It has to go forward.
        if (self.point - self.origin).norm() <= (self.previous_point - self.origin).norm() {
            return Geometry::None;
        }

        // A facet is left on its other side directly.
        if let Geometry::Facet(facet) = self.intersection {
            let mirror = self.tetrahedra.mirror(facet);
            if self.tetrahedra.is_invalid_or_infinite(mirror.cell) {
                return Geometry::None;
            }
            self.previous_intersection = self.intersection;
            self.intersection = Geometry::Facet(mirror);
        }
        self.intersection
    }

    fn next_from_facet(&mut self) -> Geometry {
        let Geometry::Facet(from) = self.intersection else {
            unreachable!()
        };
        let mut best = (Geometry::None, self.previous_point);
        for i in 0..4 {
            // Not back through the facet it came in by.
            if i == from.local {
                continue;
            }
            let (result, ambiguous) = self.hit(Facet::new(from.cell, i));
            if result != Geometry::None {
                if !ambiguous {
                    return result;
                }
                // Upstream keeps the farthest, but compares two constants (see EIGEN_SIZE): the
                // first stays.
                if best.0 == Geometry::None {
                    best = (result, self.point);
                }
            }
        }
        self.point = best.1;
        best.0
    }

    fn next_from_edge(&mut self) -> Geometry {
        let Geometry::Edge(edge) = self.intersection else {
            unreachable!()
        };
        let mut best = (Geometry::None, self.previous_point);
        for cell in self.tetrahedra.cells_of_edge(&edge) {
            if self.tetrahedra.is_invalid_or_infinite(cell) {
                continue;
            }
            let (Some(first), Some(second)) = (
                self.tetrahedra.local_index(cell, edge.v0),
                self.tetrahedra.local_index(cell, edge.v1),
            ) else {
                continue;
            };
            // The two facets that do not touch the edge.
            for local in [first, second] {
                let (result, ambiguous) = self.hit(Facet::new(cell, local));
                if let Geometry::Edge(found) = result
                    && found.same_undirected(&edge)
                {
                    continue;
                }
                if result != Geometry::None {
                    if !ambiguous {
                        return result;
                    }
                    if best.0 == Geometry::None {
                        best = (result, self.point);
                    }
                }
            }
        }
        self.point = best.1;
        best.0
    }

    fn next_from_vertex(&mut self) -> Geometry {
        let Geometry::Vertex(vertex) = self.intersection else {
            unreachable!()
        };
        let mut best = (Geometry::None, self.previous_point);
        for &cell in self.tetrahedra.cells_of_vertex(vertex) {
            if self.tetrahedra.is_invalid_or_infinite(cell) {
                continue;
            }
            let Some(local) = self.tetrahedra.local_index(cell, vertex) else {
                continue;
            };
            let (result, ambiguous) = self.hit(Facet::new(cell, local));
            if result != Geometry::None {
                if !ambiguous {
                    return result;
                }
                if best.0 == Geometry::None {
                    best = (result, self.point);
                }
            }
        }
        self.point = best.1;
        best.0
    }

    /// Where the ray meets the plane of a triangle, as barycentric coordinates from the first
    /// vertex towards the third (`u`) and the second (`v`), and the point.
    fn plane_hit(
        &self,
        a: &Vector3<f64>,
        b: &Vector3<f64>,
        c: &Vector3<f64>,
    ) -> (f64, f64, Vector3<f64>) {
        let (o, d) = (self.origin, self.direction);
        let v0 = c - a;
        let v1 = b - a;
        let n = Vector3::new(
            v0.y * v1.z - v0.z * v1.y,
            v0.z * v1.x - v0.x * v1.z,
            v0.x * v1.y - v0.y * v1.x,
        );
        let k = ((a.x * n.x + a.y * n.y + a.z * n.z) - (n.x * o.x + n.y * o.y + n.z * o.z))
            / (n.x * d.x + n.y * d.y + n.z * d.z);
        let p = Vector3::new(o.x + d.x * k, o.y + d.y * k, o.z + d.z * k);
        let v2 = p - a;
        let dot = |x: &Vector3<f64>, y: &Vector3<f64>| x.x * y.x + x.y * y.y + x.z * y.z;
        let (dot00, dot01, dot02) = (dot(&v0, &v0), dot(&v0, &v1), dot(&v0, &v2));
        let (dot11, dot12) = (dot(&v1, &v1), dot(&v1, &v2));
        let inverse = 1.0 / (dot00 * dot11 - dot01 * dot01);
        (
            (dot11 * dot02 - dot01 * dot12) * inverse,
            (dot00 * dot12 - dot01 * dot02) * inverse,
            p,
        )
    }

    /// Whether the ray meets the triangle of a facet beyond the previous point, and what it
    /// meets: a vertex, an edge or the facet. Sets the point on a hit. The flag says the hit is
    /// ambiguous.
    fn hit(&mut self, facet: Facet) -> (Geometry, bool) {
        let t = self.tetrahedra;
        let ia = t.facet_vertex(facet, 0);
        let ib = t.facet_vertex(facet, 1);
        let ic = t.facet_vertex(facet, 2);
        let vertices = t.vertices();
        let (a, b, c) = (
            vertices[ia as usize],
            vertices[ib as usize],
            vertices[ic as usize],
        );

        let ab = (a - b).norm();
        let bc = (b - c).norm();
        let ac = (a - c).norm();
        let margin = ab.min(bc).min(ac) * EPSILON_FACTOR;
        let ambiguity = (ab + bc + ac) / 3.0 * 1.0e-2;

        let (u, v, point) = self.plane_hit(&a, &b, &c);
        if !point.x.is_normal() || !point.y.is_normal() || !point.z.is_normal() {
            return (Geometry::None, false);
        }
        if !u.is_finite() || !v.is_finite() {
            return (Geometry::None, false);
        }
        // Outside the triangle, with a margin.
        if u < -margin || v < -margin || u + v > 1.0 + margin {
            return (Geometry::None, false);
        }

        // In front of the last point.
        let diff = point - self.previous_point;
        let squared = diff.norm_squared();
        let normalised = if squared > 0.0 {
            diff / squared.sqrt()
        } else {
            diff
        };
        let along = self.direction.dot(&normalised);
        if along < margin || EIGEN_SIZE < 100.0 * f64::MIN_POSITIVE {
            return (Geometry::None, false);
        }
        let ambiguous = EIGEN_SIZE < ambiguity;

        self.point = point;
        if v < margin {
            // Along the edge AC.
            if u < margin {
                self.point = a;
                return (Geometry::Vertex(ia), ambiguous);
            }
            if u > 1.0 - margin {
                self.point = c;
                return (Geometry::Vertex(ic), ambiguous);
            }
            return (Geometry::Edge(Edge { v0: ia, v1: ic }), ambiguous);
        }
        if u < margin {
            // Along the edge AB.
            if v > 1.0 - margin {
                self.point = b;
                return (Geometry::Vertex(ib), ambiguous);
            }
            return (Geometry::Edge(Edge { v0: ia, v1: ib }), ambiguous);
        }
        if u + v > 1.0 - margin {
            return (Geometry::Edge(Edge { v0: ib, v1: ic }), ambiguous);
        }
        (Geometry::Facet(facet), ambiguous)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Points scattered in the unit cube, from a small generator.
    pub(crate) fn scattered(count: usize) -> Vec<Vector3<f64>> {
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut points: Vec<Vector3<f64>> = (0..8)
            .map(|i| {
                Vector3::new(
                    f64::from(i & 1) * 1.2 - 0.1,
                    f64::from((i >> 1) & 1) * 1.2 - 0.1,
                    f64::from((i >> 2) & 1) * 1.2 - 0.1,
                )
            })
            .collect();
        points.extend((0..count).map(|_| Vector3::new(next(), next(), next())));
        points
    }

    #[test]
    fn a_ray_between_two_vertices_arrives_at_the_second() {
        let points = scattered(300);
        let tetra = Tetrahedralization::new(&points).unwrap();
        let mut arrived = 0;
        let pairs = 40;
        for k in 0..pairs {
            let (from, to) = (8 + k as Index, 8 + 100 + k as Index);
            let mut marching = RayMarching::new(&tetra, from, to, false);
            let mut last = 0.0;
            let mut found = false;
            for _ in 0..1000 {
                let geometry = marching.advance();
                let distance = (marching.point() - points[from as usize]).norm();
                match geometry {
                    Geometry::None => break,
                    Geometry::Vertex(v) if v == to => {
                        found = true;
                        break;
                    }
                    _ => {}
                }
                // Each step goes forward.
                assert!(distance > last);
                last = distance;
            }
            arrived += usize::from(found);
        }
        // A step may stop where a ray passes a vertex or an edge too closely to tell.
        assert!(arrived >= pairs * 9 / 10, "{arrived} of {pairs} arrived");
    }

    #[test]
    fn a_ray_away_from_a_vertex_goes_the_other_way() {
        let points = scattered(100);
        let tetra = Tetrahedralization::new(&points).unwrap();
        let (from, to) = (20, 21);
        let mut marching = RayMarching::new(&tetra, from, to, true);
        let direction = (points[to as usize] - points[from as usize]).normalize();
        for _ in 0..5 {
            if marching.advance() == Geometry::None {
                break;
            }
            let moved = marching.point() - points[from as usize];
            assert!(moved.dot(&direction) < 0.0);
        }
    }
}
