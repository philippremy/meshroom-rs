//! Meshing laser scans: thinning their points out, dividing the space into regions that are
//! meshed on their own, and putting the regions' meshes together.

use std::collections::HashMap;

use nalgebra::Vector3;

use crate::mesher::Mesh;

/// Which points to keep so that no two are closer than `spacing`. Of points too close to each
/// other the one with the least distance to its scanner stays, as it was measured best.
///
/// Upstream drops every point that has any neighbour nearer to the scanner, even one that is
/// dropped itself. Of a surface scanned more densely than `spacing` that leaves next to nothing.
pub fn thin(points: &[Vector3<f64>], distances: &[f64], spacing: f64) -> Vec<bool> {
    assert_eq!(points.len(), distances.len());
    if spacing <= 0.0 {
        return vec![true; points.len()];
    }
    let mut order: Vec<u32> = (0..points.len() as u32).collect();
    let distance = |i: &u32| distances[*i as usize];
    order.sort_unstable_by(|a, b| distance(a).total_cmp(&distance(b)).then(a.cmp(b)));

    // The points kept, by cubes as wide as the spacing: those too close to a point are in its
    // cube or the ones around it. Each cube's points are a list through `next`.
    const END: u32 = u32::MAX;
    // Cubes far from each other may share a list, which only makes it longer.
    let bits = points.len().next_power_of_two().ilog2().max(4) + 1;
    let slot = |cube: [i64; 3]| {
        let key = cube.iter().fold(0u64, |key, &c| {
            (key.rotate_left(21) ^ c as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        });
        (key >> (64 - bits)) as usize
    };
    let mut cubes = vec![END; 1 << bits];
    let mut next = vec![END; points.len()];
    let mut keep = vec![false; points.len()];
    for i in order {
        let p = points[i as usize];
        let cube = <[f64; 3]>::from(p).map(|v| (v / spacing).floor() as i64);
        let crowded = (0..27).any(|k| {
            // The point's own cube first: that is where most points find a neighbour.
            let k = (k + 13) % 27;
            let around = [k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1];
            let mut at = cubes[slot(std::array::from_fn(|a| cube[a] + around[a]))];
            while at != END {
                if (points[at as usize] - p).norm_squared() < spacing * spacing {
                    return true;
                }
                at = next[at as usize];
            }
            false
        });
        if !crowded {
            keep[i as usize] = true;
            next[i as usize] = std::mem::replace(&mut cubes[slot(cube)], i);
        }
    }
    keep
}

/// A part of the space, between two corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub min: Vector3<f64>,
    pub max: Vector3<f64>,
}

/// Regions are not divided further below this size, in metres.
const SMALLEST_REGION: f64 = 2.0;

impl Region {
    /// The smallest region around the points.
    pub fn around(points: impl IntoIterator<Item = Vector3<f64>>) -> Option<Self> {
        points.into_iter().fold(None, |region, p| {
            let region = region.unwrap_or(Self { min: p, max: p });
            Some(Self {
                min: region.min.inf(&p),
                max: region.max.sup(&p),
            })
        })
    }

    pub fn contains(&self, p: &Vector3<f64>) -> bool {
        (0..3).all(|a| p[a] >= self.min[a] && p[a] <= self.max[a])
    }

    pub fn grown(&self, border: f64) -> Self {
        Self {
            min: self.min.add_scalar(-border),
            max: self.max.add_scalar(border),
        }
    }

    /// Divides the region into parts with less than `most` of the points each, as an octree
    /// would, unless they are too small to be divided. Parts without points are left out.
    pub fn divide(&self, points: &[Vector3<f64>], most: usize) -> Vec<Self> {
        let inside: Vec<u32> = (0..points.len() as u32)
            .filter(|&i| self.contains(&points[i as usize]))
            .collect();
        let mut parts = Vec::new();
        self.divide_into(points, inside, most, &mut parts);
        parts
    }

    fn divide_into(
        &self,
        points: &[Vector3<f64>],
        inside: Vec<u32>,
        most: usize,
        parts: &mut Vec<Self>,
    ) {
        if inside.is_empty() {
            return;
        }
        if inside.len() < most || (self.max - self.min).max() <= SMALLEST_REGION {
            parts.push(*self);
            return;
        }
        let middle = (self.min + self.max) * 0.5;
        for part in 0..8 {
            let upper = [part & 4 != 0, part & 2 != 0, part & 1 != 0];
            let pick = |upper_value: &Vector3<f64>, lower_value: &Vector3<f64>| {
                Vector3::from_fn(|a, _| (if upper[a] { upper_value } else { lower_value })[a])
            };
            let part = Self {
                min: pick(&middle, &self.min),
                max: pick(&self.max, &middle),
            };
            let inside = (inside.iter().copied())
                .filter(|&i| part.contains(&points[i as usize]))
                .collect();
            part.divide_into(points, inside, most, parts);
        }
    }
}

