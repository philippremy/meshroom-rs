//! Repairing points where the mesh is not a surface: upstream's `MeshClean`.
//!
//! The triangles around a point should form one fan (a closed cycle, or an open path along a
//! border). Where they form several, or leave some alone, the point is split: a copy with the
//! same coordinates takes each fan but one.

use std::collections::{BTreeSet, HashMap, VecDeque};

use crate::mesher::Mesh;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("triangle {triangle} does not have point {point}")]
    NotInTriangle { triangle: u32, point: u32 },
    #[error("triangle {triangle} has point {point} twice, or is degenerate")]
    Degenerate { triangle: u32, point: u32 },
}

/// A triangle in a fan around a point, and the two other points of it in the order the fan
/// walks.
#[derive(Debug, Clone, Copy)]
struct Part {
    triangle: u32,
    ends: [u32; 2],
}

/// The mesh and what finding the fans needs: for each point its triangles, and for each edge
/// the triangles on it.
pub struct Cleaner {
    pub mesh: Mesh,
    point_triangles: Vec<Vec<u32>>,
    edges: HashMap<(u32, u32), Vec<u32>>,
    /// For each point added by cleaning, the original point it is a copy of.
    pub new_points_old_point: Vec<u32>,
    initial_points: usize,
}

fn edge_key(a: u32, b: u32) -> (u32, u32) {
    (a.max(b), a.min(b))
}

impl Cleaner {
    pub fn new(mesh: Mesh) -> Self {
        let mut point_triangles = vec![Vec::new(); mesh.points.len()];
        let mut edges: HashMap<(u32, u32), Vec<u32>> =
            HashMap::with_capacity(mesh.triangles.len() * 2);
        for (i, t) in mesh.triangles.iter().enumerate() {
            for &p in t {
                point_triangles[p as usize].push(i as u32);
            }
            for k in 0..3 {
                edges
                    .entry(edge_key(t[k], t[(k + 1) % 3]))
                    .or_default()
                    .push(i as u32);
            }
        }
        let initial_points = mesh.points.len();
        Self {
            mesh,
            point_triangles,
            edges,
            new_points_old_point: Vec::new(),
            initial_points,
        }
    }

    /// The two points of a triangle other than `point`.
    fn others(&self, triangle: u32, point: u32) -> Result<[u32; 2], Error> {
        let t = self.mesh.triangles[triangle as usize];
        let others: Vec<u32> = t.iter().copied().filter(|&p| p != point).collect();
        match others.as_slice() {
            [a, b] => Ok([*a, *b]),
            _ => Err(Error::NotInTriangle { triangle, point }),
        }
    }

    fn index_in(&self, triangle: u32, point: u32) -> Result<usize, Error> {
        self.mesh.triangles[triangle as usize]
            .iter()
            .position(|&p| p == point)
            .ok_or(Error::NotInTriangle { triangle, point })
    }

    /// Whether two triangles on the edge `(a, b)` walk it in opposite directions.
    fn same_oriented(&self, t1: u32, t2: u32, a: u32, b: u32) -> Result<bool, Error> {
        let orientation = |t: u32| -> Result<usize, Error> {
            Ok((self.index_in(t, b)? + (3 - self.index_in(t, a)?)) % 3)
        };
        Ok(orientation(t1)? != orientation(t2)?)
    }

    /// The first triangle on the edge `(point, other)` still to process and oriented with
    /// `from`.
    fn next_triangle(
        &self,
        todo: &BTreeSet<u32>,
        point: u32,
        other: u32,
        from: u32,
    ) -> Result<Option<u32>, Error> {
        if let Some(triangles) = self.edges.get(&edge_key(point, other)) {
            for &next in triangles {
                if todo.contains(&next) && self.same_oriented(from, next, point, other)? {
                    return Ok(Some(next));
                }
            }
        }
        Ok(None)
    }

    /// The triangles of `todo` joined edge to edge around `point`, starting from the one with
    /// the highest index; they leave `todo`.
    fn create_path(&self, todo: &mut BTreeSet<u32>, point: u32) -> Result<VecDeque<Part>, Error> {
        let mut path = VecDeque::new();
        let Some(&first) = todo.iter().next_back() else {
            return Ok(path);
        };
        let [x, y] = self.others(first, point)?;
        path.push_back(Part {
            triangle: first,
            ends: [x, y],
        });

        // Forwards: from the last part's second point.
        loop {
            let last = *path.back().expect("not empty");
            todo.remove(&last.triangle);
            let Some(next) = self.next_triangle(todo, point, last.ends[1], last.triangle)? else {
                break;
            };
            let [x, y] = self.others(next, point)?;
            if x == y {
                return Err(Error::Degenerate {
                    triangle: next,
                    point,
                });
            }
            // The edge it shares with the last part is the one that comes first.
            let ends = if last.ends[1] == x { [x, y] } else { [y, x] };
            path.push_back(Part {
                triangle: next,
                ends,
            });
        }
        // Backwards: from the first part's first point.
        loop {
            let first = *path.front().expect("not empty");
            todo.remove(&first.triangle);
            let Some(next) = self.next_triangle(todo, point, first.ends[0], first.triangle)? else {
                break;
            };
            let [x, y] = self.others(next, point)?;
            if x == y {
                return Err(Error::Degenerate {
                    triangle: next,
                    point,
                });
            }
            let ends = if first.ends[0] == x { [y, x] } else { [x, y] };
            path.push_front(Part {
                triangle: next,
                ends,
            });
        }
        Ok(path)
    }

