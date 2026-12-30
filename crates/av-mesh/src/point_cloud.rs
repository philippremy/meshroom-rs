//! The points the tetrahedralisation is made from: upstream's `fuseCut::PointCloud`.
//!
//! They come from the filtered depth maps (one point per few pixels, thinned where two points
//! are closer than the pixel's size), from the landmarks of the scene, from the camera centres,
//! and as helper points around: on a grid, and beyond the faces of the box.

use std::path::{Path, PathBuf};

use av_image::{Map, read_exr_map, read_png_gray};
use av_sfmdata::SfmData;
use av_system::progress::Progress;
use kiddo::{ImmutableKdTree, SquaredEuclidean};
use nalgebra::{Vector2, Vector3};
use rayon::prelude::*;

use crate::cameras::{Camera, Cameras};
use crate::filter::pixel_size;
use crate::geometry::angle_between_vectors;
use crate::hexahedron::{self, Hexahedron};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Image(#[from] av_image::Error),
    #[error("wrong nmod map dimensions: {0}")]
    NmodSize(PathBuf),
    #[error("depth map fusion gives an empty result")]
    Empty,
    #[error("cannot build the nearest neighbour index of the points: {0}")]
    Tree(String),
}

/// Upstream's `PointCloudFuseParams`.
#[derive(Debug, Clone)]
pub struct FuseParams {
    /// Most points loaded from the depth maps.
    pub max_input_points: i32,
    /// Most points left after the fusion.
    pub max_points: i32,
    /// The least step between the depths taken from a map.
    pub min_step: i32,
    /// Fewest views that see a point.
    pub min_vis: i32,
    pub sim_factor: f32,
    pub angle_factor: f32,
    pub pix_size_margin_init_coef: f64,
    pub pix_size_margin_final_coef: f64,
    pub vote_margin_factor: f32,
    pub contribute_margin_factor: f32,
    pub sim_gaussian_size_init: f32,
    pub sim_gaussian_size: f32,
    pub min_angle_threshold: f64,
    pub refine_fuse: bool,
    pub mask_helper_points_weight: f32,
    pub mask_border_size: i32,
}

impl Default for FuseParams {
    fn default() -> Self {
        Self {
            max_input_points: 50_000_000,
            max_points: 5_000_000,
            min_step: 2,
            min_vis: 2,
            sim_factor: 15.0,
            angle_factor: 15.0,
            pix_size_margin_init_coef: 2.0,
            pix_size_margin_final_coef: 1.0,
            vote_margin_factor: 4.0,
            contribute_margin_factor: 2.0,
            sim_gaussian_size_init: 10.0,
            sim_gaussian_size: 10.0,
            min_angle_threshold: 0.1,
            refine_fuse: true,
            mask_helper_points_weight: 0.0,
            mask_border_size: 1,
        }
    }
}

/// What upstream reads from the user parameters of the large scale and the graph cut.
#[derive(Debug, Clone)]
pub struct CloudSettings {
    pub helper_points_grid_size: i32,
    pub densify_front: i32,
    pub densify_back: i32,
    pub densify_scale: f64,
    /// Replaces the size of a pixel at the landmarks of the scene, if the views are no images.
    pub force_pixel_size: Option<f32>,
    /// `None` seeds the helper points' noise from the clock.
    pub seed: Option<u32>,
}

impl Default for CloudSettings {
    fn default() -> Self {
        Self {
            helper_points_grid_size: 10,
            densify_front: 0,
            densify_back: 0,
            densify_scale: 1.0,
            force_pixel_size: None,
            seed: None,
        }
    }
}

/// What is known about a vertex.
#[derive(Debug, Clone, Default)]
pub struct VertexInfo {
    pub pix_size: f32,
    /// How many views contributed to its position.
    pub nrc: i32,
    /// The views that see it, each once.
    pub cams: Vec<u32>,
}

impl VertexInfo {
    /// A point without a view: a helper point or a camera centre.
    pub fn is_virtual(&self) -> bool {
        self.cams.is_empty()
    }

    pub fn is_real(&self) -> bool {
        !self.cams.is_empty()
    }
}

/// The nearest neighbour index of points.
struct PointTree {
    tree: Option<ImmutableKdTree<f64, 3>>,
}

