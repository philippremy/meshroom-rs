//! Reading, filtering and smoothing a mesh: what upstream's `meshFiltering` does with `Mesh`,
//! `MeshAnalyze` and `MeshEnergyOpt`.

use std::collections::HashMap;
use std::path::Path;

use av_system::progress::Progress;
use nalgebra::Vector3;
use rayon::prelude::*;

use crate::colored::{Look, NONE, byte, read_mtl};
use crate::formats::{self, MeshFormat, Polygons};
use crate::mesher::Mesh;

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("cannot read '{path}': {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("cannot read '{path}': {reason}")]
    Format { path: String, reason: String },
}

/// A number as Assimp's `fast_atoreal_move<float>` reads it. It is not the nearest float to
/// the text: the integer part and the fraction are each rounded to a float, and added.
fn assimp_float(text: &str) -> Option<f32> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let negative = bytes.first() == Some(&b'-');
    if negative || bytes.first() == Some(&b'+') {
        at += 1;
    }
    let rest = &text[at..];
    let lower = rest.to_ascii_lowercase();
    if lower.starts_with("nan") {
        return Some(f32::NAN);
    }
    if lower.starts_with("inf") {
        return Some(if negative {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        });
    }
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    if !digit(at) && !(bytes.get(at) == Some(&b'.') && digit(at + 1)) {
        return None;
    }
    let mut value = 0.0f32;
    if bytes[at] != b'.' {
        let mut integer = 0u64;
        while digit(at) {
            integer = integer
                .checked_mul(10)?
                .checked_add(u64::from(bytes[at] - b'0'))?;
            at += 1;
        }
        value = integer as f32;
    }
    if bytes.get(at) == Some(&b'.') && digit(at + 1) {
        at += 1;
        // Up to 15 digits count; the others are skipped.
        let mut counted = 0usize;
        let mut fraction = 0u64;
        while digit(at) {
            if counted < 15 {
                fraction = fraction * 10 + u64::from(bytes[at] - b'0');
                counted += 1;
            }
            at += 1;
        }
        let scale = 10f64.powi(-(counted as i32));
        value += (fraction as f64 * scale) as f32;
    } else if bytes.get(at) == Some(&b'.') {
        at += 1;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        let negative_exponent = bytes.get(at) == Some(&b'-');
        if negative_exponent || bytes.get(at) == Some(&b'+') {
            at += 1;
        }
        let mut exponent = 0u64;
        while digit(at) {
            exponent = exponent * 10 + u64::from(bytes[at] - b'0');
            at += 1;
        }
        let exponent = if negative_exponent {
            -(exponent as f32)
        } else {
            exponent as f32
        };
        value *= 10f32.powf(exponent);
    }
    Some(if negative { -value } else { value })
}

/// What follows a line's first word: a name, which may have spaces.
fn rest_of<'a>(line: &'a str, key: &str) -> &'a str {
    line.trim_start().strip_prefix(key).unwrap_or("").trim()
}

/// The polygons of a mesh file in any format, with their colours if asked for.
pub(crate) fn read_polygons(path: &Path, with_look: bool) -> Result<Polygons, ReadError> {
    let name = path.display().to_string();
    let format = MeshFormat::of_path(path).ok_or_else(|| ReadError::Format {
        path: name.clone(),
        reason: "its extension is not one of obj, fbx, gltf, glb, stl and ply".into(),
    })?;
    if format == MeshFormat::Obj {
        return read_obj_polygons(path, with_look);
    }
    if !path.exists() {
        return Err(ReadError::Io {
            path: name,
            source: std::io::ErrorKind::NotFound.into(),
        });
    }
    formats::read_polygons(path, format, with_look)
        .map_err(|reason| ReadError::Format { path: name, reason })
}

