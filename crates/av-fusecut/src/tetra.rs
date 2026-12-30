//! The Delaunay tetrahedralisation of the points of a cloud, as `fuseCut::Tetrahedralization`
//! has it: finite cells with four vertices and four neighbours, and one infinite cell on each
//! face of the convex hull, whose fourth vertex is [`NO_VERTEX`].
//!
//! Upstream gets the cells from Geogram; here they come from `axiolid-tetrahedralize`, which
//! gives the finite ones and the hull.

use std::collections::HashMap;

use axiolid_core::Point3;
use axiolid_tetrahedralize::{Delaunay3, Delaunay3Error};
use nalgebra::Vector3;

pub type Index = u32;

/// No cell: where a cell has no neighbour.
pub const NO_CELL: Index = Index::MAX;
/// The infinite vertex, and a vertex index that is none.
pub const NO_VERTEX: Index = Index::MAX;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot tetrahedralise the points: {0}")]
    Delaunay(Delaunay3Error),
}

/// A face of a cell: the cell and the local index of its opposite vertex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facet {
    pub cell: Index,
    pub local: u32,
}

impl Facet {
    pub fn new(cell: Index, local: u32) -> Self {
        Self { cell, local }
    }

    /// The local index of the `i`-th vertex of the face.
    pub fn index(&self, i: u32) -> u32 {
        (self.local + i + 1) % 4
    }
}

/// An edge by its two vertices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub v0: Index,
    pub v1: Index,
}

impl Edge {
    pub fn same_undirected(&self, other: &Edge) -> bool {
        (self.v0 == other.v0 && self.v1 == other.v1) || (self.v0 == other.v1 && self.v1 == other.v0)
    }
}

#[derive(Debug, Clone, Copy)]
struct Cell {
    vertices: [Index; 4],
    adjacent: [Index; 4],
}

pub struct Tetrahedralization<'a> {
    cells: Vec<Cell>,
    /// The cells around each vertex, ascending, `starts[v]..starts[v + 1]` of `around`.
    starts: Vec<usize>,
    around: Vec<Index>,
    vertices: &'a [Vector3<f64>],
}

impl<'a> Tetrahedralization<'a> {
    pub fn new(vertices: &'a [Vector3<f64>]) -> Result<Self, Error> {
        let points: Vec<Point3> = vertices
            .iter()
            .map(|v| Point3::new(v.x, v.y, v.z))
            .collect();
        let triangulation = Delaunay3::from_points(&points).map_err(Error::Delaunay)?;
        let finite = triangulation.tetrahedra();
        let hull = triangulation.hull_triangles();

        let mut cells: Vec<Cell> = finite
            .tetrahedra
            .iter()
            .zip(&finite.neighbors)
            .map(|(vertices, neighbors)| Cell {
                vertices: vertices.map(|v| v as Index),
                adjacent: neighbors.map(|n| n.map_or(NO_CELL, |n| n as Index)),
            })
            .collect();

        // One infinite cell per face of the hull, between the finite cell there and the
        // infinite cells around.
        let key = |a: Index, b: Index, c: Index| {
            let mut key = [a, b, c];
            key.sort_unstable();
            key
        };
        let mut faces: HashMap<[Index; 3], (Index, u32)> = HashMap::with_capacity(hull.len());
        for (t, cell) in cells.iter().enumerate() {
            for local in 0..4 {
                if cell.adjacent[local] == NO_CELL {
                    let [a, b, c] = other_three(&cell.vertices, local);
                    faces.insert(key(a, b, c), (t as Index, local as u32));
                }
            }
        }
        let first_infinite = cells.len() as Index;
        let mut edges: HashMap<(Index, Index), Vec<Index>> = HashMap::with_capacity(hull.len() * 2);
        for (h, triangle) in hull.iter().enumerate() {
            let [a, b, c] = triangle.map(|v| v as Index);
            let infinite = first_infinite + h as Index;
            let (finite_cell, local) = faces[&key(a, b, c)];
            cells[finite_cell as usize].adjacent[local as usize] = infinite;
            cells.push(Cell {
                vertices: [a, b, c, NO_VERTEX],
                adjacent: [NO_CELL, NO_CELL, NO_CELL, finite_cell],
            });
            for (slot, (u, v)) in [(0, (b, c)), (1, (c, a)), (2, (a, b))] {
                let edge = (u.min(v), u.max(v));
                edges.entry(edge).or_default().push(infinite * 4 + slot);
            }
        }
        // The two hull cells that share an edge are neighbours across it.
        for sides in edges.values() {
            if let [first, second] = sides[..] {
                cells[(first / 4) as usize].adjacent[(first % 4) as usize] = second / 4;
                cells[(second / 4) as usize].adjacent[(second % 4) as usize] = first / 4;
            }
        }

        // The cells of each vertex.
        let mut counts = vec![0usize; vertices.len() + 1];
        for cell in &cells {
            for &v in &cell.vertices {
                if v != NO_VERTEX {
                    counts[v as usize + 1] += 1;
                }
            }
        }
        for i in 0..vertices.len() {
            counts[i + 1] += counts[i];
        }
        let starts = counts.clone();
        let mut around = vec![0; starts[vertices.len()]];
        let mut next = counts;
        for (ci, cell) in cells.iter().enumerate() {
            for &v in &cell.vertices {
                if v != NO_VERTEX {
                    around[next[v as usize]] = ci as Index;
                    next[v as usize] += 1;
                }
            }
        }

        Ok(Self {
            cells,
            starts,
            around,
            vertices,
        })
    }