impl PointTree {
    fn new(points: &[Vector3<f64>]) -> Result<Self, Error> {
        if points.is_empty() {
            return Ok(Self { tree: None });
        }
        let array: Vec<[f64; 3]> = points.iter().map(|p| [p.x, p.y, p.z]).collect();
        let tree =
            ImmutableKdTree::new_from_slice(&array).map_err(|e| Error::Tree(e.to_string()))?;
        Ok(Self { tree: Some(tree) })
    }

    /// The nearest point and its squared distance.
    fn nearest(&self, p: &Vector3<f64>) -> Option<(usize, f64)> {
        let tree = self.tree.as_ref()?;
        let found = tree
            .query(&[p.x, p.y, p.z])
            .nearest_one::<SquaredEuclidean<f64>>()
            .execute();
        Some((found.item as usize, found.distance))
    }

    /// Whether some point within a squared radius makes `stop` true.
    fn any_within(
        &self,
        p: &Vector3<f64>,
        radius: f64,
        mut stop: impl FnMut(usize) -> bool,
    ) -> bool {
        let Some(tree) = &self.tree else {
            return false;
        };
        tree.query(&[p.x, p.y, p.z])
            .within::<SquaredEuclidean<f64>>(radius)
            .unsorted()
            .execute()
            .iter()
            .any(|found| found.distance < radius && stop(found.item as usize))
    }
}

pub struct PointCloud {
    pub coords: Vec<Vector3<f64>>,
    pub attrs: Vec<VertexInfo>,
    /// The vertex of each camera's centre.
    pub camera_vertices: Vec<Option<u32>>,
}

/// The maps of a folder of filtered depth maps.
pub struct MapFolder<'a> {
    pub folder: &'a Path,
}

impl MapFolder<'_> {
    fn path(&self, view: u32, name: &str) -> PathBuf {
        self.folder.join(format!("{view}_{name}"))
    }
}

/// Upstream's helper points use `std::mt19937`, which a depth-map-independent noise does not
/// need to equal: this is a small generator of numbers in [-1, 1).
struct Noise(u64);

