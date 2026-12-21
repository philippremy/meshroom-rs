//! Texture coordinates from the photos: upstream's `UVAtlas` and `generateUVsBasicMethod`.
//!
//! Each triangle starts as a chart of its own. Charts that share an edge and can all be seen
//! by some camera are merged. A chart is as large as the triangles are in the camera that sees
//! them largest, and charts are packed as rectangles into atlases.

use std::collections::BTreeMap;

use nalgebra::{Vector2, Vector3};
use rayon::prelude::*;

use crate::textured::TexturedMesh;
use crate::views::Views;
use crate::visibility::Visibility;

type Pixel = (i32, i32);

#[derive(Debug, Clone, Default)]
pub struct Chart {
    /// The camera the triangles are projected in, or -1 if none sees them.
    pub ref_camera: i32,
    pub cameras: Vec<u32>,
    pub triangles: Vec<u32>,
    pub source_lu: Pixel,
    pub source_rd: Pixel,
    pub target_lu: Pixel,
    pub downscale: f32,
    merged_with: i32,
}

impl Chart {
    fn source_width(&self) -> i32 {
        self.source_rd.0 - self.source_lu.0
    }

    fn source_height(&self) -> i32 {
        self.source_rd.1 - self.source_lu.1
    }

    fn target_width(&self) -> i32 {
        (self.source_width() as f32 * self.downscale) as i32
    }

    fn target_height(&self) -> i32 {
        (self.source_height() as f32 * self.downscale) as i32
    }
}

/// A free rectangle of an atlas, in a tree that splits it as charts are put in.
struct Rect {
    lu: Pixel,
    rd: Pixel,
    taken: bool,
    children: [Option<usize>; 2],
}

struct Packer {
    rects: Vec<Rect>,
}

impl Packer {
    fn new(side: i32) -> Self {
        Self {
            rects: vec![Rect {
                lu: (0, 0),
                rd: (side - 1, side - 1),
                taken: false,
                children: [None, None],
            }],
        }
    }

    fn add(&mut self, lu: Pixel, rd: Pixel) -> usize {
        self.rects.push(Rect {
            lu,
            rd,
            taken: false,
            children: [None, None],
        });
        self.rects.len() - 1
    }

    /// Puts a chart of this size and `gutter` pixels around it in the first place it fits:
    /// the rectangle's left-up corner.
    fn insert(&mut self, at: usize, size: (i32, i32), gutter: i32) -> Option<Pixel> {
        if self.rects[at].children.iter().any(Option::is_some) {
            for child in self.rects[at].children {
                if let Some(child) = child
                    && let Some(found) = self.insert(child, size, gutter)
                {
                    return Some(found);
                }
            }
            return None;
        }
        let (width, height) = (size.0 + gutter * 2, size.1 + gutter * 2);
        let Rect { lu, rd, taken, .. } = self.rects[at];
        let (free_w, free_h) = (rd.0 - lu.0, rd.1 - lu.1);
        if taken || width > free_w || height > free_h {
            return None;
        }
        let mut children = [None, None];
        if width >= height {
            if width < free_w {
                children[0] = Some(self.add((lu.0 + width, lu.1), (rd.0, lu.1 + height)));
            }
            if height < free_h {
                children[1] = Some(self.add((lu.0, lu.1 + height), rd));
            }
        } else {
            if height < free_h {
                children[0] = Some(self.add((lu.0, lu.1 + height), (lu.0 + width, rd.1)));
            }
            if width < free_w {
                children[1] = Some(self.add((lu.0 + width, lu.1), rd));
            }
        }
        self.rects[at].children = children;
        self.rects[at].taken = true;
        Some(lu)
    }
}

pub struct UvAtlas {
    pub atlases: Vec<Vec<Chart>>,
    pub texture_side: i32,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Unable to add any chart to this atlas")]
    Unpackable,
    #[error("no triangle can be textured: there are no charts")]
    NoCharts,
}