    pub fn vertices(&self) -> &'a [Vector3<f64>] {
        self.vertices
    }

    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    pub fn cell_vertex(&self, cell: Index, local: u32) -> Index {
        self.cells[cell as usize].vertices[local as usize]
    }

    pub fn cell_adjacent(&self, cell: Index, local: u32) -> Index {
        self.cells[cell as usize].adjacent[local as usize]
    }

    /// The local index of a vertex in a cell.
    pub fn local_index(&self, cell: Index, vertex: Index) -> Option<u32> {
        self.cells[cell as usize]
            .vertices
            .iter()
            .position(|&v| v == vertex)
            .map(|i| i as u32)
    }

    pub fn is_infinite(&self, cell: Index) -> bool {
        self.cells[cell as usize].vertices.contains(&NO_VERTEX)
    }

    pub fn is_invalid_or_infinite(&self, cell: Index) -> bool {
        cell == NO_CELL || self.is_infinite(cell)
    }

    /// The cells around a vertex, in ascending order.
    pub fn cells_of_vertex(&self, vertex: Index) -> &[Index] {
        &self.around[self.starts[vertex as usize]..self.starts[vertex as usize + 1]]
    }

    /// The cells that have both vertices of an edge, ascending.
    pub fn cells_of_edge(&self, edge: &Edge) -> Vec<Index> {
        let (a, b) = (self.cells_of_vertex(edge.v0), self.cells_of_vertex(edge.v1));
        let (mut i, mut j) = (0, 0);
        let mut both = Vec::new();
        while i < a.len() && j < b.len() {
            match a[i].cmp(&b[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    both.push(a[i]);
                    i += 1;
                    j += 1;
                }
            }
        }
        both
    }

    /// The cells on the two sides of a facet that are not infinite.
    pub fn cells_of_facet(&self, facet: Facet) -> Vec<Index> {
        let mut cells = vec![facet.cell];
        let mirror = self.mirror(facet);
        if !self.is_invalid_or_infinite(mirror.cell) {
            cells.push(mirror.cell);
        }
        cells
    }

    /// The vertices that share an edge with a vertex, ascending, the infinite one included.
    pub fn neighbours(&self, vertex: Index) -> Vec<Index> {
        let mut found: Vec<Index> = self
            .cells_of_vertex(vertex)
            .iter()
            .flat_map(|&c| self.cells[c as usize].vertices)
            .filter(|&v| v != vertex)
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The global index of the `i`-th vertex of a facet.
    pub fn facet_vertex(&self, facet: Facet, i: u32) -> Index {
        self.cell_vertex(facet.cell, facet.index(i))
    }

    pub fn opposite_vertex(&self, facet: Facet) -> Index {
        self.cell_vertex(facet.cell, facet.local)
    }

    /// The same face seen from the neighbouring cell; its cell is [`NO_CELL`] without one.
    pub fn mirror(&self, facet: Facet) -> Facet {
        let face = [
            self.facet_vertex(facet, 0),
            self.facet_vertex(facet, 1),
            self.facet_vertex(facet, 2),
        ];
        let cell = self.cell_adjacent(facet.cell, facet.local);
        let mut out = Facet {
            cell,
            local: NO_VERTEX,
        };
        if cell != NO_CELL {
            for k in 0..4 {
                if !face.contains(&self.cell_vertex(cell, k)) {
                    out.local = k;
                    return out;
                }
            }
        }
        out
    }

    fn point(&self, vertex: Index) -> Vector3<f64> {
        self.vertices[vertex as usize]
    }

    /// Upstream's weight of a face by how close to the cells' spheres' centres it lies: 1 minus
    /// the least of the cosines between the face's normal and the way to the two centres.
    pub fn face_weight(&self, facet: Facet) -> f64 {
        let mirror = self.mirror(facet);
        let s1 = self.circumcentre(facet.cell);
        let s2 = self.circumcentre(mirror.cell);
        let a = self.point(self.facet_vertex(facet, 0));
        let b = self.point(self.facet_vertex(facet, 1));
        let c = self.point(self.facet_vertex(facet, 2));
        let normal = (b - a).normalize().cross(&(c - a).normalize()).normalize();
        let acute = |centre: Vector3<f64>| {
            let mut angle =
                av_mvs::geometry::angle_between_vectors(&normal, &(a - centre).normalize()).abs();
            if angle > 90.0 {
                angle = 180.0 - angle;
            }
            angle * (std::f64::consts::PI / 180.0)
        };
        let (a1, a2) = (acute(s1), acute(s2));
        let weight = 1.0 - a1.cos().min(a2.cos());
        if weight.is_nan() || !(0.0..=1.0).contains(&weight) {
            1.0
        } else {
            weight
        }
    }

    /// The centre of the sphere through the four vertices of a cell. Upstream computes it in
    /// double precision and keeps the offset from the first vertex as floats.
    pub fn circumcentre(&self, cell: Index) -> Vector3<f64> {
        let r0 = self.point(self.cell_vertex(cell, 0));
        let d1 = self.point(self.cell_vertex(cell, 1)) - r0;
        let d2 = self.point(self.cell_vertex(cell, 2)) - r0;
        let d3 = self.point(self.cell_vertex(cell, 3)) - r0;
        let (d1x, d1y, d1z) = (d1.x, d1.y, d1.z);
        let (d2x, d2y, d2z) = (d2.x, d2.y, d2.z);
        let (d3x, d3y, d3z) = (d3.x, d3.y, d3.z);
        let denominator = 2.0 * d1x * d2y * d3z - 2.0 * d1x * d2z * d3y - 2.0 * d1y * d2x * d3z
            + 2.0 * d1y * d2z * d3x
            + 2.0 * d1z * d2x * d3y
            - 2.0 * d1z * d2y * d3x;
        let x = -(-(d1x * d2y * d3z * d1x - d1x * d2z * d3y * d1x + d1y * d2y * d3z * d1y
            - d1y * d2z * d3y * d1y
            + d1z * d2y * d3z * d1z
            - d1z * d2z * d3y * d1z
            - d1y * d2x * d3z * d2x
            + d1z * d2x * d3y * d2x
            - d1y * d2y * d3z * d2y
            + d1z * d2y * d3y * d2y
            - d1y * d2z * d3z * d2z
            + d1z * d2z * d3y * d2z
            + d1y * d2z * d3x * d3x
            - d1z * d2y * d3x * d3x
            + d1y * d2z * d3y * d3y
            - d1z * d2y * d3y * d3y
            + d1y * d2z * d3z * d3z
            - d1z * d2y * d3z * d3z)
            / denominator);
        let y = -((d1x * d2x * d3z * d1x - d1x * d2z * d3x * d1x + d1y * d2x * d3z * d1y
            - d1y * d2z * d3x * d1y
            + d1z * d2x * d3z * d1z
            - d1z * d2z * d3x * d1z
            - d1x * d2x * d3z * d2x
            + d1z * d2x * d3x * d2x
            - d1x * d2y * d3z * d2y
            + d1z * d2y * d3x * d2y
            - d1x * d2z * d3z * d2z
            + d1z * d2z * d3x * d2z
            + d1x * d2z * d3x * d3x
            - d1z * d2x * d3x * d3x
            + d1x * d2z * d3y * d3y
            - d1z * d2x * d3y * d3y
            + d1x * d2z * d3z * d3z
            - d1z * d2x * d3z * d3z)
            / denominator);
        let z = -(-(d1x * d2x * d3y * d1x - d1x * d2y * d3x * d1x + d1y * d2x * d3y * d1y
            - d1y * d2y * d3x * d1y
            + d1z * d2x * d3y * d1z
            - d1z * d2y * d3x * d1z
            - d1x * d2x * d3y * d2x
            + d1y * d2x * d3x * d2x
            - d1x * d2y * d3y * d2y
            + d1y * d2y * d3x * d2y
            - d1x * d2z * d3y * d2z
            + d1y * d2z * d3x * d2z
            + d1x * d2y * d3x * d3x
            - d1y * d2x * d3x * d3x
            + d1x * d2y * d3y * d3y
            - d1y * d2x * d3y * d3y
            + d1x * d2y * d3z * d3z
            - d1y * d2x * d3z * d3z)
            / denominator);
        r0 + Vector3::new(
            f64::from(x as f32),
            f64::from(y as f32),
            f64::from(z as f32),
        )
    }
}