fn read_obj_polygons(path: &Path, with_look: bool) -> Result<Polygons, ReadError> {
    let name = path.display().to_string();
    let text = std::fs::read_to_string(path).map_err(|source| ReadError::Io {
        path: name.clone(),
        source,
    })?;
    let format = |reason: String| ReadError::Format {
        path: name.clone(),
        reason,
    };
    let mut vertices: Vec<[f32; 3]> = Vec::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut look = Look::default();
    let mut names = vec![String::new()];
    let mut material = 0u32;
    let mut libraries = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("v") => {
                let mut v = [0.0f32; 3];
                for slot in &mut v {
                    let word = words.next().ok_or_else(|| {
                        format(format!("line {}: a vertex needs three numbers", number + 1))
                    })?;
                    *slot = assimp_float(word).ok_or_else(|| {
                        format(format!("line {}: '{word}' is not a number", number + 1))
                    })?;
                }
                vertices.push(v);
                // Three more numbers are its colour; one more is a weight.
                if with_look {
                    let color: Vec<f32> = words.map_while(|w| w.parse().ok()).collect();
                    if let [r, g, b] = color[..] {
                        // Points before the first with a colour are white.
                        look.colors.resize(vertices.len() - 1, [255; 3]);
                        look.colors.push([r, g, b].map(byte));
                    }
                }
            }
            Some("f") => {
                let mut face = Vec::new();
                let first_corner = look.corner_uvs.len();
                for word in words {
                    let mut parts = word.split('/');
                    let index = parts.next().unwrap_or("");
                    let index: i64 = index.parse().map_err(|_| {
                        format(format!("line {}: '{word}' is not an index", number + 1))
                    })?;
                    let resolved = if index < 0 {
                        vertices.len() as i64 + index
                    } else {
                        index - 1
                    };
                    if resolved < 0 || resolved as usize >= vertices.len() {
                        return Err(format(format!(
                            "line {}: the vertex {index} does not exist",
                            number + 1
                        )));
                    }
                    face.push(resolved as usize);
                    if with_look {
                        let count = look.uvs.len() as i64;
                        let uv = match parts.next().and_then(|w| w.parse::<i64>().ok()) {
                            Some(index) if index < 0 => count + index,
                            Some(index) => index - 1,
                            None => -1,
                        };
                        let known = (0..count).contains(&uv);
                        look.corner_uvs.push(if known { uv as u32 } else { NONE });
                        look.corner_colors.push(resolved as u32);
                    }
                }
                if face.len() >= 3 {
                    faces.push(face);
                    if with_look {
                        look.face_materials.push(material);
                    }
                } else {
                    look.corner_uvs.truncate(first_corner);
                    look.corner_colors.truncate(first_corner);
                }
            }
            Some("vt") if with_look => {
                let mut uv = [0.0f32; 2];
                for (slot, word) in uv.iter_mut().zip(words) {
                    *slot = word.parse().unwrap_or(0.0);
                }
                look.uvs.push(uv);
            }
            Some("usemtl") if with_look => {
                let name = rest_of(line, "usemtl");
                let known = names.iter().position(|n| n == name);
                material = known.unwrap_or(names.len()) as u32;
                if known.is_none() {
                    names.push(name.to_owned());
                }
            }
            Some("mtllib") if with_look => {
                libraries.push(rest_of(line, "mtllib").to_owned());
            }
            _ => {}
        }
    }

    if with_look {
        if !look.colors.is_empty() {
            look.colors.resize(vertices.len(), [255; 3]);
        } else {
            look.corner_colors.clear();
        }
        let directory = path.parent().unwrap_or(Path::new("."));
        let mut known = HashMap::new();
        for library in libraries {
            match read_mtl(&directory.join(&library)) {
                Ok(materials) => known.extend(materials),
                Err(error) => tracing::warn!("cannot read the materials '{library}': {error}"),
            }
        }
        look.materials = names
            .iter()
            .map(|name| known.remove(name).unwrap_or_default())
            .collect();
    }
    Ok(Polygons {
        vertices,
        faces,
        look,
    })
}

impl Mesh {
    /// The triangles of a mesh file in any format, as `from_polygons` makes them; the format is
    /// the extension's. As upstream, it takes the meshes of the file one after the other and
    /// ignores where the file places them. For its colours too, see `ColoredMesh`.
    pub fn read(path: &Path) -> Result<Self, ReadError> {
        let polygons = read_polygons(path, false)?;
        Ok(Self::from_polygons(&polygons.vertices, &polygons.faces))
    }