impl UvAtlas {
    pub fn new(
        mesh: &TexturedMesh,
        views: &Views,
        visibility: &Visibility,
        texture_side: u32,
        gutter: u32,
    ) -> Result<Self, Error> {
        let (side, gutter) = (texture_side as i32, gutter as i32);
        let corners = |t: usize| mesh.mesh.triangles[t].map(|i| mesh.mesh.points[i as usize]);

        tracing::info!("Creating texture charts.");
        // One chart per triangle, with the cameras that see it best.
        let mut charts: Vec<Chart> = (0..mesh.mesh.triangles.len())
            .into_par_iter()
            .map(|t| {
                let mut seen: Vec<u32> = mesh.mesh.triangles[t]
                    .iter()
                    .flat_map(|&p| visibility[p as usize].iter().copied())
                    .collect();
                seen.sort_unstable();
                seen.dedup();
                let mut scored: Vec<(f32, u32)> = seen
                    .into_iter()
                    .filter_map(|camera| {
                        let projection = views.project(camera as usize, corners(t));
                        (views.corners_in_image(camera as usize, &projection, 10) == 3)
                            .then(|| (projection.area() as f32, camera))
                    })
                    .collect();
                // Best first; of equal ones the highest camera.
                scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
                let mut cameras = Vec::new();
                for (i, &(area, camera)) in scored.iter().enumerate() {
                    // Not those that see it at less than half the resolution of the best.
                    if i > 0 && f64::from(area) < 0.5 * f64::from(scored[0].0) {
                        break;
                    }
                    cameras.push(camera);
                }
                cameras.sort_unstable();
                Chart {
                    ref_camera: -1,
                    cameras,
                    triangles: vec![t as u32],
                    downscale: 1.0,
                    merged_with: -1,
                    ..Chart::default()
                }
            })
            .collect();

        tracing::info!("Packing texture charts ({} charts).", charts.len());
        merge(&mut charts, &mesh.mesh.triangles);
        charts.retain(|c| c.merged_with < 0);

        tracing::info!("Finalize packed charts ({} charts).", charts.len());
        let largest = side - 1 - gutter * 2;
        charts.par_iter_mut().for_each(|chart| {
            if chart.cameras.is_empty() {
                return;
            }
            chart.triangles.sort_unstable();
            chart.triangles.dedup();
            chart.source_lu = (0, 0);
            chart.source_rd = (0, 0);
            for &camera in &chart.cameras {
                let mut lu = (i32::MAX, i32::MAX);
                let mut rd = (i32::MIN, i32::MIN);
                for &t in &chart.triangles {
                    let p = views.project(camera as usize, corners(t as usize));
                    lu = (lu.0.min(p.lu.0), lu.1.min(p.lu.1));
                    rd = (rd.0.max(p.rd.0), rd.1.max(p.rd.1));
                }
                let size = |lu: Pixel, rd: Pixel| {
                    let (x, y) = (rd.0.wrapping_sub(lu.0), rd.1.wrapping_sub(lu.1));
                    x.wrapping_mul(x).wrapping_add(y.wrapping_mul(y))
                };
                if size(lu, rd) > size(chart.source_lu, chart.source_rd) {
                    chart.ref_camera = camera as i32;
                    chart.source_lu = lu;
                    chart.source_rd = rd;
                }
            }
            let larger = chart.source_width().max(chart.source_height());
            if larger > largest {
                chart.downscale = largest as f32 / larger as f32;
                tracing::warn!(
                    "Downscaling chart (by {}) to fit in texture. Set higher texture size for \
                     better results.",
                    chart.downscale
                );
            }
        });

        tracing::info!("Creating texture atlases.");
        if charts.is_empty() {
            return Err(Error::NoCharts);
        }
        // Largest first.
        charts.sort_by(|a, b| {
            b.target_width()
                .cmp(&a.target_width())
                .then(b.target_height().cmp(&a.target_height()))
        });
        let mut atlases = Vec::new();
        let (mut forward, mut backward) = (0usize, charts.len() - 1);
        while forward <= backward {
            tracing::info!("\t- texture atlas {}", atlases.len() + 1);
            let mut packer = Packer::new(side);
            let mut atlas: Vec<Chart> = Vec::new();
            let mut insert = |index: usize, charts: &mut Vec<Chart>| {
                let chart = &mut charts[index];
                let size = (chart.target_width(), chart.target_height());
                let Some(lu) = packer.insert(0, size, gutter) else {
                    return false;
                };
                chart.target_lu = (lu.0 + gutter, lu.1 + gutter);
                atlas.push(chart.clone());
                true
            };
            // As many as fit from the largest, then the smallest into what is left.
            while forward <= backward && insert(forward, &mut charts) {
                forward += 1;
            }
            while backward > forward && insert(backward, &mut charts) {
                backward -= 1;
            }
            if atlas.is_empty() {
                return Err(Error::Unpackable);
            }
            tracing::info!("Filled with {} charts.", atlas.len());
            atlases.push(atlas);
        }
        Ok(Self {
            atlases,
            texture_side: side,
        })
    }
}