fn other_three(vertices: &[Index; 4], local: usize) -> [Index; 3] {
    let mut rest = [0; 3];
    let mut n = 0;
    for (i, &v) in vertices.iter().enumerate() {
        if i != local {
            rest[n] = v;
            n += 1;
        }
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Vec<Vector3<f64>> {
        let mut points = Vec::new();
        for x in [0.0, 1.0] {
            for y in [0.0, 1.0] {
                for z in [0.0, 1.0] {
                    points.push(Vector3::new(x, y, z));
                }
            }
        }
        // A point inside, a little off the centre so that nothing is cospherical.
        points.push(Vector3::new(0.4, 0.45, 0.55));
        points
    }

    #[test]
    fn hull_cells_are_infinite_and_neighbours_agree() {
        let points = cube();
        let t = Tetrahedralization::new(&points).unwrap();
        let infinite = (0..t.cell_count() as Index)
            .filter(|&c| t.is_infinite(c))
            .count();
        // A cube's hull has 12 triangles.
        assert_eq!(infinite, 12);
        for c in 0..t.cell_count() as Index {
            for k in 0..4 {
                let n = t.cell_adjacent(c, k);
                assert_ne!(n, NO_CELL);
                // The neighbour points back.
                assert!((0..4).any(|j| t.cell_adjacent(n, j) == c));
                let mirror = t.mirror(Facet::new(c, k));
                assert_eq!(mirror.cell, n);
            }
        }
    }

    #[test]
    fn the_circumcentre_is_equally_far_from_all_four_vertices() {
        let points = cube();
        let t = Tetrahedralization::new(&points).unwrap();
        let cell = (0..t.cell_count() as Index)
            .find(|&c| !t.is_infinite(c))
            .unwrap();
        let centre = t.circumcentre(cell);
        let distances: Vec<f64> = (0..4)
            .map(|k| (points[t.cell_vertex(cell, k) as usize] - centre).norm())
            .collect();
        // The centre is kept as floats, as upstream does.
        assert!(distances.iter().all(|d| (d - distances[0]).abs() < 1e-5));
    }
}