impl Noise {
    fn new(seed: Option<u32>) -> Self {
        let seed = seed.map_or_else(
            || {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(1, |d| d.as_nanos() as u64)
            },
            u64::from,
        );
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40;
        (bits as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

/// Drops the points a nearby point of a better score makes redundant: `pix_size` of a dropped
/// point is set to -1. Upstream does this in parallel on the arrays it is changing, so what it
/// finds depends on the order of its threads: a dropped point, whose size reads -1, no longer
/// beats the points that are looked at after it. Here the points go in order, which is that
/// with one thread. Upstream also keeps the points that were dropped before in the index and
/// leaves them where they were, at the origin; the points that are invalid are not in it here.
fn filter_by_pix_size(
    coords: &[Vector3<f64>],
    pix_size: &mut [f64],
    margin: f64,
    sim_score: &[f32],
) -> Result<(), Error> {
    // Only points that are valid now; each is found again by its index.
    let valid: Vec<usize> = (0..coords.len()).filter(|&i| pix_size[i] != -1.0).collect();
    let points: Vec<Vector3<f64>> = valid.iter().map(|&i| coords[i]).collect();
    let tree = PointTree::new(&points)?;
    for &i in &valid {
        let score = margin * f64::from(sim_score[i]) * pix_size[i] * pix_size[i];
        if score < f64::EPSILON {
            pix_size[i] = -1.0;
            continue;
        }
        let own = f64::from(sim_score[i]) * pix_size[i] * pix_size[i];
        let found = tree.any_within(&coords[i], score, |other| {
            let other = valid[other];
            f64::from(sim_score[other]) * pix_size[other] * pix_size[other] < own
        });
        if found {
            pix_size[i] = -1.0;
        }
    }
    Ok(())
}

/// Removes the points whose pixel size is -1 from the arrays.
fn remove_invalid(
    coords: &mut Vec<Vector3<f64>>,
    pix_size: &mut Vec<f64>,
    sim_score: &mut Vec<f32>,
    attrs: Option<&mut Vec<VertexInfo>>,
) {
    let keep: Vec<bool> = pix_size.iter().map(|&p| p != -1.0).collect();
    let retain = |keep: &[bool], i: &mut usize| {
        let k = keep[*i];
        *i += 1;
        k
    };
    let mut i = 0;
    coords.retain(|_| retain(&keep, &mut i));
    let mut i = 0;
    pix_size.retain(|_| retain(&keep, &mut i));
    let mut i = 0;
    sim_score.retain(|_| retain(&keep, &mut i));
    if let Some(attrs) = attrs {
        let mut i = 0;
        attrs.retain(|_| retain(&keep, &mut i));
    }
}

/// The least size of a pixel at a point over some of the cameras.
fn min_pixel_size(cameras: &Cameras, point: &Vector3<f64>, cams: &[u32]) -> f64 {
    if cams.is_empty() {
        return 0.0;
    }
    cams.iter().fold(1_000_000_000.0, |least, &c| {
        let size = pixel_size(&cameras.cameras[c as usize], *point, 1.0);
        if least > size { size } else { least }
    })
}

/// A depth map's similarity map blurred, or, without one, a map of -1.
fn similarity(folder: &MapFolder, view: u32, (width, height): (usize, usize), size: f32) -> Map {
    match read_exr_map(&folder.path(view, "simMap.exr")) {
        Ok(map) => map.gaussian(size),
        Err(_) => {
            tracing::warn!("Cannot find similarity map file.");
            Map {
                width,
                height,
                values: vec![-1.0; width * height],
            }
        }
    }
}

/// Gives each depth of the maps the vertex nearest to its point, if it is near enough, as one
/// of its views, and moves each vertex to the mean of the points that are nearer still.
///
/// Upstream changes the positions of the vertices while it reads the depth maps, in the order
/// that its threads get to them, and measures each depth's distance to where the vertex has got
/// to by then. Which depths contribute then depends on the order, and so does the result. Here
/// the distances are to where the vertices were when the pass began, and the result is the
/// mean of the same points however the work is shared.
#[allow(clippy::too_many_arguments)]
fn create_vertices_with_visibilities(
    cameras: &Cameras,
    folder: &MapFolder,
    cams: &[usize],
    coords: &mut [Vector3<f64>],
    pix_size: &[f64],
    sim_score: &[f32],
    attrs: &mut [VertexInfo],
    params: &FuseParams,
    progress: &Progress,
) -> Result<(), Error> {
    progress.start().set_total(cams.len() as u64);
    let tree = PointTree::new(coords)?;
    tracing::info!("KdTree created.");

    let mut sums = vec![Vector3::<f64>::zeros(); coords.len()];
    let mut counts = vec![0i32; coords.len()];
    for (k, &c) in cams.iter().enumerate() {
        progress.set(k as u64);
        let camera = &cameras.cameras[c];
        let depth = match read_exr_map(&folder.path(camera.view, "depthMap.exr")) {
            Ok(map) if !map.values.is_empty() => map,
            Ok(_) | Err(_) => {
                tracing::warn!("Empty depth map (cam id: {c})");
                continue;
            }
        };

        // For each depth: the vertex it votes for, and whether it contributes to its position.
        let votes: Vec<Vec<(u32, bool, Vector3<f64>)>> = (0..depth.height)
            .into_par_iter()
            .map(|y| {
                let mut row = Vec::new();
                for x in 0..depth.width {
                    let d = depth.values[y * depth.width + x];
                    if d <= 0.0 {
                        continue;
                    }
                    let p = back_project(camera, x as f32, y as f32, f64::from(d));
                    let size = pixel_size(camera, p, 1.0);
                    let Some((nearest, dist)) = tree.nearest(&p) else {
                        continue;
                    };
                    let score_i = (f64::from(sim_score[nearest]) * size * size) as f32;
                    let score_v = (f64::from(sim_score[nearest])
                        * pix_size[nearest]
                        * pix_size[nearest]) as f32;
                    if dist < f64::from(params.vote_margin_factor * score_i.max(score_v)) {
                        let contributes =
                            dist < f64::from(params.contribute_margin_factor * score_v);
                        row.push((nearest as u32, contributes, p));
                    }
                }
                row
            })
            .collect();

        for (vertex, contributes, p) in votes.into_iter().flatten() {
            let vertex = vertex as usize;
            let info = &mut attrs[vertex];
            if !info.cams.contains(&(c as u32)) {
                info.cams.push(c as u32);
            }
            if contributes {
                sums[vertex] += p;
                counts[vertex] += 1;
            }
        }
    }
    for (vertex, &count) in counts.iter().enumerate() {
        if count > 0 {
            let n = f64::from(attrs[vertex].nrc);
            coords[vertex] = (coords[vertex] * n + sums[vertex]) / (n + f64::from(count));
            attrs[vertex].nrc += count;
        }
    }

    // The size of a pixel at each vertex.
    let sizes: Vec<f32> = (0..coords.len())
        .into_par_iter()
        .map(|i| min_pixel_size(cameras, &coords[i], &attrs[i].cams) as f32)
        .collect();
    for (info, size) in attrs.iter_mut().zip(sizes) {
        info.pix_size = size;
    }
    tracing::info!("Visibilities created.");
    Ok(())
}

/// The point at a depth along the ray of a pixel (whose coordinates upstream passes as floats).
fn back_project(camera: &Camera, x: f32, y: f32, depth: f64) -> Vector3<f64> {
    camera.center
        + camera
            .ray(Vector2::new(f64::from(x), f64::from(y)))
            .normalize()
            * depth
}

impl PointCloud {
    pub fn new(cameras: usize) -> Self {
        Self {
            coords: Vec::new(),
            attrs: Vec::new(),
            camera_vertices: vec![None; cameras],
        }
    }

    /// Upstream's `createDensePointCloud`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_dense(
        &mut self,
        cameras: &Cameras,
        sfm: &SfmData,
        folder: Option<&Path>,
        hexahedron: &Hexahedron,
        cams: &[usize],
        landmarks: bool,
        fuse: Option<&FuseParams>,
        settings: &CloudSettings,
        progress: &Progress,
    ) -> Result<(), Error> {
        tracing::info!("Creating dense point cloud.");
        let h = hexahedron;
        let min_dist = if settings.helper_points_grid_size > 0 {
            ((h[0] - h[1]).norm() + (h[0] - h[3]).norm() + (h[0] - h[4]).norm())
                / (3.0 * f64::from(settings.helper_points_grid_size))
        } else {
            0.00001
        } as f32;

        if let (Some(params), Some(folder)) = (fuse, folder) {
            self.fuse_from_depth_maps(cameras, folder, cams, Some(h), params, progress)?;
        }
        if landmarks {
            self.add_points_from_sfm(cameras, sfm, h, settings.force_pixel_size);
        }
        self.add_points_from_camera_centres(cameras, cams);
        self.densify_with_helper_points(cameras, settings);

        let outer = hexahedron::inflate(h, 1.3);
        let mut noise = Noise::new(settings.seed);
        self.add_grid_helper_points(
            settings.helper_points_grid_size,
            &outer,
            min_dist,
            &mut noise,
        )?;
        self.add_points_to_prevent_singularities(&outer);
        if let (Some(params), Some(folder)) = (fuse, folder) {
            self.add_mask_helper_points(cameras, folder, &outer, cams, params)?;
        }
        tracing::warn!("Final dense point cloud: {} points.", self.coords.len());
        Ok(())
    }

    /// The views that see each point.
    pub fn points_cams(&self) -> Vec<Vec<u32>> {
        self.attrs.iter().map(|a| a.cams.clone()).collect()
    }

    fn fuse_from_depth_maps(
        &mut self,
        cameras: &Cameras,
        folder: &Path,
        cams: &[usize],
        hexahedron: Option<&Hexahedron>,
        params: &FuseParams,
        progress: &Progress,
    ) -> Result<(), Error> {
        let [reading, seeing, filtering, refining] = progress.steps([
            ("Read the depth maps", 4.0),
            ("Find the views that see each point", 1.0),
            ("Filter the points", 0.5),
            (
                "Move the points",
                if params.refine_fuse { 1.0 } else { 0.0 },
            ),
        ]);
        reading.start().set_total(cams.len() as u64);
        tracing::info!("fuseFromDepthMaps, maxVertices: {}", params.max_points);
        let folder = MapFolder { folder };

        // Which of the pixels are looked at: those of a grid, as wide as the number of input
        // points asks.
        let original = |camera: &Camera| (i64::from(camera.width), i64::from(camera.height));
        let pixels: i64 = cameras
            .cameras
            .iter()
            .map(|c| {
                let (w, h) = original(c);
                w * h
            })
            .sum();
        tracing::info!("Number of pixels from all input images: {pixels}");
        let mut step = (pixels as f64 / f64::from(params.max_input_points))
            .sqrt()
            .floor() as i32;
        step = step.max(params.min_step);
        let step_size = step.max(1) as usize;
        let mut coords: Vec<Vector3<f64>> = Vec::new();
        let mut pix_size: Vec<f64> = Vec::new();
        let mut sim_score: Vec<f32> = Vec::new();
        tracing::info!("simFactor: {}", params.sim_factor);
        tracing::info!("step: {step} (minStep: {})", params.min_step);
        tracing::info!("minVis: {}", params.min_vis);

        tracing::info!("Load depth maps and add points.");
        for (k, &c) in cams.iter().enumerate() {
            reading.set(k as u64);
            let camera = &cameras.cameras[c];
            let depth = match read_exr_map(&folder.path(camera.view, "depthMap.exr")) {
                Ok(map) if !map.values.is_empty() => map,
                _ => {
                    tracing::warn!("Empty depth map (cam id: {c})");
                    continue;
                }
            };
            let (width, height) = (depth.width, depth.height);
            let sim = similarity(
                &folder,
                camera.view,
                (width, height),
                params.sim_gaussian_size_init,
            );
            let nmod_path = folder.path(camera.view, "nmodMap.png");
            let nmod: Vec<u8> = if nmod_path.exists() {
                let map = read_png_gray(&nmod_path)?;
                if (map.width, map.height) != (width, height) {
                    return Err(Error::NmodSize(nmod_path));
                }
                map.values
            } else {
                tracing::warn!("nModMap file can't be found: {}", nmod_path.display());
                vec![1; width * height]
            };

            // One point for each block of `step` by `step` pixels, where the pixels around it
            // have depths. Upstream keeps room for every block; only those with a point are
            // kept here, in the same order.
            let sx_max = width.div_ceil(step_size);
            let sy_max = height.div_ceil(step_size);
            let found: Vec<Vec<(Vector3<f64>, f32, f64)>> = (0..sy_max)
                .into_par_iter()
                .map(|sy| {
                    let mut row = Vec::new();
                    for sx in 0..sx_max {
                        let mut best_depth = f32::MAX;
                        let mut best_score = 0.0f32;
                        let mut best_sim = 0.0f32;
                        let (mut best_x, mut best_y) = (0usize, 0usize);
                        for y in sy * step_size..((sy + 1) * step_size).min(height) {
                            for x in sx * step_size..((sx + 1) * step_size).min(width) {
                                let d = depth.values[y * width + x];
                                if d <= 0.0 {
                                    continue;
                                }
                                // Upstream's window ends before its last row and column, so it
                                // spans the pixel and the one before it.
                                let mut modals = 0i32;
                                let y0 = y.saturating_sub(1);
                                let x0 = x.saturating_sub(1);
                                let y1 = (y + 1).min(height - 1);
                                let x1 = (x + 1).min(width - 1);
                                for ly in y0..y1 {
                                    for lx in x0..x1 {
                                        if depth.values[ly * width + lx] > 0.0 {
                                            modals += 10 + i32::from(nmod[ly * width + lx]);
                                        }
                                    }
                                }
                                let mut s = sim.values[y * width + x];
                                if s < 0.0 {
                                    s = 0.0;
                                }
                                let score_sim = 1.0 + s * params.sim_factor;
                                let score = modals as f32 + 1.0 / score_sim;
                                if score > best_score {
                                    best_depth = d;
                                    best_score = score;
                                    best_sim = score_sim;
                                    best_x = x;
                                    best_y = y;
                                }
                            }
                        }
                        if best_score < 3.0 * 13.0 {
                            continue;
                        }
                        let p = back_project(
                            camera,
                            best_x as f32,
                            best_y as f32,
                            f64::from(best_depth),
                        );
                        if hexahedron.is_none_or(|h| hexahedron::contains(h, &p)) {
                            row.push((p, best_sim, pixel_size(camera, p, 1.0)));
                        }
                    }
                    row
                })
                .collect();
            for (p, sim_score_value, size) in found.into_iter().flatten() {
                coords.push(p);
                sim_score.push(sim_score_value);
                pix_size.push(size);
            }
        }

        tracing::info!("Filter initial 3D points by pixel size to remove duplicates.");
        filter_by_pix_size(
            &coords,
            &mut pix_size,
            params.pix_size_margin_init_coef,
            &sim_score,
        )?;
        remove_invalid(&mut coords, &mut pix_size, &mut sim_score, None);
        tracing::info!("3D points loaded and filtered to {} points.", coords.len());

        reading.finish();
        tracing::info!("Init visibilities to compute angle scores");
        let mut attrs = vec![VertexInfo::default(); coords.len()];
        create_vertices_with_visibilities(
            cameras,
            &folder,
            cams,
            &mut coords,
            &pix_size,
            &sim_score,
            &mut attrs,
            params,
            &seeing,
        )?;
        seeing.finish();
        filtering.start();

        tracing::info!("Compute max angle per point");
        tracing::info!("angleFactor: {}", params.angle_factor);
        // The widest angle between two views that see a point; points seen under too small an
        // angle or by too few views are dropped, the others' score gains from the angle.
        let outcomes: Vec<(f64, bool, bool)> = (0..coords.len())
            .into_par_iter()
            .map(|i| {
                if pix_size[i] == -1.0 {
                    return (0.0, false, false);
                }
                let seen = &attrs[i].cams;
                let mut widest = 0.0f64;
                for &a in seen {
                    for &b in seen {
                        if a == b {
                            continue;
                        }
                        let angle = angle_between_vectors(
                            &(cameras.cameras[a as usize].center - coords[i]),
                            &(cameras.cameras[b as usize].center - coords[i]),
                        );
                        widest = widest.max(angle);
                    }
                }
                (
                    widest,
                    widest < params.min_angle_threshold,
                    (seen.len() as i32) < params.min_vis,
                )
            })
            .collect();
        let (mut min_angle_count, mut min_vis_count) = (0, 0);
        for (i, &(widest, too_narrow, too_few)) in outcomes.iter().enumerate() {
            if pix_size[i] == -1.0 {
                continue;
            }
            if too_narrow {
                pix_size[i] = -1.0;
                min_angle_count += 1;
                continue;
            }
            if too_few {
                pix_size[i] = -1.0;
                min_vis_count += 1;
                continue;
            }
            let angle_score = 1.0 + f64::from(params.angle_factor) / widest;
            sim_score[i] = (f64::from(sim_score[i]) * angle_score) as f32;
        }
        tracing::info!(
            "{min_angle_count} filtered points due to low angle of observations (minAngleThreshold={}). ",
            params.min_angle_threshold
        );
        tracing::info!(
            "{min_vis_count} filtered points due to low number of observations (minVis={}). ",
            params.min_vis
        );
        remove_invalid(&mut coords, &mut pix_size, &mut sim_score, Some(&mut attrs));

        tracing::info!("Filter by angle score and sim score");
        let mut margin = params.pix_size_margin_final_coef;
        for iteration in 0..20 {
            tracing::info!("Filter index: {iteration}, pixSizeMarginFinalCoef: {margin}");
            filter_by_pix_size(&coords, &mut pix_size, margin, &sim_score)?;
            remove_invalid(&mut coords, &mut pix_size, &mut sim_score, Some(&mut attrs));
            if (coords.len() as i64) < i64::from(params.max_points) {
                tracing::info!("The number of points is below the max number of vertices.");
                break;
            }
            margin *= 1.5;
            tracing::info!(
                "Increase pixel size margin coef to {margin}, nb points: {}, maxVertices: {}",
                coords.len(),
                params.max_points
            );
        }
        tracing::info!(
            "3D points loaded and filtered to {} points (maxVertices is {}).",
            coords.len(),
            params.max_points
        );

        filtering.finish();
        if params.refine_fuse {
            tracing::info!("Create final visibilities");
            create_vertices_with_visibilities(
                cameras,
                &folder,
                cams,
                &mut coords,
                &pix_size,
                &sim_score,
                &mut attrs,
                params,
                &refining,
            )?;
        }
        refining.finish();
        if coords.is_empty() {
            return Err(Error::Empty);
        }
        tracing::warn!("fuseFromDepthMaps done: {} points created.", coords.len());

        self.coords.append(&mut coords);
        self.attrs.append(&mut attrs);
        Ok(())
    }

    fn add_points_from_sfm(
        &mut self,
        cameras: &Cameras,
        sfm: &SfmData,
        hexahedron: &Hexahedron,
        pixel_size: Option<f32>,
    ) {
        let before = self.coords.len();
        for landmark in sfm.landmarks.values() {
            let p = landmark.position;
            if !hexahedron::contains(hexahedron, &p) {
                continue;
            }
            let cams: Vec<u32> = landmark
                .observations
                .keys()
                .filter_map(|&view| cameras.of_view(view))
                .map(|c| c as u32)
                .collect();
            let info = VertexInfo {
                nrc: landmark.observations.len() as i32,
                pix_size: pixel_size.unwrap_or_else(|| min_pixel_size(cameras, &p, &cams) as f32),
                cams,
            };
            self.coords.push(p);
            self.attrs.push(info);
        }
        tracing::warn!("Add {} new points for the SfM.", self.coords.len() - before);
    }

    fn add_points_from_camera_centres(&mut self, cameras: &Cameras, cams: &[usize]) {
        for &c in cams {
            self.camera_vertices[c] = Some(self.coords.len() as u32);
            self.coords.push(cameras.cameras[c].center);
            self.attrs.push(VertexInfo::default());
        }
        tracing::warn!(
            "Add {} new points for the {} cameras centers.",
            cams.len(),
            cams.len()
        );
    }

    /// Points in front of and behind each point, along the mean direction to its cameras.
    fn densify_with_helper_points(&mut self, cameras: &Cameras, settings: &CloudSettings) {
        let (front, back) = (settings.densify_front, settings.densify_back);
        if front <= 0 && back <= 0 {
            return;
        }
        let inputs = self.coords.len();
        let mut added = Vec::new();
        for vi in 0..inputs {
            let attr = &self.attrs[vi];
            if attr.cams.is_empty() || attr.pix_size <= f32::EPSILON {
                continue;
            }
            let v = self.coords[vi];
            let mut direction = Vector3::zeros();
            for &c in &attr.cams {
                direction += (cameras.cameras[c as usize].center - v).normalize();
            }
            direction /= attr.cams.len() as f64;
            direction = direction.normalize() * f64::from(attr.pix_size);
            for i in 1..=front {
                added.push(v + direction * f64::from(i) * settings.densify_scale);
            }
            for i in 1..=back {
                added.push(v - direction * f64::from(i) * settings.densify_scale);
            }
        }
        tracing::warn!(
            "Densify the {inputs} vertices with {} new helper points.",
            added.len()
        );
        self.attrs
            .resize(inputs + added.len(), VertexInfo::default());
        self.coords.extend(added);
    }

    /// A grid of points in the box, each moved a little by chance, left out where a point is
    /// near already.
    fn add_grid_helper_points(
        &mut self,
        size: i32,
        voxel: &Hexahedron,
        min_dist: f32,
        noise: &mut Noise,
    ) -> Result<(), Error> {
        if size <= 0 {
            return Ok(());
        }
        tracing::info!("Add grid helper points.");
        let ns = size as usize;
        let vx = voxel[1] - voxel[0];
        let vy = voxel[3] - voxel[0];
        let vz = voxel[4] - voxel[0];
        let md = 1.0 / (f64::from(size) * 8.0);
        let max_noise = Vector3::new(md * vx.norm(), md * vy.norm(), md * vz.norm());
        let min_dist2 = f64::from(min_dist) * f64::from(min_dist);
        let tree = PointTree::new(&self.coords)?;

        let count = (ns + 1) * (ns + 1) * (ns + 1);
        let randoms: Vec<[f32; 3]> = (0..count)
            .map(|_| [noise.next(), noise.next(), noise.next()])
            .collect();
        let grid: Vec<Option<Vector3<f64>>> = (0..count)
            .into_par_iter()
            .map(|i| {
                let (x, y, z) = (
                    i / ((ns + 1) * (ns + 1)),
                    (i / (ns + 1)) % (ns + 1),
                    i % (ns + 1),
                );
                let point = voxel[0]
                    + vx * (x as f64 / ns as f64)
                    + vy * (y as f64 / ns as f64)
                    + vz * (z as f64 / ns as f64);
                let r = randoms[i];
                let p = point
                    + Vector3::new(
                        max_noise.x * f64::from(r[0]),
                        max_noise.y * f64::from(r[1]),
                        max_noise.z * f64::from(r[2]),
                    );
                match tree.nearest(&p) {
                    Some((_, squared)) if squared <= min_dist2 => None,
                    _ => Some(p),
                }
            })
            .collect();
        let mut added = 0;
        for p in grid.into_iter().flatten() {
            self.coords.push(p);
            self.attrs.push(VertexInfo::default());
            added += 1;
        }
        tracing::warn!(
            "Add {added} new helper points for a 3D grid of {ns}x{ns}x{ns} ({} points).",
            count
        );
        Ok(())
    }

    /// One point beyond each face of the box.
    fn add_points_to_prevent_singularities(&mut self, v: &Hexahedron) {
        let centre = v.iter().fold(Vector3::zeros(), |s, p| s + p) / 8.0;
        let s = 0.25;
        let faces = [
            [0, 1, 2, 3],
            [0, 4, 7, 3],
            [0, 1, 5, 4],
            [4, 5, 6, 7],
            [1, 5, 6, 2],
            [3, 2, 6, 7],
        ];
        for [a, b, c, d] in faces {
            let face = (v[a] + v[b] + v[c] + v[d]) * 0.25;
            self.coords.push(face + (face - centre) * s);
            self.attrs.push(VertexInfo::default());
        }
        tracing::warn!("Add 6 points to prevent singularities");
    }

    /// For the shape from silhouette: where the rays of masked pixels (depth -2) leave the box.
    fn add_mask_helper_points(
        &mut self,
        cameras: &Cameras,
        folder: &Path,
        outer: &Hexahedron,
        cams: &[usize],
        params: &FuseParams,
    ) -> Result<(), Error> {
        if params.mask_helper_points_weight <= 0.0 {
            return Ok(());
        }
        tracing::info!("Add Mask Helper Points.");
        let inflated = hexahedron::inflate(outer, 1.01);
        let folder = MapFolder { folder };
        let mut added = 0;
        for &c in cams {
            let camera = &cameras.cameras[c];
            let depth = match read_exr_map(&folder.path(camera.view, "depthMap.exr")) {
                Ok(map) if !map.values.is_empty() => map,
                _ => {
                    tracing::warn!("Empty depth map (cam id: {c})");
                    continue;
                }
            };
            let (width, height) = (depth.width, depth.height);
            let kernel = params.mask_border_size.max(0) as usize;
            for y in 0..height {
                for x in 0..width {
                    // -2 marks the pixels to mask out.
                    if depth.values[y * width + x] > -1.5 {
                        continue;
                    }
                    let mut valid = 0;
                    for ly in y.saturating_sub(kernel)..(y + kernel).min(height.saturating_sub(1)) {
                        for lx in
                            x.saturating_sub(kernel)..(x + kernel).min(width.saturating_sub(1))
                        {
                            if depth.values[ly * width + lx] > 0.0 {
                                valid += 1;
                            }
                        }
                    }
                    if valid == 0 {
                        continue;
                    }
                    let far = camera.center
                        + camera.ray(Vector2::new(x as f64, y as f64)).normalize() * 10_000_000.0;
                    let crossings = hexahedron::segment_crossings(&inflated, &camera.center, &far);
                    let Some(p) = crossings.iter().copied().fold(
                        None,
                        |best: Option<(f64, Vector3<f64>)>, i| {
                            let d = (camera.center - i).norm();
                            match best {
                                Some((bd, _)) if d <= bd => best,
                                _ => Some((d, i)),
                            }
                        },
                    ) else {
                        continue;
                    };
                    self.attrs.push(VertexInfo {
                        pix_size: 0.0,
                        nrc: params.mask_helper_points_weight as i32,
                        cams: vec![c as u32],
                    });
                    self.coords.push(p.1);
                    added += 1;
                }
            }
        }
        tracing::info!("Added Points: {added}");
        Ok(())
    }
}
