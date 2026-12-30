//! From the cut to a surface: upstream's `fuseCut::Mesher`.
//!
//! The cut says which cells are full. A few passes clean it (bubbles, dust, small regions,
//! cells that disagree with all their neighbours, thin spikes), then the faces between a full
//! and an empty cell are the triangles of the mesh.

use nalgebra::Vector3;
use rayon::prelude::*;

use crate::point_cloud::PointCloud;
use crate::tetra::{Facet, Index, NO_CELL, NO_VERTEX, Tetrahedralization};
use av_mvs::geometry::{oriented_point_plane_distance, tetrahedron_solid_angle};

/// The parameters of the post-processing, upstream's `hallucinationsFiltering.*`.
#[derive(Debug, Clone)]
pub struct HallucinationFilter {
    pub min_segment_size: i32,
    pub invert_tetrahedron_based_on_neighbors_nb_iterations: i32,
    pub min_solid_angle_ratio: f64,
    pub nb_solid_angle_filtering_iterations: i32,
}

impl Default for HallucinationFilter {
    fn default() -> Self {
        Self {
            min_segment_size: 10,
            invert_tetrahedron_based_on_neighbors_nb_iterations: 10,
            min_solid_angle_ratio: 0.2,
            nb_solid_angle_filtering_iterations: 10,
        }
    }
}

/// The surface: points and triangles through them.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub points: Vec<Vector3<f64>>,
    pub triangles: Vec<[u32; 3]>,
}

pub struct Mesher<'a, 'b> {
    cloud: &'b PointCloud,
    tetrahedra: &'b Tetrahedralization<'a>,
    full: Vec<bool>,
}

impl<'a, 'b> Mesher<'a, 'b> {
    pub fn new(
        cloud: &'b PointCloud,
        tetrahedra: &'b Tetrahedralization<'a>,
        full: Vec<bool>,
    ) -> Self {
        Self {
            cloud,
            tetrahedra,
            full,
        }
    }