/// Puts meshes together that share some of their points and triangles.
#[derive(Debug, Default)]
pub struct Merger {
    mesh: Mesh,
    points: HashMap<[u64; 3], u32>,
    triangles: std::collections::HashSet<[u32; 3]>,
}

impl Merger {
    /// Adds what of `mesh` is not there yet: points at exactly the same place are one point.
    pub fn add(&mut self, mesh: &Mesh) {
        let indices: Vec<u32> = (mesh.points.iter())
            .map(|&p| {
                // Adding zero makes one zero of the two there are.
                let key = <[f64; 3]>::from(p).map(|v| (v + 0.0).to_bits());
                *self.points.entry(key).or_insert_with(|| {
                    self.mesh.points.push(p);
                    self.mesh.points.len() as u32 - 1
                })
            })
            .collect();
        for triangle in &mesh.triangles {
            let mut key = triangle.map(|i| indices[i as usize]);
            // A triangle is the same whichever of its points comes first.
            let least = (0..3).min_by_key(|&k| key[k]).expect("there are three");
            key.rotate_left(least);
            if self.triangles.insert(key) {
                self.mesh.triangles.push(key);
            }
        }
    }

    pub fn into_mesh(self) -> Mesh {
        self.mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall one metre from the scanner, with a point every millimetre.
    fn wall() -> (Vec<Vector3<f64>>, Vec<f64>) {
        let points: Vec<_> = (0..300 * 300)
            .map(|i| {
                Vector3::new(
                    1.0,
                    f64::from(i % 300) * 0.001,
                    f64::from(i / 300) * 0.001 - 0.1,
                )
            })
            .collect();
        let distances = points.iter().map(|p| p.norm()).collect();
        (points, distances)
    }

    #[test]
    fn a_dense_wall_is_thinned_evenly() {
        let (points, distances) = wall();
        let keep = thin(&points, &distances, 0.01);
        let kept: Vec<_> = (points.iter().zip(&keep))
            .filter_map(|(p, k)| k.then_some(*p))
            .collect();
        for (i, a) in kept.iter().enumerate() {
            assert!(kept[..i].iter().all(|b| (a - b).norm() >= 0.01));
        }
        // No holes: every point has one that was kept close by.
        for p in points.iter().step_by(37) {
            assert!(kept.iter().any(|k| (p - k).norm() < 0.01));
        }
        assert_eq!(thin(&points, &distances, 0.0), vec![true; points.len()]);
    }

    #[test]
    fn the_point_nearer_to_its_scanner_stays() {
        let points = [Vector3::zeros(), Vector3::new(0.005, 0.0, 0.0)];
        assert_eq!(thin(&points, &[3.0, 2.0], 0.01), [false, true]);
        assert_eq!(thin(&points, &[2.0, 3.0], 0.01), [true, false]);
        assert_eq!(thin(&points, &[2.0, 3.0], 0.005), [true, true]);
    }

    #[test]
    fn regions_hold_few_enough_points() {
        let points: Vec<_> = (0..20 * 20 * 4)
            .map(|i| {
                Vector3::new(
                    f64::from(i % 20),
                    f64::from(i / 20 % 20),
                    f64::from(i / 400),
                )
            })
            .collect();
        let all = Region::around(points.iter().copied()).unwrap();
        assert_eq!(all.max, Vector3::new(19.0, 19.0, 3.0));
        assert_eq!(all.divide(&points, usize::MAX), [all]);
        let parts = all.divide(&points, 300);
        assert!(parts.len() > 4);
        for part in &parts {
            assert!(points.iter().filter(|p| part.contains(p)).count() < 300);
        }
        for p in &points {
            assert!(parts.iter().any(|part| part.contains(p)));
        }
        // Too small to divide, however many points there are.
        let small = Region::around([Vector3::zeros(), Vector3::repeat(1.0)]).unwrap();
        assert_eq!(small.divide(&[Vector3::zeros(); 50], 10), [small]);
        assert!(Region::around([]).is_none());
    }

    #[test]
    fn shared_points_and_triangles_are_merged() {
        let point = |x: f64, y: f64| Vector3::new(x, y, 0.0);
        let mut merger = Merger::default();
        merger.add(&Mesh {
            points: vec![point(0.0, 0.0), point(1.0, 0.0), point(0.0, 1.0)],
            triangles: vec![[0, 1, 2]],
        });
        merger.add(&Mesh {
            points: vec![
                point(1.0, 1.0),
                point(0.0, 1.0),
                point(-0.0, 0.0),
                point(1.0, 0.0),
            ],
            triangles: vec![[1, 2, 3], [3, 0, 1]],
        });
        let mesh = merger.into_mesh();
        assert_eq!(mesh.points.len(), 4);
        assert_eq!(mesh.triangles, [[0, 1, 2], [1, 3, 2]]);
    }
}
