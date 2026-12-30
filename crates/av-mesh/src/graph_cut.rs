//! The graph of the cells and its cut: upstream's `fuseCut::GraphFiller`.
//!
//! Each point votes along the rays to the cameras that saw it: the cells between it and the
//! camera are empty, the cells just behind it are full. The cells and the faces between them
//! become the nodes and edges of a graph, and a minimum cut of it separates empty from full.

use av_robust::MaxFlow;
use av_system::progress::Progress;
use std::sync::atomic::{AtomicU32, Ordering};

use rayon::prelude::*;

use crate::cameras::Cameras;
use crate::filter::pixel_size;
use crate::march::{Geometry, RayMarching};
use crate::point_cloud::PointCloud;
use crate::tetra::{Facet, Index, NO_CELL, Tetrahedralization};

#[derive(Debug, Clone)]
pub struct GraphSettings {
    pub n_pixel_size_behind: f64,
    pub full_weight: f32,
    pub vote_filtering_for_weakly_supported_surfaces: bool,
    /// Replaces the number of views that saw a point as its weight.
    pub force_weight: Option<f32>,
}

impl Default for GraphSettings {
    fn default() -> Self {
        Self {
            n_pixel_size_behind: 4.0,
            full_weight: 1.0,
            vote_filtering_for_weakly_supported_surfaces: true,
            force_weight: None,
        }
    }
}

/// A float that several threads add to. Upstream adds to floats through `boost::atomic_ref`.
#[derive(Default)]
struct AtomicF32(AtomicU32);

impl AtomicF32 {
    fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    fn store(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }

    fn add(&self, value: f32) {
        let mut current = self.0.load(Ordering::Relaxed);
        loop {
            let next = (f32::from_bits(current) + value).to_bits();
            match self
                .0
                .compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => return,
                Err(seen) => current = seen,
            }
        }
    }
}

/// What the votes add up to in a cell.
#[derive(Default)]
struct CellInfo {
    /// The weight of the edge from the source (empty).
    s_weight: AtomicF32,
    /// The weight of the edge to the sink (full).
    t_weight: AtomicF32,
    /// Raised where a surface is forced.
    on: AtomicF32,
    /// How much the cell is seen as empty.
    emptiness: AtomicF32,
    /// The votes for each of the four faces.
    face_votes: [AtomicF32; 4],
}

/// The cells and what the rays from the points say of them.
pub struct GraphFiller<'a, 'b> {
    cameras: &'b Cameras,
    cloud: &'b PointCloud,
    tetrahedra: &'b Tetrahedralization<'a>,
    cells: Vec<CellInfo>,
    settings: GraphSettings,
}

/// The cells around a vertex, an edge or a facet that a ray met.
fn cells_of(tetrahedra: &Tetrahedralization, geometry: Geometry) -> Vec<Index> {
    match geometry {
        Geometry::Vertex(v) => tetrahedra.cells_of_vertex(v).to_vec(),
        Geometry::Edge(e) => tetrahedra.cells_of_edge(&e),
        Geometry::Facet(f) => tetrahedra.cells_of_facet(f),
        Geometry::None => Vec::new(),
    }
}

impl<'a, 'b> GraphFiller<'a, 'b> {
    pub fn new(
        cameras: &'b Cameras,
        cloud: &'b PointCloud,
        tetrahedra: &'b Tetrahedralization<'a>,
        settings: GraphSettings,
    ) -> Self {
        let cells = (0..tetrahedra.cell_count())
            .map(|_| CellInfo::default())
            .collect();
        Self {
            cameras,
            cloud,
            tetrahedra,
            cells,
            settings,
        }
    }

    /// Upstream's `build`: the votes of all points, and the forced surfaces.
    pub fn build(&mut self, progress: &Progress) {
        let gradient = self.settings.vote_filtering_for_weakly_supported_surfaces;
        let points = self.cloud.coords.len() as u64;
        progress
            .start()
            .set_total(points * (1 + u64::from(gradient)));
        let infinite = i32::MAX as f32;
        for (cell, info) in self.cells.iter().enumerate() {
            if self.tetrahedra.is_infinite(cell as Index) {
                info.s_weight.add(infinite);
            }
        }
        self.fill_graph(progress);
        if gradient {
            self.force_t_edges_by_gradient(progress);
        }
    }

    fn camera_vertex(&self, camera: u32) -> Option<Index> {
        self.cloud
            .camera_vertices
            .get(camera as usize)
            .copied()
            .flatten()
    }

    fn fill_graph(&self, progress: &Progress) {
        tracing::info!("Computing s-t graph weights.");
        (0..self.cloud.coords.len())
            .into_par_iter()
            .for_each(|vertex| {
                progress.add(1);
                let info = &self.cloud.attrs[vertex];
                if !info.is_real() {
                    return;
                }
                let weight = self.settings.force_weight.unwrap_or(info.nrc as f32);
                for &camera in &info.cams {
                    self.ray_marching_empty(vertex as Index, camera, weight);
                    self.ray_marching_full(
                        vertex as Index,
                        camera,
                        weight * self.settings.full_weight,
                    );
                }
            });
    }

