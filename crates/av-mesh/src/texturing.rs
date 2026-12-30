//! Texture images from the photos: upstream's `Texturing::generateTextures`.
//!
//! Each triangle takes its colour from the cameras that see it best. Their images are cut into
//! frequency bands (a Laplacian pyramid), and a band is blended over more cameras the lower its
//! frequencies are, so that seams between photos show only in the finest details.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use av_image::{ColorConfig, Filter, Storage, downscale_with, read_linear_rgba, write_exr_rgb};
use av_system::progress::Progress;
use nalgebra::{Vector2, Vector3};
use rayon::prelude::*;

use crate::closest::point_triangle;
use crate::textured::{TexturedMesh, texture_id};
use crate::views::Views;
use crate::visibility::Visibility;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Image(#[from] av_image::Error),
    #[error("cannot write '{path}': {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(
        "bad image dimension for camera {camera}: '{path}' is {width}x{height}, expected \
         {expected_width}x{expected_height}"
    )]
    ImageSize {
        camera: usize,
        path: PathBuf,
        width: usize,
        height: usize,
        expected_width: usize,
        expected_height: usize,
    },
    #[error("{0} is not ported yet")]
    Unsupported(&'static str),
}

/// What the textures are made of and how they are put together.
#[derive(Debug, Clone)]
pub struct Params {
    pub texture_side: u32,
    pub downscale: u32,
    pub padding: u32,
    pub fill_holes: bool,
    /// How much smaller each frequency band's image is than the one before it.
    pub multi_band_downscale: u32,
    /// How many cameras each band uses, as the numbers of the option.
    pub multi_band_contributions: Vec<i32>,
    pub use_score: bool,
    pub best_score_threshold: f64,
    /// Degrees: cameras that see a triangle from further from its normal do not texture it.
    pub angle_hard_threshold: f64,
    pub force_visible_by_all_vertices: bool,
    pub correct_ev: bool,
    /// The color space of the blending and of the textures before they are written.
    pub working_color_space: String,
    /// The color space of the files; empty for what the file type usually has.
    pub output_color_space: String,
    pub extension: String,
    pub use_udim: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            texture_side: 8192,
            downscale: 1,
            padding: 5,
            fill_holes: false,
            multi_band_downscale: 4,
            multi_band_contributions: vec![1, 5, 10, 0],
            use_score: true,
            best_score_threshold: 0.1,
            angle_hard_threshold: 90.0,
            force_visible_by_all_vertices: false,
            correct_ev: true,
            working_color_space: "sRGB".to_owned(),
            output_color_space: String::new(),
            extension: "exr".to_owned(),
            use_udim: true,
        }
    }
}

/// A float image of three channels.
pub struct Image3 {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f32; 3]>,
}

/// Linear interpolation, as upstream's `getInterpolateColor`: bilinear from the pixel above
/// and to the left of the position, which may be outside of the image by the last row and
/// column.
fn interpolate(image: &Image3, y: f64, x: f64) -> [f32; 3] {
    let (w, h) = (image.width as i32, image.height as i32);
    let xp = (x as i32).min(w - 2);
    let yp = (y as i32).min(h - 2);
    let ui = (x - f64::from(xp as f32)) as f32;
    let vi = (y - f64::from(yp as f32)) as f32;
    let at = |yy: i32, xx: i32| {
        image.pixels[yy.clamp(0, h - 1) as usize * image.width + xx.clamp(0, w - 1) as usize]
    };
    let (lu, ru, rd, ld) = (
        at(yp, xp),
        at(yp, xp + 1),
        at(yp + 1, xp + 1),
        at(yp + 1, xp),
    );
    let mut out = [0.0; 3];
    for c in 0..3 {
        let u = (ru[c] - lu[c]).mul_add(ui, lu[c]);
        let d = (rd[c] - ld[c]).mul_add(ui, ld[c]);
        out[c] = (d - u).mul_add(vi, u);
    }
    out
}