    /// Takes the first cycle out of a path, returning it; what is left stays in `path`. Without
    /// a cycle, the whole path is returned and `path` is emptied.
    fn remove_cycle(path: &mut Vec<Part>) -> Vec<Part> {
        let mut out: Vec<Part> = Vec::with_capacity(path.len());
        if path.is_empty() {
            return out;
        }
        out.push(path[0]);
        let mut i = 1;
        let mut previous: Option<usize> = None;
        while i < path.len() && previous.is_none() {
            out.push(path[i]);
            let last = out[out.len() - 1].ends[1];
            for (j, part) in out[..out.len() - 1].iter().enumerate() {
                if part.ends[0] == last {
                    previous = Some(j);
                }
            }
            if previous.is_none() {
                i += 1;
            }
        }
        match previous {
            Some(first) => {
                out.drain(..first);
                path.drain(first..=i);
            }
            None => path.clear(),
        }
        out
    }

    /// Gives the triangles to a new point, a copy of `point`.
    fn deploy(&mut self, point: u32, triangles: &[u32]) -> u32 {
        let new = self.mesh.points.len() as u32;
        self.mesh.points.push(self.mesh.points[point as usize]);
        let mut original = point;
        while original as usize >= self.initial_points {
            original = self.new_points_old_point[original as usize - self.initial_points];
        }
        self.new_points_old_point.push(original);
        let mut sorted = triangles.to_vec();
        sorted.sort_unstable();
        self.point_triangles.push(sorted);

        // The triangles leave the old point's edges, and take the new point's.
        for &t in triangles {
            let others = self.others(t, point).expect("a triangle of the point");
            for other in others {
                if let Some(list) = self.edges.get_mut(&edge_key(point, other)) {
                    list.retain(|&x| x != t);
                }
            }
        }
        for &t in triangles {
            for p in &mut self.mesh.triangles[t as usize] {
                if *p == point {
                    *p = new;
                }
            }
        }
        let mut added: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for &t in triangles {
            let others = self.others(t, new).expect("a triangle of the new point");
            for other in others {
                added.entry(edge_key(new, other)).or_default().push(t);
            }
        }
        for (key, mut list) in added {
            list.sort_unstable();
            self.edges.insert(key, list);
        }
        new
    }

    /// Splits a point so that each fan around it has a point of its own. Returns how many
    /// points were added.
    fn deploy_all(&mut self, point: u32) -> Result<usize, Error> {
        if self.point_triangles[point as usize].is_empty() {
            return Ok(0);
        }
        let mut todo: BTreeSet<u32> = self.point_triangles[point as usize]
            .iter()
            .copied()
            .collect();
        let path = self.create_path(&mut todo, point)?;
        let mut path: Vec<Part> = path.into();
        let mut added = 0;

        // Triangles that are not joined to the path go to one new point together.
        if !todo.is_empty() {
            let leftover: Vec<u32> = todo.iter().copied().collect();
            self.deploy(point, &leftover);
            added += 1;
        }
        // Every cycle but the last part goes to a point of its own.
        while !path.is_empty() {
            let fan = Self::remove_cycle(&mut path);
            if !path.is_empty() {
                let triangles: Vec<u32> = fan.iter().map(|p| p.triangle).collect();
                self.deploy(point, &triangles);
                added += 1;
            } else {
                let mut triangles: Vec<u32> = fan.iter().map(|p| p.triangle).collect();
                triangles.sort_unstable();
                self.point_triangles[point as usize] = triangles;
            }
        }
        Ok(added)
    }

    /// One pass over the points there were at its start; returns the number of points added.
    fn clean_pass(&mut self) -> Result<usize, Error> {
        let before = self.mesh.points.len();
        let mut wrong = 0;
        for point in 0..before {
            if self.deploy_all(point as u32)? > 0 {
                wrong += 1;
            }
        }
        tracing::info!(
            "cleanMesh: {wrong} wrong points, {} new points",
            self.mesh.points.len() - before
        );
        Ok(self.mesh.points.len() - before)
    }

    /// Passes until none adds a point, or `max_iterations`.
    pub fn clean(&mut self, max_iterations: usize) -> Result<usize, Error> {
        let mut added = 1;
        for _ in 0..max_iterations {
            if added == 0 {
                break;
            }
            added = self.clean_pass()?;
        }
        Ok(added)
    }
}