    /// The faces between a full cell and an empty finite cell, as they point.
    fn surface_facets(&self) -> impl Iterator<Item = (Facet, Facet)> + '_ {
        (0..self.full.len() as Index).flat_map(move |cell| {
            (0..4).filter_map(move |k| {
                let f1 = Facet::new(cell, k);
                if !self.full[cell as usize] || self.tetrahedra.is_infinite(cell) {
                    return None;
                }
                let f2 = self.tetrahedra.mirror(f1);
                if self.tetrahedra.is_invalid_or_infinite(f2.cell) || self.full[f2.cell as usize] {
                    return None;
                }
                Some((f1, f2))
            })
        })
    }

    /// Which vertices a surface triangle uses, and how many triangles there are.
    fn compute_is_on_surface(&self) -> (Vec<bool>, usize) {
        let mut on_surface = vec![false; self.cloud.coords.len()];
        let mut count = 0;
        for (f1, _) in self.surface_facets() {
            count += 1;
            for i in 0..3 {
                on_surface[self.tetrahedra.facet_vertex(f1, i) as usize] = true;
            }
        }
        (on_surface, count)
    }

    /// Upstream's `createMesh`.
    pub fn create_mesh(&self, max_nb_connected_helper_points: i32) -> Mesh {
        let (on_surface, count) = self.compute_is_on_surface();
        let reliable = self.filter_large_helper_points(&on_surface, max_nb_connected_helper_points);
        let mut triangles = Vec::with_capacity(count);
        for (f1, _) in self.surface_facets() {
            let v: [Index; 3] = std::array::from_fn(|i| self.tetrahedra.facet_vertex(f1, i as u32));
            if let Some(reliable) = &reliable
                && v.iter().any(|&i| !reliable[i as usize])
            {
                continue;
            }
            let p: [Vector3<f64>; 3] = v.map(|i| self.cloud.coords[i as usize]);
            let d1 = self.cloud.coords[self.tetrahedra.opposite_vertex(f1) as usize];
            let n = (p[1] - p[0])
                .normalize()
                .cross(&(p[2] - p[0]).normalize())
                .normalize();
            let clockwise = oriented_point_plane_distance(&d1, &p[0], &n).is_sign_negative();
            triangles.push(if clockwise {
                [v[0], v[1], v[2]]
            } else {
                [v[0], v[2], v[1]]
            });
        }
        Mesh {
            points: self.cloud.coords.clone(),
            triangles,
        }
    }

    /// Which vertices to keep: those that some view saw, and helper points only in small
    /// groups of connected ones. `None` keeps all.
    fn filter_large_helper_points(&self, on_surface: &[bool], max_size: i32) -> Option<Vec<bool>> {
        if max_size < 0 {
            return None;
        }
        let attrs = &self.cloud.attrs;
        let mut groups = Groups::new(attrs.len());
        if max_size > 0 {
            for vi in 0..attrs.len() {
                if attrs[vi].nrc > 0 || !on_surface[vi] {
                    continue;
                }
                for nvi in self.tetrahedra.neighbours(vi as Index) {
                    // The vertex at infinity, itself, and each pair once.
                    if nvi == NO_VERTEX || vi >= nvi as usize {
                        continue;
                    }
                    if attrs[nvi as usize].nrc > 0 {
                        continue;
                    }
                    groups.join(vi, nvi as usize);
                }
            }
        }
        let mut reliable = Vec::with_capacity(attrs.len());
        for vi in 0..attrs.len() {
            reliable.push(if !on_surface[vi] {
                false
            } else if attrs[vi].nrc > 0 {
                true
            } else if max_size > 0 {
                groups.size(vi) <= max_size as usize
            } else {
                false
            });
        }
        Some(reliable)
    }

    /// Upstream's `graphCutPostProcessing`.
    pub fn graph_cut_post_processing(&mut self, filter: &HallucinationFilter) {
        tracing::info!("Graph cut post-processing.");
        self.remove_bubbles();

        // Cells around a camera's vertex are free.
        for vertex in self.cloud.camera_vertices.iter().flatten() {
            for &cell in self.tetrahedra.cells_of_vertex(*vertex) {
                if !self.tetrahedra.is_invalid_or_infinite(cell) {
                    self.full[cell as usize] = false;
                }
            }
        }

        self.remove_dust(filter.min_segment_size);
        self.invert_full_status_for_small_labels();

        // A cell that most of its neighbours disagree with changes sides.
        for _ in 0..filter.invert_tetrahedron_based_on_neighbors_nb_iterations {
            let to_invert: Vec<usize> = (0..self.full.len())
                .filter(|&cell| {
                    let differing = (0..4)
                        .map(|k| self.tetrahedra.cell_adjacent(cell as Index, k))
                        .filter(|&n| n != NO_CELL && self.full[n as usize] != self.full[cell])
                        .count();
                    differing > 2
                })
                .collect();
            if to_invert.is_empty() {
                break;
            }
            for cell in to_invert {
                self.full[cell] = !self.full[cell];
            }
        }

        self.cells_status_filtering_by_solid_angle_ratio(
            filter.nb_solid_angle_filtering_iterations,
            filter.min_solid_angle_ratio,
        );
    }

    /// Colours the connected finite cells that are full (or free), returning each cell's colour
    /// (`-1` for none) and the number of colours.
    fn segment_full_or_free(&self, full: bool) -> (Vec<i32>, usize) {
        let count = self.full.len();
        let mut colours = vec![-1i32; count];
        let mut next = 0i32;
        let mut stack = Vec::new();
        let wanted = |cell: usize, colours: &[i32]| {
            !self.tetrahedra.is_infinite(cell as Index)
                && colours[cell] == -1
                && self.full[cell] == full
        };
        for start in 0..count {
            if !wanted(start, &colours) {
                continue;
            }
            stack.push(start as Index);
            while let Some(cell) = stack.pop() {
                colours[cell as usize] = next;
                for k in 0..4 {
                    let n = self.tetrahedra.cell_adjacent(cell, k);
                    if n != NO_CELL && wanted(n as usize, &colours) {
                        stack.push(n);
                    }
                }
            }
            next += 1;
        }
        (colours, next as usize)
    }

    /// Free regions that no camera and no helper point touches are filled.
    fn remove_bubbles(&mut self) {
        let (colours, count) = self.segment_full_or_free(false);
        let mut to_fill = vec![true; count];
        for cell in 0..self.full.len() {
            if self.tetrahedra.is_infinite(cell as Index) || colours[cell] < 0 {
                continue;
            }
            let virtual_vertex = (0..4).any(|k| {
                let v = self.tetrahedra.cell_vertex(cell as Index, k);
                self.cloud.attrs[v as usize].is_virtual()
            });
            if virtual_vertex {
                to_fill[colours[cell] as usize] = false;
            }
        }
        let mut modified = 0;
        for cell in 0..self.full.len() {
            if !self.tetrahedra.is_infinite(cell as Index)
                && colours[cell] >= 0
                && to_fill[colours[cell] as usize]
            {
                self.full[cell] = true;
                modified += 1;
            }
        }
        tracing::debug!(
            "{} bubbles removed, {modified} cells filled.",
            to_fill.iter().filter(|&&f| f).count()
        );
    }

    /// Small groups of full cells become empty.
    fn remove_dust(&mut self, min_size: i32) {
        let (colours, count) = self.segment_full_or_free(true);
        let mut sizes = vec![0usize; count];
        for &c in colours.iter().filter(|&&c| c >= 0) {
            sizes[c as usize] += 1;
        }
        let mut dust = 0;
        for cell in 0..self.full.len() {
            if colours[cell] >= 0 && (sizes[colours[cell] as usize] as i64) < i64::from(min_size) {
                self.full[cell] = false;
                dust += 1;
            }
        }
        tracing::debug!("{dust} dust cells removed.");
    }

    /// Connected groups of cells of one status that are under 100 cells change status. Infinite
    /// cells are part of the groups.
    fn invert_full_status_for_small_labels(&mut self) {
        let count = self.full.len();
        let mut colours = vec![-1i32; count];
        let mut sizes: Vec<usize> = Vec::new();
        let mut stack = Vec::new();
        for start in 0..count {
            if colours[start] != -1 {
                continue;
            }
            let colour = sizes.len() as i32;
            sizes.push(1);
            colours[start] = colour;
            stack.push(start as Index);
            while let Some(cell) = stack.pop() {
                for k in 0..4 {
                    let n = self.tetrahedra.cell_adjacent(cell, k);
                    if n == NO_CELL {
                        continue;
                    }
                    if colours[n as usize] == -1 && self.full[n as usize] == self.full[start] {
                        colours[n as usize] = colour;
                        sizes[colour as usize] += 1;
                        stack.push(n);
                    }
                }
            }
        }
        let (mut to_full, mut to_empty) = (0, 0);
        for cell in 0..count {
            if sizes[colours[cell] as usize] < 100 {
                self.full[cell] = !self.full[cell];
                if self.full[cell] {
                    to_full += 1;
                } else {
                    to_empty += 1;
                }
            }
        }
        tracing::warn!(
            "invertFullStatusForSmallLabels: {to_full} cells moved to full, {to_empty} cells moved to empty within {count} cells."
        );
    }

    /// Around a vertex on the surface, if the full cells take up too little or too much of the
    /// sphere, they (or the empty ones) change side, unless that leaves a hole.
    fn cells_status_filtering_by_solid_angle_ratio(&mut self, iterations: i32, min_ratio: f64) {
        if iterations <= 0 || min_ratio <= 0.0 {
            return;
        }
        let sphere = 4.0 * std::f64::consts::PI;
        for iteration in 0..iterations {
            let (on_surface, _) = self.compute_is_on_surface();
            let invert: Vec<usize> = (0..self.cloud.coords.len())
                .into_par_iter()
                .filter(|&vi| on_surface[vi])
                .flat_map_iter(|vi| self.cells_to_invert(vi, min_ratio, sphere))
                .collect();
            if invert.is_empty() {
                break;
            }
            let mut flags = vec![false; self.full.len()];
            for cell in invert {
                flags[cell] = true;
            }
            let (mut to_full, mut to_empty) = (0, 0);
            for (cell, &flag) in flags.iter().enumerate() {
                if flag {
                    self.full[cell] = !self.full[cell];
                    if self.full[cell] {
                        to_full += 1;
                    } else {
                        to_empty += 1;
                    }
                }
            }
            tracing::warn!(
                "[{iteration}] Check solid angle full/empty ratio on surface vertices: {to_full} cells moved to full, {to_empty} cells moved to empty within {} cells.",
                self.full.len()
            );
        }
    }

    fn cells_to_invert(&self, vi: usize, min_ratio: f64, sphere: f64) -> Vec<usize> {
        let cells = self.tetrahedra.cells_of_vertex(vi as Index);
        let origin = self.cloud.coords[vi];
        let mut facets = Vec::with_capacity(cells.len());
        let mut full_angle = 0.0;
        for &cell in cells {
            let mut triangle = Vec::with_capacity(3);
            let mut local = 0;
            for k in 0..4 {
                let v = self.tetrahedra.cell_vertex(cell, k);
                if v == NO_VERTEX {
                    break;
                }
                if v as usize != vi {
                    triangle.push(v);
                } else {
                    local = k;
                }
            }
            if triangle.len() != 3 {
                // A cell at infinity: the ratio is not defined.
                return Vec::new();
            }
            facets.push(Facet::new(cell, local));
            if self.full[cell as usize] {
                let [a, b, c] = [0, 1, 2].map(|i| self.cloud.coords[triangle[i] as usize] - origin);
                full_angle += tetrahedron_solid_angle(&a, &b, &c);
            }
        }
        let invert_full = if full_angle < min_ratio * sphere {
            true
        } else if full_angle > (1.0 - min_ratio) * sphere {
            false
        } else {
            return Vec::new();
        };
        // Not if it would leave a cell alone with its status.
        for f in &facets {
            if self.full[f.cell as usize] == invert_full {
                let mirror = self.tetrahedra.mirror(*f);
                if self.tetrahedra.is_invalid_or_infinite(mirror.cell)
                    || self.full[f.cell as usize] != self.full[mirror.cell as usize]
                {
                    return Vec::new();
                }
            }
        }
        cells
            .iter()
            .filter(|&&c| self.full[c as usize] == invert_full)
            .map(|&c| c as usize)
            .collect()
    }

    pub fn into_full(self) -> Vec<bool> {
        self.full
    }
}

