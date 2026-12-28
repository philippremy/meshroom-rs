//! Making a mesh from fewer points, by collapsing the edges that change its shape least.

use nalgebra::Vector3;

use crate::clean::remove_free_points;
use crate::mesher::Mesh;

/// How often the number of triangles is corrected to get the number of points wanted.
const PASSES: usize = 6;

/// The mesh with about `target` of its points, which stay where they are; it is returned as it
/// is if it has no more than that. Fewer are removed than asked for where removing more would
/// change how the surface is connected.
pub fn decimate(mesh: &Mesh, target: usize) -> Mesh {
    let (mesh, _) = remove_free_points(mesh);
    let count = mesh.points.len();
    if count <= target || mesh.triangles.is_empty() {
        return mesh;
    }
    // Single precision is enough for the errors, if the mesh is not far from the origin.
    let sum: Vector3<f64> = mesh.points.iter().sum();
    let middle = sum / count as f64;
    let positions: Vec<f32> = (mesh.points.iter())
        .flat_map(|p| <[f64; 3]>::from(p - middle).map(|v| v as f32))
        .collect();

    // Edges are collapsed until a number of triangles is left. How many points those have
    // depends on the mesh, so the number is corrected by what comes out.
    let ratio = mesh.triangles.len() as f64 / count as f64;
    let mut triangles = (target as f64 * ratio).round().max(1.0) as usize;
    let mut best: Option<Mesh> = None;
    let distance = |mesh: &Mesh| mesh.points.len().abs_diff(target);
    let mut collapsed = vec![0u32; mesh.triangles.len() * 3];
    for _ in 0..PASSES {
        let indices = mesh.triangles.as_flattened();
        let length = meshoptimizer::simplify(
            &mut collapsed,
            indices,
            indices.len(),
            &positions,
            count,
            3 * size_of::<f32>(),
            triangles * 3,
            f32::MAX,
            0,
            None,
        )
        .expect("the buffers have the sizes given and the triangles refer to points");
        let found = Mesh {
            points: mesh.points.clone(),
            triangles: collapsed[..length].as_chunks::<3>().0.to_vec(),
        };
        let (found, _) = remove_free_points(&found);
        let got = found.points.len();
        let stuck = length / 3 > triangles + triangles / 100 + 2;
        if best.as_ref().is_none_or(|b| distance(&found) < distance(b)) {
            best = Some(found);
        }
        let off = got.abs_diff(target);
        if off <= target / 1000 || (stuck && got > target) {
            break;
        }
        let step = ((off as f64 * ratio).round() as usize).max(1);
        triangles = if got > target {
            triangles.saturating_sub(step).max(1)
        } else {
            (triangles + step).min(mesh.triangles.len())
        };
    }
    best.expect("there is at least one pass")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sphere of rings, far from the origin.
    fn sphere(rings: u32, around: u32) -> (Mesh, Vector3<f64>) {
        let middle = Vector3::new(5e5, -3e5, 1e5);
        let mut points = vec![middle + Vector3::z(), middle - Vector3::z()];
        for i in 1..rings {
            let up = f64::from(i) * std::f64::consts::PI / f64::from(rings);
            for k in 0..around {
                let turn = f64::from(k) * std::f64::consts::TAU / f64::from(around);
                points.push(
                    middle + Vector3::new(up.sin() * turn.cos(), up.sin() * turn.sin(), up.cos()),
                );
            }
        }
        let at = |ring: u32, k: u32| 2 + (ring - 1) * around + k % around;
        let mut triangles = Vec::new();
        for k in 0..around {
            triangles.push([0, at(1, k), at(1, k + 1)]);
            triangles.push([1, at(rings - 1, k + 1), at(rings - 1, k)]);
            for ring in 1..rings - 1 {
                triangles.push([at(ring, k), at(ring + 1, k), at(ring + 1, k + 1)]);
                triangles.push([at(ring, k), at(ring + 1, k + 1), at(ring, k + 1)]);
            }
        }
        (Mesh { points, triangles }, middle)
    }

    #[test]
    fn a_sphere_keeps_its_shape_with_a_tenth_of_its_points() {
        let (mesh, middle) = sphere(60, 100);
        let target = mesh.points.len() / 10;
        let small = decimate(&mesh, target);
        assert!(
            small.points.len().abs_diff(target) <= 2,
            "{} of {target}",
            small.points.len()
        );
        // A closed surface: every edge has two triangles, so F = 2 V - 4.
        assert_eq!(small.triangles.len(), 2 * small.points.len() - 4);
        for t in &small.triangles {
            let [a, b, c] = t.map(|i| small.points[i as usize] - middle);
            let center = (a + b + c) / 3.0;
            assert!(center.norm() > 0.97, "{}", center.norm());
            assert!((b - a).cross(&(c - a)).dot(&center) > 0.0, "turned over");
        }
    }

    #[test]
    fn a_mesh_with_few_enough_points_stays() {
        let (mesh, _) = sphere(5, 6);
        let same = decimate(&mesh, mesh.points.len());
        assert_eq!(same.points, mesh.points);
        assert_eq!(same.triangles, mesh.triangles);
    }
}