    /// From a point to the camera: the cells it crosses are empty.
    fn ray_marching_empty(&self, vertex: Index, camera: u32, weight: f32) {
        let infinite = i32::MAX as f32;
        let Some(camera_vertex) = self.camera_vertex(camera) else {
            return;
        };
        let origin = self.cloud.coords[vertex as usize];
        let centre = self.cameras.cameras[camera as usize].center;
        let point_cam_distance = (centre - origin).norm();

        let mut marching = RayMarching::new(self.tetrahedra, vertex, camera_vertex, false);
        let mut geometry = Geometry::Vertex(vertex);
        let mut intersect = origin;
        let mut last_facet: Option<Facet> = None;
        // Until the camera's vertex is reached, or the ray cannot go on.
        while !matches!(geometry, Geometry::Vertex(_)) || (centre - intersect).norm() >= 1.0e-3 {
            let previous = geometry;
            geometry = marching.advance();
            intersect = marching.point();
            if geometry == Geometry::None {
                break;
            }
            match geometry {
                Geometry::Facet(facet) => {
                    if let Geometry::Facet(before) = marching.previous_intersection() {
                        let cell = &self.cells[before.cell as usize];
                        cell.emptiness.add(weight);
                        cell.face_votes[before.local as usize].add(weight);
                    }
                    last_facet = Some(facet);
                }
                _ => {
                    if let Geometry::Facet(before) = previous {
                        self.cells[before.cell as usize].emptiness.add(weight);
                    }
                }
            }
            // The last part of the way is empty up to the camera: tied to the source.
            if let Some(facet) = last_facet
                && (centre - intersect).norm() < 0.2 * point_cam_distance
            {
                self.cells[facet.cell as usize].s_weight.store(infinite);
            }
        }
        if let Some(facet) = last_facet {
            self.cells[facet.cell as usize].s_weight.store(infinite);
        }
    }

    /// From a point away from the camera, for a few pixels' size: the cells just behind the
    /// surface are full.
    fn ray_marching_full(&self, vertex: Index, camera: u32, weight: f32) {
        let Some(camera_vertex) = self.camera_vertex(camera) else {
            return;
        };
        let origin = self.cloud.coords[vertex as usize];
        let pix_size = f64::from(self.cloud.attrs[vertex as usize].pix_size);
        let max_distance = self.settings.n_pixel_size_behind * pix_size;
        if pix_size <= 0.0 {
            return;
        }
        let mut marching = RayMarching::new(self.tetrahedra, vertex, camera_vertex, true);
        let mut intersect = origin;
        let mut last_facet: Option<Facet> = None;
        while (origin - intersect).norm() < max_distance {
            let geometry = marching.advance();
            intersect = marching.point();
            match geometry {
                Geometry::None => break,
                Geometry::Facet(facet) => {
                    last_facet = Some(facet);
                    self.cells[facet.cell as usize].face_votes[facet.local as usize].add(weight);
                }
                _ => {}
            }
        }
        if let Some(facet) = last_facet {
            self.cells[facet.cell as usize].t_weight.add(weight);
        }
    }