/// The mesh without the points no triangle uses, and where each old point went (`None` if
/// removed). Points keep their order.
pub fn remove_free_points(mesh: &Mesh) -> (Mesh, Vec<Option<u32>>) {
    let mut map: Vec<Option<u32>> = vec![None; mesh.points.len()];
    for t in &mesh.triangles {
        for &p in t {
            map[p as usize] = Some(0);
        }
    }
    let mut next = 0u32;
    let mut points = Vec::new();
    for (i, slot) in map.iter_mut().enumerate() {
        if slot.is_some() {
            *slot = Some(next);
            next += 1;
            points.push(mesh.points[i]);
        }
    }
    let triangles = mesh
        .triangles
        .iter()
        .map(|t| t.map(|p| map[p as usize].expect("used")))
        .collect();
    (Mesh { points, triangles }, map)
}

/// Upstream's `meshPostProcessing` as meshing uses it: free points removed, points where the
/// surface is not a manifold split, and each point's views follow. The smoothing it can do is
/// off by default and has no option in `meshing`.
pub fn post_process(mesh: &Mesh, points_cams: &[Vec<u32>]) -> Result<(Mesh, Vec<Vec<u32>>), Error> {
    tracing::info!("Mesh post-processing.");
    let (cleaned, map) = remove_free_points(mesh);
    let mut cams: Vec<Vec<u32>> = vec![Vec::new(); cleaned.points.len()];
    for (old, new) in map.iter().enumerate() {
        if let Some(new) = new {
            cams[*new as usize].clone_from(&points_cams[old]);
        }
    }
    tracing::info!("Mesh Cleaning.");
    let mut cleaner = Cleaner::new(cleaned);
    cleaner.clean(10)?;
    for &old in &cleaner.new_points_old_point {
        cams.push(cams[old as usize].clone());
    }
    tracing::info!("Mesh post-processing done.");
    Ok((cleaner.mesh, cams))
}

impl Mesh {
    /// As an OBJ file. Meshroom's frame has y and z the other way round, so upstream writes
    /// the points as `(x, -y, -z)`. Assimp's exporter numbers the points by their first use
    /// in the triangles and leaves out those no triangle uses; so does this.
    pub fn write_obj(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut order = vec![u32::MAX; self.points.len()];
        let mut used: Vec<u32> = Vec::with_capacity(self.points.len());
        let triangles: Vec<[u32; 3]> = self
            .triangles
            .iter()
            .map(|t| {
                t.map(|p| {
                    if order[p as usize] == u32::MAX {
                        order[p as usize] = used.len() as u32;
                        used.push(p);
                    }
                    order[p as usize]
                })
            })
            .collect();
        let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
        writeln!(out, "# File produced by AliceVision (Rust)")?;
        writeln!(out)?;
        writeln!(out, "o ")?;
        for &i in &used {
            let p = self.points[i as usize];
            writeln!(
                out,
                "v {} {} {}",
                crate::format_g9(p.x as f32),
                crate::format_g9(-p.y as f32),
                crate::format_g9(-p.z as f32)
            )?;
        }
        writeln!(out, "# {} vertices", used.len())?;
        writeln!(out)?;
        for t in &triangles {
            writeln!(out, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1)?;
        }
        writeln!(out, "# {} faces", triangles.len())?;
        out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nalgebra::Vector3;

    fn mesh(points: usize, triangles: &[[u32; 3]]) -> Mesh {
        Mesh {
            points: (0..points)
                .map(|i| Vector3::new(i as f64, 0.0, 0.0))
                .collect(),
            triangles: triangles.to_vec(),
        }
    }

    #[test]
    fn a_fan_of_one_piece_is_left_alone() {
        // A cube-corner like fan around point 0: closed cycle of three triangles.
        let m = mesh(4, &[[0, 1, 2], [0, 2, 3], [0, 3, 1]]);
        let mut cleaner = Cleaner::new(m);
        assert_eq!(cleaner.clean(10).unwrap(), 0);
        assert_eq!(cleaner.mesh.points.len(), 4);
    }

    #[test]
    fn two_fans_meeting_at_a_point_are_split() {
        // Two triangles that share only point 0.
        let m = mesh(5, &[[0, 1, 2], [0, 3, 4]]);
        let mut cleaner = Cleaner::new(m);
        cleaner.clean(10).unwrap();
        assert_eq!(cleaner.mesh.points.len(), 6);
        let a = cleaner.mesh.triangles[0];
        let b = cleaner.mesh.triangles[1];
        assert_ne!(a[0], b[0]);
        assert_eq!(cleaner.new_points_old_point, vec![0]);
    }

    #[test]
    fn free_points_are_removed() {
        let m = mesh(5, &[[0, 2, 4]]);
        let (cleaned, map) = remove_free_points(&m);
        assert_eq!(cleaned.points.len(), 3);
        assert_eq!(map, vec![Some(0), None, Some(1), None, Some(2)]);
        assert_eq!(cleaned.triangles, vec![[0, 1, 2]]);
    }
}