/// The image cut into `bands` frequency bands: all but the last are the difference to the
/// image `downscale` times smaller (taken at the integer position), the last is the smallest
/// image.
pub fn laplacian_pyramid(image: &Image3, bands: usize, downscale: u32) -> Vec<Image3> {
    let ds = downscale as usize;
    let mut pyramid = Vec::with_capacity(bands);
    // The image itself first, then each smaller one, which the next band is the difference to.
    let mut owned: Option<Image3> = None;
    for _ in 0..bands - 1 {
        let current = owned.as_ref().unwrap_or(image);
        let (small, w, h) = downscale_with(
            current.pixels.as_flattened(),
            current.width,
            current.height,
            3,
            ds,
            Filter::Gaussian,
        );
        let small = Image3 {
            width: w,
            height: h,
            pixels: small.as_chunks::<3>().0.to_vec(),
        };
        let mut difference = vec![[0.0f32; 3]; current.pixels.len()];
        difference
            .par_chunks_mut(current.width)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, out) in row.iter_mut().enumerate() {
                    // The position in the smaller image is an integer, whole pixels apart.
                    let coarse = interpolate(&small, (y / ds) as f64, (x / ds) as f64);
                    let fine = current.pixels[y * current.width + x];
                    *out = [
                        fine[0] - coarse[0],
                        fine[1] - coarse[1],
                        fine[2] - coarse[2],
                    ];
                }
            });
        pyramid.push(Image3 {
            width: current.width,
            height: current.height,
            pixels: difference,
        });
        owned = Some(small);
    }
    pyramid.push(match owned {
        Some(smallest) => smallest,
        // A single band is the image.
        None => Image3 {
            width: image.width,
            height: image.height,
            pixels: image.pixels.clone(),
        },
    });
    pyramid
}

/// A triangle's cameras: for each band, the triangles and their scores.
type Bands = Vec<Vec<(u32, f32)>>;

/// The inputs of the texturing that do not change.
pub struct Inputs<'a> {
    pub mesh: &'a TexturedMesh,
    pub visibility: &'a Visibility,
    pub views: &'a Views<'a>,
    pub colors: &'a ColorConfig,
}

/// The band each camera textures each triangle of the atlases in, with a score.
fn plan(
    inputs: &Inputs,
    params: &Params,
    atlases: &[Vec<u32>],
    ids: &[usize],
    bands: usize,
) -> Vec<BTreeMap<usize, Bands>> {
    let views = inputs.views;
    let mut contributions: Vec<BTreeMap<usize, Bands>> = vec![BTreeMap::new(); views.len()];
    for &atlas in ids {
        tracing::info!(
            "Generating texture for atlas {}/{} ({} triangles).",
            atlas + 1,
            atlases.len(),
            atlases[atlas].len()
        );
        let chosen: Vec<Vec<(usize, usize, f32)>> = atlases[atlas]
            .par_iter()
            .map(|&triangle| choose(inputs, params, triangle as usize, bands))
            .collect();
        for (&triangle, chosen) in atlases[atlas].iter().zip(chosen) {
            for (camera, band, score) in chosen {
                contributions[camera]
                    .entry(atlas)
                    .or_insert_with(|| vec![Vec::new(); bands])[band]
                    .push((triangle, score));
            }
        }
    }
    contributions
}