/// Merges charts across the edges that two triangles share, if a camera sees both.
fn merge(charts: &mut [Chart], triangles: &[[u32; 3]]) {
    // The edges, each with the triangles on it.
    let mut all: Vec<((u32, u32), u32)> = Vec::with_capacity(triangles.len() * 3);
    for (t, &[a, b, c]) in triangles.iter().enumerate() {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            all.push(((p.min(q), p.max(q)), t as u32));
        }
    }
    all.sort();
    // The pairs of triangles on an edge. An edge with more than two triangles gives the pairs
    // of neighbours in their order, as upstream does.
    let mut edges: Vec<[u32; 2]> = Vec::new();
    for pair in all.windows(2) {
        if pair[0].0 == pair[1].0 {
            let mut both = [pair[0].1, pair[1].1];
            both.sort_unstable();
            edges.push(both);
        }
    }

    fn find(charts: &mut [Chart], id: usize) -> usize {
        let parent = charts[id].merged_with;
        if parent >= 0 {
            let root = find(charts, parent as usize);
            charts[id].merged_with = root as i32;
            root
        } else {
            id
        }
    }
    for [t0, t1] in edges {
        let a = find(charts, t0 as usize);
        let b = find(charts, t1 as usize);
        if a == b {
            continue;
        }
        let common: Vec<u32> = charts[a]
            .cameras
            .iter()
            .copied()
            .filter(|c| charts[b].cameras.binary_search(c).is_ok())
            .collect();
        // At least one camera in common.
        if common.is_empty() {
            continue;
        }
        if charts[a].triangles.len() > charts[b].triangles.len() {
            charts[a].cameras = common;
            let moved = std::mem::take(&mut charts[b].triangles);
            charts[a].triangles.extend(moved);
            charts[b].merged_with = a as i32;
        } else {
            charts[b].cameras = common;
            let moved = std::mem::take(&mut charts[a].triangles);
            charts[b].triangles.extend(moved);
            charts[a].merged_with = b as i32;
        }
    }
}

/// Gives the triangles of the charts texture coordinates, which are the positions in the best
/// camera's image, moved and scaled into the atlas. Triangles of no chart get no atlas.
pub fn unwrap_basic(mesh: &mut TexturedMesh, atlas: &UvAtlas, views: &Views, use_udim: bool) {
    let side = f64::from(atlas.texture_side);
    mesh.uvs.clear();
    mesh.triangle_uvs = vec![[0; 3]; mesh.mesh.triangles.len()];
    // Triangles of no chart stay in the first atlas, with the first texture coordinate at all
    // their corners, as upstream keeps them when it subdivides.
    mesh.triangle_atlas = vec![0; mesh.mesh.triangles.len()];
    mesh.atlas_count = atlas.atlases.len();
    for (atlas_id, charts) in atlas.atlases.iter().enumerate() {
        for chart in charts {
            if chart.ref_camera < 0 {
                tracing::debug!(
                    "chart without reference camera: {} triangles, cameras {:?}, source {:?} {:?}",
                    chart.triangles.len(),
                    chart.cameras,
                    chart.source_lu,
                    chart.source_rd
                );
                continue;
            }
            let camera = chart.ref_camera as usize;
            let source = Vector2::new(f64::from(chart.source_lu.0), f64::from(chart.source_lu.1));
            let target = Vector2::new(f64::from(chart.target_lu.0), f64::from(chart.target_lu.1));
            let mut cache: BTreeMap<u32, u32> = BTreeMap::new();
            for &t in &chart.triangles {
                let t = t as usize;
                mesh.triangle_atlas[t] = atlas_id as i32;
                for k in 0..3 {
                    let point = mesh.mesh.triangles[t][k];
                    let index = *cache.entry(point).or_insert_with(|| {
                        let p: Vector3<f64> = mesh.mesh.points[point as usize];
                        let pixel = views.pixel(camera, p);
                        let mut uv = Vector2::zeros();
                        if views.in_image(camera, Views::nearest_pixel(pixel), 2) {
                            let offset = (pixel - source) * f64::from(chart.downscale);
                            uv = (target + offset) / side;
                            uv.y = 1.0 - uv.y;
                            if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 {
                                tracing::warn!("Discarding invalid UV: {}, {}", uv.x, uv.y);
                                uv = Vector2::zeros();
                            }
                            if use_udim {
                                uv.x += (atlas_id % 10) as f64;
                                uv.y += (atlas_id / 10) as f64;
                            }
                        }
                        mesh.uvs.push(uv);
                        (mesh.uvs.len() - 1) as u32
                    });
                    mesh.triangle_uvs[t][k] = index;
                }
            }
        }
    }
}