    /// Upstream's `forceTedgesByGradientIJCV`: where the emptiness jumps in front of a point and
    /// is quiet behind it, the cell behind is forced to be full.
    fn force_t_edges_by_gradient(&self, progress: &Progress) {
        const FORCE_T_EDGE_DELTA: f32 = 0.1;
        const MIN_JUMP_PART_RANGE: f32 = 10000.0;
        const MAX_SILENT_PART_RANGE: f32 = 100.0;
        const N_SIGMA_JUMP_PART: f32 = 4.0;
        const N_SIGMA_FRONT_SILENT_PART: f32 = 2.0;
        const N_SIGMA_BACK_SILENT_PART: f32 = 2.0;
        let n_pixel_size_behind = self.settings.n_pixel_size_behind as f32;

        (0..self.cloud.coords.len())
            .into_par_iter()
            .for_each(|vertex| {
                progress.add(1);
                let info = &self.cloud.attrs[vertex];
                if !info.is_real() {
                    return;
                }
                let origin = self.cloud.coords[vertex];
                for &camera in &info.cams {
                    let cam = &self.cameras.cameras[camera as usize];
                    let max_distance =
                        f64::from(n_pixel_size_behind * pixel_size(cam, origin, 1.0) as f32);
                    let mut max_jump = 0.0f32;
                    let mut max_silent = 0.0f32;
                    let mut mid_silent = 10_000_000.0f32;
                    let Some(camera_vertex) = self.camera_vertex(camera) else {
                        continue;
                    };
                    let centre = cam.center;
                    let vertex = vertex as Index;

                    // Towards the camera: the emptiness near the point and in front of it.
                    {
                        let mut marching =
                            RayMarching::new(self.tetrahedra, vertex, camera_vertex, false);
                        let mut geometry = Geometry::Vertex(vertex);
                        let mut intersect = origin;
                        let mut last_point = origin;
                        while (!matches!(geometry, Geometry::Vertex(_))
                            || (centre - intersect).norm() > 1.0e-3)
                            && (last_point - origin).norm()
                                <= f64::from(N_SIGMA_JUMP_PART + N_SIGMA_FRONT_SILENT_PART)
                                    * max_distance
                        {
                            last_point = intersect;
                            geometry = marching.advance();
                            intersect = marching.point();
                            if geometry == Geometry::None {
                                break;
                            }
                            if let (Geometry::Facet(_), Geometry::Facet(before)) =
                                (geometry, marching.previous_intersection())
                            {
                                let score = self.cells[before.cell as usize].emptiness.load();
                                if (last_point - origin).norm()
                                    > f64::from(N_SIGMA_FRONT_SILENT_PART) * max_distance
                                {
                                    max_jump = max_jump.max(score);
                                } else {
                                    max_silent = max_silent.max(score);
                                }
                            }
                        }
                    }

                    // Away from it: the first cell behind and the emptiness around.
                    let mut marching =
                        RayMarching::new(self.tetrahedra, vertex, camera_vertex, true);
                    let mut geometry = Geometry::Vertex(vertex);
                    let mut intersect = origin;
                    let mut last_point = origin;
                    let mut last_facet: Option<Facet> = None;
                    let mut first = true;
                    while (last_point - origin).norm()
                        <= f64::from(N_SIGMA_BACK_SILENT_PART) * max_distance
                    {
                        let previous = geometry;
                        last_point = intersect;
                        geometry = marching.advance();
                        intersect = marching.point();
                        if geometry == Geometry::None {
                            break;
                        }
                        match geometry {
                            Geometry::Facet(facet) => {
                                if let Geometry::Facet(before) = marching.previous_intersection() {
                                    let score = self.cells[before.cell as usize].emptiness.load();
                                    if first {
                                        mid_silent = score;
                                        first = false;
                                    }
                                    max_silent = max_silent.max(score);
                                }
                                last_facet = Some(facet);
                            }
                            _ => {
                                if first {
                                    // The first cell is the one that both the vertex and what
                                    // the ray met now belong to. Upstream reads a cell from a facet
                                    // that it has not set here; this takes the cell that was found.
                                    let from = cells_of(self.tetrahedra, previous);
                                    let to = cells_of(self.tetrahedra, geometry);
                                    for cell in from.iter().filter(|c| to.contains(c)) {
                                        mid_silent = self.cells[*cell as usize].emptiness.load();
                                    }
                                    first = false;
                                }
                            }
                        }
                    }

                    if let Some(facet) = last_facet
                        && mid_silent / max_jump < FORCE_T_EDGE_DELTA
                        && max_jump - mid_silent > MIN_JUMP_PART_RANGE
                        && max_silent < MAX_SILENT_PART_RANGE
                    {
                        self.cells[facet.cell as usize]
                            .on
                            .add(max_jump - mid_silent);
                    }
                }
            });

        for cell in &self.cells {
            let w = cell.t_weight.load().max(1.0) * cell.on.load();
            cell.t_weight
                .store(cell.t_weight.load().max(w.min(1_000_000.0)));
        }
    }

    /// Cuts the graph: `true` for each cell on the full side.
    pub fn binarize(self) -> Vec<bool> {
        const ALPHA_VIS: f32 = 1.0;
        const ALPHA_PHOTO: f32 = 5.0;
        let count = self.cells.len();
        let mut flow = MaxFlow::new(count);
        for (cell, info) in self.cells.iter().enumerate() {
            flow.add_node(cell, info.s_weight.load(), info.t_weight.load());
        }
        for cell in 0..count as Index {
            for k in 0..4 {
                let fu = Facet::new(cell, k);
                let fv = self.tetrahedra.mirror(fu);
                if fv.cell == NO_CELL || self.tetrahedra.is_invalid_or_infinite(fv.cell) {
                    continue;
                }
                let (mut a1, mut a2) = (0.0f32, 0.0f32);
                if !self.tetrahedra.is_infinite(fu.cell) && !self.tetrahedra.is_infinite(fv.cell) {
                    a1 = self.tetrahedra.face_weight(fu) as f32;
                    a2 = self.tetrahedra.face_weight(fv) as f32;
                }
                let w_fv_fu = self.cells[fu.cell as usize].face_votes[fu.local as usize].load()
                    * ALPHA_VIS
                    + a1 * ALPHA_PHOTO;
                let w_fu_fv = self.cells[fv.cell as usize].face_votes[fv.local as usize].load()
                    * ALPHA_VIS
                    + a2 * ALPHA_PHOTO;
                flow.add_edge(fu.cell as usize, fv.cell as usize, w_fu_fv, w_fv_fu);
            }
        }
        let total = self.cells.len();
        drop(self.cells);
        let flow_value = flow.compute();
        tracing::info!("Total flow: {flow_value}");
        let full: Vec<bool> = (0..total).map(|c| flow.is_sink_side(c)).collect();
        tracing::info!(
            "Cells: {}, full: {}",
            total,
            full.iter().filter(|&&f| f).count()
        );
        full
    }
}