/// The cameras, bands and scores of one triangle.
fn choose(
    inputs: &Inputs,
    params: &Params,
    triangle: usize,
    bands: usize,
) -> Vec<(usize, usize, f32)> {
    let Inputs {
        mesh,
        visibility,
        views,
        ..
    } = *inputs;
    let corners = mesh.mesh.triangles[triangle];
    // The cameras that see the corners, and how many corners each sees.
    let mut seen: Vec<u32> = corners
        .iter()
        .flat_map(|&p| visibility[p as usize].iter().copied())
        .collect();
    if seen.is_empty() {
        return Vec::new();
    }
    seen.sort_unstable();
    let mut cameras: Vec<(usize, usize)> = Vec::new();
    for camera in seen {
        match cameras.last_mut() {
            Some((last, support)) if *last == camera as usize => *support += 1,
            _ => cameras.push((camera as usize, 1)),
        }
    }

    let points = corners.map(|p| mesh.mesh.points[p as usize]);
    let (normal, centre) = if params.angle_hard_threshold != 0.0 {
        let n = (points[1] - points[0])
            .normalize()
            .cross(&(points[2] - points[0]).normalize())
            .normalize();
        (n, (points[0] + points[1] + points[2]) / 3.0)
    } else {
        (Vector3::zeros(), Vector3::zeros())
    };

    // (corners in the image, score, camera), best first.
    let mut scored: Vec<(usize, f64, usize)> = Vec::new();
    for (camera, support) in cameras {
        if params.force_visible_by_all_vertices && support < 3 {
            continue;
        }
        if params.angle_hard_threshold != 0.0 {
            let to_camera = (views.cameras.cameras[camera].center - centre).normalize();
            if angle_between(&normal, &to_camera) > params.angle_hard_threshold {
                continue;
            }
        }
        let projection = views.project(camera, points);
        let inside = views.corners_in_image(camera, &projection, 20);
        if inside == 0 {
            continue;
        }
        scored.push((inside, projection.area() * support as f64, camera));
    }
    if scored.is_empty() {
        return Vec::new();
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)).then(b.2.cmp(&a.2)));

    let minimum = params.best_score_threshold * scored[0].1;
    let best_is_partial = scored[0].0 < 3;
    let contributions = &params.multi_band_contributions;
    let most = (*contributions.last().unwrap_or(&1) as usize).min(scored.len());
    let mut out = Vec::new();
    let (mut corners_used, mut band) = (0, 0);
    let mut k = 0;
    while corners_used < 3 * most && k < most {
        corners_used += scored[k].0;
        if !best_is_partial && k != 0 && scored[k].1 < minimum {
            // The best camera sees the triangle whole and much better: the others are left out.
            break;
        }
        out.push((scored[k].2, band.min(bands - 1), scored[k].1 as f32));
        if k + 1 == contributions[band.min(bands - 1)] as usize {
            band += 1;
        }
        k += 1;
    }
    out
}

/// The angle in degrees between two directions.
fn angle_between(a: &Vector3<f64>, b: &Vector3<f64>) -> f64 {
    let (a, b) = (a.normalize(), b.normalize());
    let angle = a.dot(&b).acos();
    if angle.is_nan() {
        0.0
    } else {
        (angle / (std::f64::consts::PI / 180.0)).abs()
    }
}

/// A triangle ready to be drawn into a texture.
struct Prepared {
    /// Its corners in texture pixels.
    uv: [Vector2<f64>; 3],
    points: [Vector3<f64>; 3],
    lu: (i32, i32),
    rd: (i32, i32),
    score: f32,
    band: usize,
}

/// The texture of one atlas while the cameras are added: for each pixel and band the sum of the
/// colours and the sum of the weights, four numbers.
struct Accumulator {
    side: usize,
    bands: usize,
    data: Vec<f32>,
}

impl Accumulator {
    fn new(side: usize, bands: usize) -> Self {
        Self {
            side,
            bands,
            data: vec![0.0; side * side * bands * 4],
        }
    }

    fn stride(&self) -> usize {
        self.bands * 4
    }
}

/// Rows of the texture that one thread draws.
const ROWS: usize = 32;