    /// The triangles of an OBJ file, as upstream gets them from Assimp: polygons split into
    /// triangles, points equal in position joined (numbered by first use in the faces),
    /// triangles with a point twice dropped, and `y` and `z` negated into AliceVision's frame.
    ///
    /// Several objects are not kept apart.
    pub fn read_obj(path: &Path) -> Result<Self, ReadError> {
        let polygons = read_obj_polygons(path, false)?;
        Ok(Self::from_polygons(&polygons.vertices, &polygons.faces))
    }

    /// The triangles of polygons, as upstream gets them from Assimp whatever the file format:
    /// polygons split into triangles, points equal in position joined (numbered by first use in
    /// the faces), triangles with a point twice dropped, and `y` and `z` negated into
    /// AliceVision's frame. `faces` index `vertices`.
    pub fn from_polygons(vertices: &[[f32; 3]], faces: &[Vec<usize>]) -> Self {
        // Each corner of a face is a vertex of its own, then equal ones are joined.
        let mut joined: HashMap<[u32; 3], u32> = HashMap::new();
        let mut points: Vec<Vector3<f64>> = Vec::new();
        let mut triangles: Vec<[u32; 3]> = Vec::new();
        let mut corner = |index: usize| -> u32 {
            let v = vertices[index];
            // Positive and negative zero are the same position.
            let key = v.map(|c| if c == 0.0 { 0 } else { c.to_bits() });
            *joined.entry(key).or_insert_with(|| {
                points.push(Vector3::new(
                    f64::from(v[0]),
                    -f64::from(v[1]),
                    -f64::from(v[2]),
                ));
                (points.len() - 1) as u32
            })
        };
        for face in faces {
            let corners: Vec<u32> = face.iter().map(|&i| corner(i)).collect();
            for k in 1..corners.len() - 1 {
                triangles.push([corners[0], corners[k], corners[k + 1]]);
            }
        }
        let mut mesh = Mesh { points, triangles };

        // A triangle with a point twice is not one. Where some are dropped the points are
        // numbered again by their first use in what is left.
        let before = mesh.triangles.len();
        mesh.triangles
            .retain(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]);
        if mesh.triangles.len() != before {
            mesh = crate::clean::remove_free_points(&mesh).0;
            let mut order = vec![u32::MAX; mesh.points.len()];
            let mut points = Vec::with_capacity(mesh.points.len());
            for t in &mut mesh.triangles {
                for p in t {
                    if order[*p as usize] == u32::MAX {
                        order[*p as usize] = points.len() as u32;
                        points.push(mesh.points[*p as usize]);
                    }
                    *p = order[*p as usize];
                }
            }
            mesh.points = points;
        }
        mesh
    }

    fn length(&self, a: u32, b: u32) -> f64 {
        let d = self.points[a as usize] - self.points[b as usize];
        let squared = d.x * d.x + d.y * d.y + d.z * d.z;
        if squared == 0.0 { 0.0 } else { squared.sqrt() }
    }

    /// The longest and the shortest edge of a triangle.
    fn edge_range(&self, t: [u32; 3]) -> (f64, f64) {
        let lengths = [
            self.length(t[0], t[1]),
            self.length(t[1], t[2]),
            self.length(t[2], t[0]),
        ];
        (
            lengths[0].max(lengths[1]).max(lengths[2]),
            lengths[0].min(lengths[1]).min(lengths[2]),
        )
    }

    /// The mean over the triangles of their longest edge.
    pub fn average_edge_length(&self) -> f64 {
        if self.triangles.is_empty() {
            return 0.0;
        }
        let sum: f64 = self.triangles.iter().map(|&t| self.edge_range(t).0).sum();
        sum / self.triangles.len() as f64
    }

    /// Clears `stay` for the triangles, among those to consider (all if `None`), whose longest
    /// edge is at least `factor` times the average.
    pub fn filter_large_edge_triangles(
        &self,
        factor: f64,
        consider: Option<&[bool]>,
        stay: &mut [bool],
    ) {
        tracing::info!("Filtering large triangles.");
        let limit = self.average_edge_length() * factor;
        stay.par_iter_mut().enumerate().for_each(|(i, stay)| {
            if consider.is_none_or(|c| c[i]) && self.edge_range(self.triangles[i]).0 >= limit {
                *stay = false;
            }
        });
        tracing::info!("Filtering large triangles, done.");
    }

    /// Clears `stay` for the triangles, among those to consider, whose longest edge is more
    /// than `ratio` times the shortest, or whose shortest is zero.
    pub fn filter_triangles_by_ratio(
        &self,
        ratio: f64,
        consider: Option<&[bool]>,
        stay: &mut [bool],
    ) {
        tracing::info!("Filtering triangles by ratio {ratio}.");
        stay.par_iter_mut().enumerate().for_each(|(i, stay)| {
            if consider.is_none_or(|c| c[i]) {
                let (longest, shortest) = self.edge_range(self.triangles[i]);
                if shortest == 0.0 || longest / shortest > ratio {
                    *stay = false;
                }
            }
        });
        tracing::info!("Filtering triangles by ratio, done.");
    }

    /// The triangles that `stay`, with the points unchanged.
    pub fn keep_triangles(&mut self, stay: &[bool]) {
        let mut flags = stay.iter();
        self.triangles
            .retain(|_| *flags.next().expect("a flag each"));
    }

    /// The triangles on an edge of one triangle only (`invert` false), or those with an edge
    /// shared with another (`invert` true), which is not what the name says: a triangle on the
    /// border with an inner edge is in. `None` if the surface has no border.
    pub fn surface_boundaries(&self, invert: bool) -> Option<Vec<bool>> {
        tracing::info!(
            "Get surface {}.",
            if invert { "inner part" } else { "boundaries" }
        );
        let mut edges: Vec<(u32, u32, u32)> = Vec::with_capacity(self.triangles.len() * 3);
        for (i, t) in self.triangles.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                edges.push((a.min(b), a.max(b), i as u32));
            }
        }
        edges.par_sort_unstable();
        let mut any_boundary = false;
        let mut flagged = vec![false; edges.len()];
        let mut start = 0;
        while start < edges.len() {
            let mut end = start + 1;
            while end < edges.len()
                && edges[end].0 == edges[start].0
                && edges[end].1 == edges[start].1
            {
                end += 1;
            }
            if end - start < 2 {
                flagged[start] = true;
                any_boundary = true;
            }
            start = end;
        }
        if !any_boundary {
            tracing::info!("No vertex on surface boundary, done.");
            return None;
        }
        let mut out = vec![false; self.triangles.len()];
        for (edge, &boundary) in edges.iter().zip(&flagged) {
            if boundary == !invert {
                out[edge.2 as usize] = true;
            }
        }
        tracing::info!(
            "Get surface {}, done.",
            if invert { "inner part" } else { "boundaries" }
        );
        Some(out)
    }

    /// Which points may move when the points on the surface's border (`invert` false: those
    /// stay), or all but them (`invert` true), are locked; the border grown by
    /// `neighbour_iterations` steps along the edges. `None` if there is no border.
    pub fn lock_surface_boundaries(
        &self,
        neighbour_iterations: usize,
        invert: bool,
    ) -> Option<Vec<bool>> {
        tracing::info!(
            "Lock surface {}.",
            if invert { "inner part" } else { "boundaries" }
        );
        let mut edges: Vec<(u32, u32)> = Vec::with_capacity(self.triangles.len() * 3);
        for t in &self.triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                edges.push((a.min(b), a.max(b)));
            }
        }
        edges.par_sort_unstable();
        let mut on_border = vec![false; self.points.len()];
        let mut any_boundary = false;
        let mut start = 0;
        while start < edges.len() {
            let mut end = start + 1;
            while end < edges.len() && edges[end] == edges[start] {
                end += 1;
            }
            if end - start < 2 {
                on_border[edges[start].0 as usize] = true;
                on_border[edges[start].1 as usize] = true;
                any_boundary = true;
            }
            start = end;
        }
        if !any_boundary {
            tracing::info!("No vertex on surface boundary, done.");
            return None;
        }
        for _ in 0..neighbour_iterations {
            let mut grown = on_border.clone();
            for &(a, b) in &edges {
                if on_border[a as usize] {
                    grown[b as usize] = true;
                }
                if on_border[b as usize] {
                    grown[a as usize] = true;
                }
            }
            on_border = grown;
        }
        tracing::info!(
            "Lock surface {}, done.",
            if invert { "inner part" } else { "boundaries" }
        );
        Some(on_border.iter().map(|&border| border == invert).collect())
    }

    /// The triangles of the connected piece with the most points, in order. Pieces tie to the
    /// one with the lowest point. A point no triangle uses is a piece of its own.
    pub fn largest_component_triangles(&self) -> Vec<u32> {
        let mut parent: Vec<u32> = (0..self.points.len() as u32).collect();
        fn find(parent: &mut [u32], mut i: u32) -> u32 {
            while parent[i as usize] != i {
                parent[i as usize] = parent[parent[i as usize] as usize];
                i = parent[i as usize];
            }
            i
        }
        for t in &self.triangles {
            for k in 1..3 {
                let (a, b) = (find(&mut parent, t[0]), find(&mut parent, t[k]));
                // The lowest point is the root, so a piece is named by it.
                match a.cmp(&b) {
                    std::cmp::Ordering::Less => parent[b as usize] = a,
                    std::cmp::Ordering::Greater => parent[a as usize] = b,
                    std::cmp::Ordering::Equal => {}
                }
            }
        }
        let mut size = vec![0usize; self.points.len()];
        for i in 0..self.points.len() as u32 {
            size[find(&mut parent, i) as usize] += 1;
        }
        let mut best: Option<u32> = None;
        for (root, &count) in size.iter().enumerate() {
            if count > 0 && best.is_none_or(|b| count > size[b as usize]) {
                best = Some(root as u32);
            }
        }
        let Some(best) = best else { return Vec::new() };
        (0..self.triangles.len() as u32)
            .filter(|&i| find(&mut parent, self.triangles[i as usize][0]) == best)
            .collect()
    }

    /// The points each point shares a triangle with.
    fn point_neighbours(&self) -> Vec<Vec<u32>> {
        let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); self.points.len()];
        for t in &self.triangles {
            for k in 0..3 {
                for other in [t[(k + 1) % 3], t[(k + 2) % 3]] {
                    let list = &mut neighbours[t[k] as usize];
                    if !list.contains(&other) {
                        list.push(other);
                    }
                }
            }
        }
        neighbours
    }

    /// Smooths the surface by moving points along the bi-Laplacian of the mesh: `iterations`
    /// times, each point by `lambda` times a step that comes from the Laplacian of its
    /// neighbours. Points not in `can_move`, or that would leave the box of the original
    /// points, stay. Returns whether it ran: it does not for four points or fewer.
    ///
    /// Upstream's `MeshEnergyOpt::optimizeSmooth`.
    pub fn smooth(
        &mut self,
        lambda: f32,
        iterations: usize,
        can_move: Option<&[bool]>,
        progress: &Progress,
    ) -> bool {
        progress.start().set_total(iterations as u64);
        if self.points.len() <= 4 {
            return false;
        }
        let neighbours = self.point_neighbours();
        let (mut low, mut high) = (self.points[0], self.points[0]);
        for p in &self.points {
            low = low.inf(p);
            high = high.sup(p);
        }
        tracing::info!("Optimizing mesh smooth:\n\t- lambda: {lambda}\n\t- niters: {iterations}");
        for i in 0..iterations {
            tracing::info!("Optimizing mesh smooth: iteration {i}");
            self.smooth_step(lambda, &neighbours, low, high, can_move);
            progress.add(1);
        }
        true
    }

    fn smooth_step(
        &mut self,
        lambda: f32,
        neighbours: &[Vec<u32>],
        low: Vector3<f64>,
        high: Vector3<f64>,
        can_move: Option<&[bool]>,
    ) {
        // A direction that is not a number is none: the point has no neighbours, or sits on
        // the mean of them.
        let unit_checked = |v: Vector3<f64>| -> bool {
            let d = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
            !(v / d).iter().any(|c| c.is_nan()) && !(d as f32).is_nan()
        };
        // The first Laplacian: the mean of the neighbours, less the point.
        let laplacian: Vec<Option<Vector3<f64>>> = (0..self.points.len())
            .into_par_iter()
            .map(|i| {
                let around = &neighbours[i];
                if around.is_empty() {
                    return None;
                }
                let sum = around
                    .iter()
                    .fold(Vector3::zeros(), |s, &n| s + self.points[n as usize]);
                let ln = sum / f64::from(around.len() as f32) - self.points[i];
                unit_checked(ln).then_some(ln)
            })
            .collect();
        let points = &self.points;
        let moved: Vec<Vector3<f64>> = (0..points.len())
            .into_par_iter()
            .map(|i| {
                let stay = points[i];
                if !can_move.is_none_or(|c| c[i]) || neighbours[i].is_empty() {
                    return stay;
                }
                // The second: the mean of the neighbours' Laplacians, less the point's own.
                // A neighbour without one stops the point.
                let mut sum = Vector3::zeros();
                for &n in &neighbours[i] {
                    match laplacian[n as usize] {
                        Some(l) => sum += l,
                        None => return stay,
                    }
                }
                let own = laplacian[i].unwrap_or_else(Vector3::zeros);
                let bi = sum / f64::from(neighbours[i].len() as f32) - own;
                if !unit_checked(bi) {
                    return stay;
                }
                // Weighted by the valences, in single precision as upstream.
                let mut weights = 0.0f32;
                for &n in &neighbours[i] {
                    let valence = neighbours[n as usize].len();
                    if valence > 0 {
                        weights += 1.0f32 / valence as f32;
                    }
                }
                let v = 1.0f32 + (1.0f32 / neighbours[i].len() as f32) * weights;
                let step = Vector3::zeros() - bi * f64::from(1.0f32 / v);
                if !unit_checked(step) {
                    return stay;
                }
                let p = stay + step * f64::from(lambda);
                if p.x > low.x
                    && p.y > low.y
                    && p.z > low.z
                    && p.x < high.x
                    && p.y < high.y
                    && p.z < high.z
                {
                    p
                } else {
                    stay
                }
            })
            .collect();
        self.points = moved;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_assimp_reads_them() {
        assert_eq!(assimp_float("1.5"), Some(1.5));
        assert_eq!(assimp_float("-0.25"), Some(-0.25));
        assert_eq!(assimp_float("+3"), Some(3.0));
        assert_eq!(assimp_float("2e2"), Some(200.0));
        assert_eq!(assimp_float("x"), None);
        // The integer and the fraction are rounded one at a time.
        let text = "123456.789";
        let direct: f32 = text.parse().unwrap();
        let split = 123456.0f32 + (0.789f64 as f32);
        assert_eq!(assimp_float(text), Some(split));
        assert!((direct - split).abs() <= f32::EPSILON * 123456.0);
    }

    fn square() -> Mesh {
        // Two triangles on a unit square.
        Mesh {
            points: vec![
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(1.0, 0.0, 0.0),
                Vector3::new(1.0, 1.0, 0.0),
                Vector3::new(0.0, 1.0, 0.0),
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        }
    }

    #[test]
    fn a_surface_with_a_border_says_so() {
        let mesh = square();
        // Every triangle has an edge on the border; the diagonal is shared.
        assert_eq!(mesh.surface_boundaries(false), Some(vec![true, true]));
        let locked = mesh.lock_surface_boundaries(0, false).unwrap();
        assert_eq!(locked, vec![false; 4]);
        let locked = mesh.lock_surface_boundaries(0, true).unwrap();
        assert_eq!(locked, vec![true; 4]);
    }

    #[test]
    fn a_closed_surface_has_no_border() {
        let mesh = Mesh {
            points: vec![Vector3::zeros(); 4],
            triangles: vec![[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]],
        };
        assert_eq!(mesh.surface_boundaries(false), None);
        assert_eq!(mesh.lock_surface_boundaries(2, false), None);
    }

    #[test]
    fn the_last_edge_group_counts_too() {
        // A single triangle: all three edges are borders, including the last one sorted.
        let mesh = Mesh {
            points: vec![Vector3::zeros(); 3],
            triangles: vec![[0, 1, 2]],
        };
        assert_eq!(
            mesh.lock_surface_boundaries(0, false).unwrap(),
            vec![false; 3]
        );
    }

    #[test]
    fn the_largest_piece_wins_and_ties_go_to_the_first() {
        let mesh = Mesh {
            points: vec![Vector3::zeros(); 7],
            triangles: vec![[0, 1, 2], [3, 4, 5], [4, 5, 6]],
        };
        assert_eq!(mesh.largest_component_triangles(), vec![1, 2]);
        let mesh = Mesh {
            points: vec![Vector3::zeros(); 6],
            triangles: vec![[0, 1, 2], [3, 4, 5]],
        };
        assert_eq!(mesh.largest_component_triangles(), vec![0]);
    }

    #[test]
    fn filters_clear_the_long_and_thin_triangles() {
        let mut mesh = square();
        mesh.points.push(Vector3::new(100.0, 0.0, 0.0));
        mesh.triangles.push([1, 4, 2]);
        let mut stay = vec![true; 3];
        mesh.filter_triangles_by_ratio(10.0, None, &mut stay);
        assert_eq!(stay, vec![true, true, false]);
        let mut stay = vec![true; 3];
        mesh.filter_large_edge_triangles(1.5, None, &mut stay);
        assert_eq!(stay, vec![true, true, false]);
        mesh.keep_triangles(&stay);
        assert_eq!(mesh.triangles.len(), 2);
    }

    #[test]
    fn smoothing_moves_a_bump_towards_its_neighbours() {
        // A fan around point 0, raised; the rim stays in a plane.
        let mut points = vec![Vector3::new(0.0, 0.0, 1.0)];
        for k in 0..6 {
            let a = f64::from(k) * std::f64::consts::PI / 3.0;
            points.push(Vector3::new(a.cos(), a.sin(), 0.0));
        }
        let triangles = (0..6)
            .map(|k| [0, 1 + k, 1 + (k + 1) % 6])
            .collect::<Vec<_>>();
        let mut mesh = Mesh { points, triangles };
        let rim: Vec<bool> = (0..7).map(|i| i == 0).collect();
        assert!(mesh.smooth(0.5, 3, Some(&rim), &Progress::new("")));
        assert!(mesh.points[0].z < 1.0);
        assert_eq!(mesh.points[1].z, 0.0);
    }

    #[test]
    fn a_tiny_mesh_is_not_smoothed() {
        let mut mesh = square();
        assert!(!mesh.smooth(1.0, 10, None, &Progress::new("")));
    }

    #[test]
    fn an_obj_is_read_and_written_as_assimp_does() {
        let dir = std::env::current_dir().unwrap().join("../../tmp/test-mesh");
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("in.obj");
        // The point 4 is where 2 is; the triangle 1 5 5 is no triangle; the quad is split;
        // point 6 is unused. Points are numbered by first use, and y and z are negated.
        std::fs::write(
            &input,
            "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 1 1 0\nv 9 9 9\nv 5 5 5\n\
             f 1 2 3\nf 1 5 5\nf 5 4 1 2\nf -1 -4 -5\n",
        )
        .unwrap();
        let mesh = Mesh::read_obj(&input).unwrap();
        assert_eq!(mesh.points.len(), 5);
        assert_eq!(mesh.points[2], Vector3::new(1.0, -1.0, 0.0));
        assert_eq!(mesh.points[4], Vector3::new(5.0, -5.0, -5.0));
        assert_eq!(
            mesh.triangles,
            vec![[0, 1, 2], [2, 3, 0], [2, 0, 1], [4, 3, 2]]
        );
        let output = dir.join("out.obj");
        mesh.write_obj(&output).unwrap();
        let again = Mesh::read_obj(&output).unwrap();
        assert_eq!(again.points, mesh.points);
        assert_eq!(again.triangles, mesh.triangles);
        std::fs::remove_file(&input).unwrap();
        std::fs::remove_file(&output).unwrap();
    }
}