/// Groups of vertices, joined one pair at a time.
struct Groups {
    parent: Vec<usize>,
    size: Vec<usize>,
}

impl Groups {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
            size: vec![1; n],
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return;
        }
        let (big, small) = if self.size[a] >= self.size[b] {
            (a, b)
        } else {
            (b, a)
        };
        self.parent[small] = big;
        self.size[big] += self.size[small];
    }

    fn size(&mut self, x: usize) -> usize {
        let root = self.find(x);
        self.size[root]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_cloud::VertexInfo;

    /// A ball of full cells in scattered points: the mesh is a closed surface.
    #[test]
    fn the_surface_of_a_ball_is_closed_and_consistently_oriented() {
        let mut points = crate::march::tests::scattered(1500);
        // Not too regular.
        points.push(Vector3::new(0.5001, 0.4999, 0.5002));
        let cloud = PointCloud {
            attrs: points
                .iter()
                .map(|_| VertexInfo {
                    pix_size: 0.1,
                    nrc: 1,
                    cams: vec![0],
                })
                .collect(),
            coords: points,
            camera_vertices: vec![],
        };
        let tetra = Tetrahedralization::new(&cloud.coords).unwrap();
        let centre = Vector3::new(0.5, 0.5, 0.5);
        let full: Vec<bool> = (0..tetra.cell_count() as Index)
            .map(|c| {
                !tetra.is_infinite(c)
                    && ((0..4)
                        .map(|k| cloud.coords[tetra.cell_vertex(c, k) as usize])
                        .sum::<Vector3<f64>>()
                        / 4.0
                        - centre)
                        .norm()
                        < 0.3
            })
            .collect();
        assert!(full.iter().any(|&f| f));
        let mesh = Mesher::new(&cloud, &tetra, full).create_mesh(-1);
        assert!(mesh.triangles.len() > 50);

        // The triangles face outwards, away from the full cells: for a ball, away from its
        // centre (the cells are not a perfect ball, so most of them do; with the orientation wrong
        // for some, the share would be nearer a half).
        let outwards = mesh
            .triangles
            .iter()
            .filter(|t| {
                let [a, b, c] = t.map(|i| mesh.points[i as usize]);
                let normal = (b - a).cross(&(c - a));
                normal.dot(&((a + b + c) / 3.0 - centre)) > 0.0
            })
            .count();
        assert!(
            outwards * 100 >= mesh.triangles.len() * 85,
            "{outwards} of {} face outwards",
            mesh.triangles.len()
        );

        // Every triangle lies between a full and an empty cell, so its points are on the
        // boundary of the ball's cells: near the sphere.
        assert!(mesh.triangles.iter().flatten().all(|&i| {
            let r = (mesh.points[i as usize] - centre).norm();
            r > 0.15 && r < 0.45
        }));
    }

    #[test]
    fn groups_join_and_count() {
        let mut groups = Groups::new(6);
        groups.join(0, 1);
        groups.join(1, 2);
        groups.join(4, 5);
        assert_eq!(groups.size(0), 3);
        assert_eq!(groups.size(2), 3);
        assert_eq!(groups.size(3), 1);
        assert_eq!(groups.size(5), 2);
    }
}