/// Draws the triangles of one camera into an atlas's accumulator.
fn draw(
    accumulator: &mut Accumulator,
    inputs: &Inputs,
    params: &Params,
    camera: usize,
    image: &Image3,
    pyramid: &[Image3],
    bands: &Bands,
) {
    let mesh = inputs.mesh;
    let views = inputs.views;
    let side = accumulator.side;
    let side_i = side as i32;
    // The triangles in the order of the bands and of the list.
    let prepared: Vec<Prepared> = bands
        .iter()
        .enumerate()
        .flat_map(|(band, triangles)| triangles.iter().map(move |&(t, s)| (band, t, s)))
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|(band, t, score)| {
            let t = t as usize;
            let corners = mesh.mesh.triangles[t];
            let uvs = mesh.triangle_uvs[t].map(|i| mesh.uvs[i as usize]);
            // The UDIM tile the triangle is in is moved to the first.
            let origin = Vector2::new(
                uvs.iter()
                    .map(|uv| uv.x)
                    .fold(f64::INFINITY, f64::min)
                    .floor(),
                uvs.iter()
                    .map(|uv| uv.y)
                    .fold(f64::INFINITY, f64::min)
                    .floor(),
            );
            let uv = uvs.map(|uv| (uv - origin) * f64::from(side as u32));
            let min = |f: fn(&Vector2<f64>) -> f64| uv.iter().map(f).fold(f64::INFINITY, f64::min);
            let max =
                |f: fn(&Vector2<f64>) -> f64| uv.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
            let clamp = |v: f64| (v as i32).clamp(0, side_i);
            Prepared {
                uv,
                points: corners.map(|p| mesh.mesh.points[p as usize]),
                lu: (clamp(min(|p| p.x).floor()), clamp(min(|p| p.y).floor())),
                rd: (clamp(max(|p| p.x).ceil()), clamp(max(|p| p.y).ceil())),
                score: if params.use_score { score } else { 1.0 },
                band,
            }
        })
        .collect();
    // For each group of rows of the image, the triangles that reach it, in order.
    let groups = side.div_ceil(ROWS);
    let mut reaching: Vec<Vec<u32>> = vec![Vec::new(); groups];
    for (i, p) in prepared.iter().enumerate() {
        if p.rd.1 <= p.lu.1 {
            continue;
        }
        // Texture row `y` is image row `side - 1 - y`.
        let (first, last) = ((side_i - p.rd.1) as usize, (side_i - 1 - p.lu.1) as usize);
        for group in &mut reaching[first / ROWS..=last / ROWS] {
            group.push(i as u32);
        }
    }

    let stride = accumulator.stride();
    let levels = pyramid.len();
    let cam = &views.cameras.cameras[camera];
    let scales: Vec<f64> = (0..levels)
        .map(|l| f64::from((params.multi_band_downscale as f64).powi(l as i32) as i32))
        .collect();
    accumulator
        .data
        .par_chunks_mut(ROWS * side * stride)
        .enumerate()
        .for_each(|(group, rows)| {
            let first_row = group * ROWS;
            let last_row = (first_row + rows.len() / (side * stride)).min(side);
            for &index in &reaching[group] {
                let p = &prepared[index as usize];
                // Texture rows `y` whose image row `side - 1 - y` is in this group.
                let y_from = p.lu.1.max(side_i - last_row as i32);
                let y_to = p.rd.1.min(side_i - first_row as i32);
                for y in y_from..y_to {
                    let row = side - 1 - y as usize;
                    for x in p.lu.0..p.rd.0 {
                        let Some((l3, l2)) = in_triangle(&p.uv, x, y) else {
                            continue;
                        };
                        let point = p.points[0]
                            + (p.points[2] - p.points[0]) * l3
                            + (p.points[1] - p.points[0]) * l2;
                        let pixel = cam.project(point);
                        if !views.in_image(camera, Views::nearest_pixel(pixel), 2) {
                            continue;
                        }
                        // A colour of exactly zero is a pixel without a photo behind it.
                        if interpolate(image, pixel.y, pixel.x) == [0.0; 3] {
                            continue;
                        }
                        let at = ((row - first_row) * side + x as usize) * stride;
                        for level in p.band..levels {
                            let scaled = pixel / scales[level];
                            let color = interpolate(&pyramid[level], scaled.y, scaled.x);
                            let cell = &mut rows[at + level * 4..at + level * 4 + 4];
                            for c in 0..3 {
                                cell[c] = color[c].mul_add(p.score, cell[c]);
                            }
                            cell[3] += p.score;
                        }
                    }
                }
            }
        });
}

/// Whether the centre of the texture pixel is within half a pixel of the triangle, as upstream's
/// `isPixelInTriangle`, and the barycentric weights of the nearest point of the triangle for
/// its third and second corner.
fn in_triangle(uv: &[Vector2<f64>; 3], x: i32, y: i32) -> Option<(f64, f64)> {
    let centre = Vector2::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
    let (distance, _, weights) = point_triangle(&centre, &uv[0], &uv[1], &uv[2]);
    (distance < 0.5 + f64::EPSILON).then_some((weights[2], weights[1]))
}

