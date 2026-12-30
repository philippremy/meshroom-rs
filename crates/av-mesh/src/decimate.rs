//! Making a mesh from fewer points, by collapsing the edges that change its shape least.

use nalgebra::Vector3;

use crate::clean::remove_free_points;
use crate::mesh::Mesh;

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
    let positions = centered(&mesh);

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

/// The mesh with as few points as keep its surface within `error` of where it was, in the unit of
/// the points.
pub fn decimate_within(mesh: &Mesh, error: f64) -> Mesh {
    let (mesh, _) = remove_free_points(mesh);
    if mesh.triangles.is_empty() || error <= 0.0 {
        return mesh;
    }
    let positions = centered(&mesh);
    let indices = mesh.triangles.as_flattened();
    let mut collapsed = vec![0u32; indices.len()];
    let length = meshoptimizer::simplify(
        &mut collapsed,
        indices,
        indices.len(),
        &positions,
        mesh.points.len(),
        3 * size_of::<f32>(),
        0,
        error as f32,
        meshoptimizer::SIMPLIFY_ERROR_ABSOLUTE,
        None,
    )
    .expect("the buffers have the sizes given and the triangles refer to points");
    let found = Mesh {
        points: mesh.points,
        triangles: collapsed[..length].as_chunks::<3>().0.to_vec(),
    };
    remove_free_points(&found).0
}

/// The points around the origin. Single precision is enough for the errors, if the mesh is not
/// far from it.
fn centered(mesh: &Mesh) -> Vec<f32> {
    let sum: Vector3<f64> = mesh.points.iter().sum();
    let middle = sum / mesh.points.len() as f64;
    (mesh.points.iter())
        .flat_map(|p| <[f64; 3]>::from(p - middle).map(|v| v as f32))
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/decimate.rs"]
mod tests;