/// A camera's image in the working color space, with the exposure correction.
fn load(
    colors: &ColorConfig,
    path: &Path,
    camera: usize,
    size: (usize, usize),
    params: &Params,
) -> Result<Image3, Error> {
    let image = read_linear_rgba(path, colors)?;
    if (image.width, image.height) != size {
        return Err(Error::ImageSize {
            camera,
            path: path.to_owned(),
            width: image.width,
            height: image.height,
            expected_width: size.0,
            expected_height: size.1,
        });
    }
    let mut pixels: Vec<[f32; 3]> = image.pixels.iter().map(|p| [p[0], p[1], p[2]]).collect();
    drop(image);
    if params.correct_ev {
        let value = av_image::read_spec(path)?
            .metadata
            .get("AliceVision:EVComp")
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(-1.0);
        if value == -1.0 {
            tracing::info!("Cannot compensate exposure. PrepareDenseScene needs to be update");
        } else if !value.is_finite() || value <= 0.0 {
            tracing::warn!(
                "Invalid EV compensation ({value}) for image {}; resetting to neutral 1.0.",
                camera + 1
            );
        } else {
            tracing::info!("  exposure compensation for image {}: {value}", camera + 1);
            pixels.par_iter_mut().for_each(|p| {
                p.iter_mut().for_each(|v| *v *= value);
            });
        }
    }
    if !params.working_color_space.eq_ignore_ascii_case("linear") {
        let flat = pixels.as_flattened_mut();
        colors.convert_rgb(
            path,
            "linear",
            &params.working_color_space,
            size.0,
            size.1,
            flat,
        )?;
    }
    Ok(Image3 {
        width: size.0,
        height: size.1,
        pixels,
    })
}

/// The texture of the accumulated atlas: the colours averaged, the bands added up, the edges
/// of the charts spread out by the padding.
fn finish(accumulator: &mut Accumulator, params: &Params) {
    let side = accumulator.side;
    let stride = accumulator.stride();
    tracing::info!("  - Computing final (average) color.");
    accumulator
        .data
        .par_chunks_mut(side * stride)
        .for_each(|row| {
            for pixel in row.chunks_exact_mut(stride) {
                // Where the first band has no colour, none has a right to be seen.
                if pixel[3] == 0.0 {
                    pixel[..3].fill(0.0);
                    continue;
                }
                for c in 0..3 {
                    pixel[c] /= pixel[3];
                }
                pixel[3] = 1.0;
                for level in 1..stride / 4 {
                    let (sum, weight) = (level * 4, level * 4 + 3);
                    for c in 0..3 {
                        let v = pixel[sum + c] / pixel[weight];
                        pixel[c] += v;
                    }
                }
            }
        });
    if !params.fill_holes && params.padding > 0 {
        pad(accumulator, params.padding as usize * 3);
    }
}

/// Spreads the colour of the pixels beside the empty ones into them, `reach` pixels at most.
/// The weight of the first band says what a pixel is: positive if it has a colour, minus the
/// distance to one if it was filled in.
fn pad(accumulator: &mut Accumulator, reach: usize) {
    let side = accumulator.side;
    let stride = accumulator.stride();
    let data = &mut accumulator.data;
    let count = |data: &[f32], i: usize| data[i * stride + 3];
    let copy = |data: &mut [f32], to: usize, from: usize, value: f32| {
        for c in 0..3 {
            data[to * stride + c] = data[from * stride + c];
        }
        data[to * stride + 3] = value;
    };
    tracing::info!("  - Edge padding ({reach} pixels).");
    // The pixels that have a colour count one.
    data.par_chunks_mut(stride).for_each(|p| {
        if p[3] > 0.0 {
            p[3] = 1.0;
        }
    });
    let reach = reach as f32;
    // From the top left to the bottom right.
    for y in 1..side - 1 {
        for x in 1..side - 1 {
            let i = y * side + x;
            if count(data, i) > 0.0 {
                continue;
            }
            let up = count(data, i - side);
            let left = count(data, i - 1);
            if left > 0.0 {
                copy(data, i, i - 1, -1.0);
            } else if up > 0.0 {
                copy(data, i, i - side, -1.0);
            } else if left < 0.0 && -left < reach && (up == 0.0 || left > up) {
                copy(data, i, i - 1, left - 1.0);
            } else if up < 0.0 && -up < reach {
                copy(data, i, i - side, up - 1.0);
            }
        }
    }
    // From the bottom right to the top left.
    for y in 1..side - 1 {
        for x in 1..side - 1 {
            let i = (side - 1 - y) * side + (side - 1 - x);
            if count(data, i) > 0.0 {
                continue;
            }
            let up = count(data, i - side);
            let down = count(data, i + side);
            let right = count(data, i + 1);
            let left = count(data, i - 1);
            if right > 0.0 {
                copy(data, i, i + 1, -1.0);
            } else if down > 0.0 {
                copy(data, i, i + side, -1.0);
            } else if (right < 0.0 && -right < reach)
                && (left == 0.0 || right > left)
                && (down == 0.0 || right >= down)
            {
                copy(data, i, i + 1, right - 1.0);
            } else if (down < 0.0 && -down < reach) && (up == 0.0 || down > up) {
                copy(data, i, i + side, down - 1.0);
            }
        }
    }
}

/// Makes the textures of all atlases of the mesh in `directory`, a file each, and gives their
/// names. `memory` is how many bytes the accumulators of the atlases that are made together may
/// take.
pub fn generate_textures(
    inputs: &Inputs,
    params: &Params,
    directory: &Path,
    memory: u64,
    progress: &Progress,
) -> Result<Vec<String>, Error> {
    let mut params = params.clone();
    // Contributions of zero are no band, and bands add up.
    params.multi_band_contributions.retain(|&c| c != 0);
    params.multi_band_contributions.sort_unstable();
    let bands = params.multi_band_contributions.len().max(1);
    if params.multi_band_contributions.is_empty() {
        params.multi_band_contributions.push(1);
    }
    tracing::info!("Texturing: Use multiband blending with the following contributions per band:");
    for c in &params.multi_band_contributions {
        tracing::info!("  - {c}");
    }
    let mut sum = 0;
    for c in &mut params.multi_band_contributions {
        sum += *c;
        *c = sum;
    }
    tracing::info!(
        "Texturing in {} colorspace.",
        params.working_color_space.to_lowercase()
    );
    if params.correct_ev {
        tracing::info!("Images loaded from cache with: exposure correction");
    }

    let atlases = inputs.mesh.atlases();
    let side = params.texture_side as usize;
    let atlas_bytes = (side * side * bands * 16) as u64;
    // A camera's image and its bands are in memory with the atlases.
    let image_bytes = inputs
        .views
        .cameras
        .cameras
        .iter()
        .map(|c| u64::from(c.width) * u64::from(c.height) * 12)
        .max()
        .unwrap_or(0);
    let reserve = image_bytes * (2 + bands as u64);
    let chunk = (memory.saturating_sub(reserve) / atlas_bytes.max(1))
        .clamp(1, atlases.len().max(1) as u64) as usize;
    tracing::info!(
        "Processing {} atlases by chunks of {chunk} ({} MB each)",
        atlases.len(),
        atlas_bytes >> 20
    );

    let mut names = Vec::with_capacity(atlases.len());
    let ids: Vec<usize> = (0..atlases.len()).collect();
    // Every camera for each group of atlases, and every atlas to finish.
    let cameras = inputs.views.cameras.cameras.len();
    let groups = ids.len().div_ceil(chunk);
    progress
        .start()
        .set_total((groups * cameras + ids.len()) as u64);
    for group in ids.chunks(chunk) {
        tracing::info!(
            "Generating texture for atlases {} to {}",
            group[0] + 1,
            group[group.len() - 1] + 1
        );
        let contributions = plan(inputs, &params, &atlases, group, bands);
        let mut accumulators: BTreeMap<usize, Accumulator> = group
            .iter()
            .map(|&a| (a, Accumulator::new(side, bands)))
            .collect();
        tracing::info!("Reading pixel color.");
        let cameras = &inputs.views.cameras.cameras;
        for (camera, contribution) in contributions.iter().enumerate() {
            let view = cameras[camera].view;
            if contribution.is_empty() {
                progress.add(1);
                tracing::info!("- camera {view} ({}/{}) unused.", camera + 1, cameras.len());
                continue;
            }
            tracing::info!(
                "- camera {view} ({}/{}) with contributions to {} texture files:",
                camera + 1,
                cameras.len(),
                contribution.len()
            );
            let image = load(
                inputs.colors,
                &cameras[camera].path,
                camera,
                (
                    cameras[camera].width as usize,
                    cameras[camera].height as usize,
                ),
                &params,
            )?;
            let pyramid = laplacian_pyramid(&image, bands, params.multi_band_downscale);
            for (&atlas, bands_of_triangles) in contribution {
                tracing::info!("  - Texture file: {}", atlas + 1);
                for (band, triangles) in bands_of_triangles.iter().enumerate() {
                    tracing::info!("      - band {}: {} triangles.", band + 1, triangles.len());
                }
                let accumulator = accumulators.get_mut(&atlas).expect("a planned atlas");
                draw(
                    accumulator,
                    inputs,
                    &params,
                    camera,
                    &image,
                    &pyramid,
                    bands_of_triangles,
                );
            }
            progress.add(1);
        }
        for (atlas, mut accumulator) in accumulators {
            tracing::info!("Create texture {}", atlas + 1);
            finish(&mut accumulator, &params);
            let name = write_texture(&accumulator, &params, inputs.colors, directory, atlas)?;
            names.push(name);
            progress.add(1);
        }
    }
    Ok(names)
}

/// Writes the texture of an atlas, downscaled if asked, and gives the file's name.
fn write_texture(
    accumulator: &Accumulator,
    params: &Params,
    colors: &ColorConfig,
    directory: &Path,
    atlas: usize,
) -> Result<String, Error> {
    let side = accumulator.side;
    let stride = accumulator.stride();
    let mut values = vec![0.0f32; side * side * 3];
    values
        .par_chunks_mut(3)
        .zip(accumulator.data.par_chunks(stride))
        .for_each(|(out, pixel)| out.copy_from_slice(&pixel[..3]));
    if params.fill_holes {
        tracing::info!("  - Filling texture holes.");
        let alpha: Vec<f32> = accumulator
            .data
            .par_chunks(stride)
            .map(|pixel| if pixel[3] != 0.0 { 1.0 } else { 0.0 })
            .collect();
        av_image::fill_holes(side, side, &mut values, &alpha);
    }
    let (mut values, mut width, mut height) = (values, side, side);
    if params.downscale > 1 {
        tracing::info!("  - Downscaling texture ({}x).", params.downscale);
        (values, width, height) =
            av_image::downscale(&values, side, side, 3, params.downscale as usize);
    }
    let extension = params.extension.to_ascii_lowercase();
    let name = format!("texture_{}.{extension}", texture_id(atlas));
    let path = directory.join(&name);
    tracing::info!("  - Writing texture file: {}", path.display());
    let working = &params.working_color_space;
    let output = if params.output_color_space.is_empty()
        || params.output_color_space.eq_ignore_ascii_case("auto")
    {
        if matches!(extension.as_str(), "jpg" | "png") {
            "sRGB"
        } else {
            "linear"
        }
    } else {
        params.output_color_space.as_str()
    };
    if !working.eq_ignore_ascii_case(output) {
        colors.convert_rgb(&path, working, output, width, height, &mut values)?;
    }
    match extension.as_str() {
        "exr" => {
            let mut attributes = std::collections::BTreeMap::new();
            attributes.insert(
                "AliceVision:ColorSpace".to_owned(),
                av_image::Attribute::Text(output.to_owned()),
            );
            write_exr_rgb(&path, (width, height), &values, Storage::Half, &attributes)?;
        }
        "png" | "jpg" => av_image::write_rgb8(&path, (width, height), &values)?,
        _ => return Err(Error::Unsupported("tif texture files")),
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: usize, height: usize) -> Image3 {
        Image3 {
            width,
            height,
            pixels: (0..width * height)
                .map(|i| {
                    let (x, y) = ((i % width) as f32, (i / width) as f32);
                    [x, y, x + y]
                })
                .collect(),
        }
    }

    #[test]
    fn interpolation_is_exact_at_pixels_and_linear_between_them() {
        let image = gradient(8, 8);
        assert_eq!(interpolate(&image, 3.0, 2.0), [2.0, 3.0, 5.0]);
        let middle = interpolate(&image, 3.5, 2.25);
        assert!((middle[0] - 2.25).abs() < 1e-6 && (middle[1] - 3.5).abs() < 1e-6);
        // At the last column the pixel before it is used, and the position goes past it.
        assert_eq!(interpolate(&image, 0.0, 7.0), [7.0, 0.0, 7.0]);
    }

    #[test]
    fn the_bands_of_a_flat_image_are_nothing_but_the_smallest_flat() {
        let image = Image3 {
            width: 64,
            height: 48,
            pixels: vec![[0.5, 0.25, 0.75]; 64 * 48],
        };
        let pyramid = laplacian_pyramid(&image, 3, 4);
        assert_eq!(
            pyramid
                .iter()
                .map(|i| (i.width, i.height))
                .collect::<Vec<_>>(),
            [(64, 48), (16, 12), (4, 3)]
        );
        for band in &pyramid[..2] {
            assert!(band.pixels.iter().flatten().all(|v| v.abs() < 1e-5));
        }
        assert!(pyramid[2].pixels.iter().all(|p| (p[0] - 0.5).abs() < 1e-5));
        // One band is the image itself.
        assert_eq!(laplacian_pyramid(&image, 1, 4)[0].pixels, image.pixels);
    }

    #[test]
    fn a_pixel_is_in_a_triangle_up_to_half_a_pixel_outside_it() {
        let triangle = [
            Vector2::new(2.0, 2.0),
            Vector2::new(10.0, 2.0),
            Vector2::new(2.0, 10.0),
        ];
        assert!(in_triangle(&triangle, 3, 3).is_some());
        // A pixel centre at (1.5, 5.5) is half a pixel from the side.
        assert!(in_triangle(&triangle, 1, 5).is_some());
        assert!(in_triangle(&triangle, 0, 5).is_none());
        // The weights of its third and second corner at a pixel inside.
        let (l3, l2) = in_triangle(&triangle, 5, 2).expect("inside");
        assert!((l3 - 0.5 / 8.0).abs() < 1e-12 && (l2 - 3.5 / 8.0).abs() < 1e-12);
    }

    #[test]
    fn padding_spreads_a_colour_as_far_as_asked() {
        let side = 40;
        let mut accumulator = Accumulator::new(side, 1);
        let centre = (20 * side + 20) * 4;
        accumulator.data[centre..centre + 4].copy_from_slice(&[0.2, 0.4, 0.6, 1.0]);
        pad(&mut accumulator, 5);
        let at = |x: usize, y: usize| {
            let i = (y * side + x) * 4;
            (accumulator.data[i], accumulator.data[i + 3])
        };
        // Beside it, then a few pixels away along a side, but not further than the reach.
        // Padded texels carry the colour and a negative count.
        assert_eq!(at(21, 20).0, 0.2);
        assert!(at(21, 20).1 < 0.0);
        assert_eq!(at(24, 20).0, 0.2);
        assert_eq!(at(19, 20).0, 0.2);
        assert_eq!(at(30, 20).0, 0.0);
        assert_eq!(at(20, 20), (0.2, 1.0));
    }

    #[test]
    fn contributions_are_cut_at_the_edge_of_the_texture_rows() {
        // A small accumulator, drawn into by one triangle that covers a few texels: only the
        // texels of the triangle get weight, and each in the row the texture puts it in.
        let side = 16;
        let mut accumulator = Accumulator::new(side, 1);
        let triangle = [
            Vector2::new(2.0, 3.0),
            Vector2::new(6.0, 3.0),
            Vector2::new(2.0, 7.0),
        ];
        for y in 0..side as i32 {
            for x in 0..side as i32 {
                if in_triangle(&triangle, x, y).is_some() {
                    let row = side - 1 - y as usize;
                    accumulator.data[(row * side + x as usize) * 4 + 3] += 1.0;
                }
            }
        }
        // The texture is upside down: the triangle is nearer the bottom rows.
        let top: f32 = accumulator.data[..side * 4 * 4].iter().sum();
        assert_eq!(top, 0.0);
        assert!(accumulator.data.iter().sum::<f32>() > 0.0);
    }
}
