//! Subdividing a mesh until it is about as dense as the reference points: upstream's
//! `Mesh::subdivideMesh`.

use std::collections::BTreeMap;

use nalgebra::{Vector2, Vector3};

use crate::textured::TexturedMesh;
use crate::visibility::PointTree;

/// An edge of a triangle to cut, by the corners' places in the triangle.
#[derive(Clone, Copy)]
struct Cut {
    a: usize,
    b: usize,
    point: u32,
}

/// Cuts the edges whose length is more than a bit over twice the reference points' spacing
/// near them, in the triangles beside them, until fewer than eleven triangles are cut or the
/// mesh has `ratio` times as many points as the reference. The number of triangles cut.
pub fn subdivide(
    mesh: &mut TexturedMesh,
    reference: &[Vector3<f64>],
    ratio: f32,
) -> Result<usize, crate::TreeError> {
    let target = (reference.len() as f32 * ratio) as i64;
    tracing::info!("nb pts init: {}", mesh.mesh.points.len());
    tracing::info!("nb tris init: {}", mesh.mesh.triangles.len());
    tracing::info!("nb points in refMesh: {}", reference.len());
    tracing::info!("targetNbPts: {target}");
    let tree = PointTree::new(reference)?;
    let mut total = 0;
    while (mesh.mesh.points.len() as i64) < target {
        // Half the length, with a margin so that no more points than the reference are made.
        let cut = once(mesh, &tree, f64::from(0.45f32));
        total += cut;
        if cut <= 10 {
            break;
        }
    }
    if total == 0 {
        tracing::info!("No subdivision needed.");
    } else {
        tracing::info!("Nb points after subdivision: {}", mesh.mesh.points.len());
        tracing::info!("Nb tris after subdivision: {}", mesh.mesh.triangles.len());
    }
    Ok(total)
}

fn once(mesh: &mut TexturedMesh, tree: &PointTree, length_ratio: f64) -> usize {
    // The edges, each with the triangles on it, by the points they join.
    let mut keyed: Vec<(u32, u32, u32)> = Vec::with_capacity(mesh.mesh.triangles.len() * 3);
    for (t, &[a, b, c]) in mesh.mesh.triangles.iter().enumerate() {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            keyed.push((p.min(q), p.max(q), t as u32));
        }
    }
    keyed.sort_unstable();

    let mut points = mesh.mesh.points.clone();
    let mut cuts: BTreeMap<usize, Vec<Cut>> = BTreeMap::new();
    let mut start = 0;
    while start < keyed.len() {
        let (a, b, _) = keyed[start];
        let end = start
            + keyed[start..]
                .iter()
                .take_while(|&&(x, y, _)| (x, y) == (a, b))
                .count();
        let (pa, pb) = (mesh.mesh.points[a as usize], mesh.mesh.points[b as usize]);
        let local = local_edge_length(tree, &pa, &pb);
        let length = (pa - pb).norm();
        if local.is_some_and(|local| local > 0.0 && length * length_ratio > local) {
            let new = points.len() as u32;
            points.push((pa + pb) * 0.5);
            for &(_, _, t) in &keyed[start..end] {
                let corners = mesh.mesh.triangles[t as usize];
                let place = |p: u32| corners.iter().position(|&c| c == p).unwrap_or(3);
                let (mut from, mut to) = (place(a), place(b));
                // From a corner to the next one.
                if to != (from + 1) % 3 {
                    from = to;
                    to = (from + 1) % 3;
                }
                cuts.entry(t as usize).or_default().push(Cut {
                    a: from,
                    b: to,
                    point: new,
                });
            }
        }
        start = end;
    }
    tracing::info!("\t- # triangles to subdivide: {}", cuts.len());
    tracing::info!(
        "\t- # pts to add: {}",
        points.len() - mesh.mesh.points.len()
    );

    let mut triangles = Vec::with_capacity(mesh.mesh.triangles.len() + 3 * cuts.len());
    let mut triangle_uvs = Vec::with_capacity(triangles.capacity());
    let mut triangle_atlas = Vec::with_capacity(triangles.capacity());
    let mut uvs = mesh.uvs.clone();
    for t in 0..mesh.mesh.triangles.len() {
        match cuts.get_mut(&t) {
            Some(edges) => {
                order(edges);
                split(mesh, t, edges, &mut triangles, &mut triangle_uvs, &mut uvs);
                triangle_atlas.resize(triangles.len(), mesh.triangle_atlas[t]);
            }
            None => {
                triangles.push(mesh.mesh.triangles[t]);
                triangle_uvs.push(mesh.triangle_uvs[t]);
                triangle_atlas.push(mesh.triangle_atlas[t]);
            }
        }
    }
    let count = cuts.len();
    mesh.mesh.points = points;
    mesh.mesh.triangles = triangles;
    mesh.triangle_uvs = triangle_uvs;
    mesh.triangle_atlas = triangle_atlas;
    mesh.uvs = uvs;
    count
}

/// The mean distance to the three nearest other reference points, around both ends of an edge.
fn local_edge_length(tree: &PointTree, a: &Vector3<f64>, b: &Vector3<f64>) -> Option<f64> {
    let near_a = tree.nearest_n(a, 4);
    let near_b = tree.nearest_n(b, 4);
    if near_a.is_empty() || near_b.is_empty() {
        return None;
    }
    // The nearest one is skipped: it is the point itself, if the mesh was made from them.
    let (sum, count) = near_a
        .iter()
        .skip(1)
        .chain(near_b.iter().skip(1))
        .fold((0.0, 0), |(sum, count), &(_, d)| {
            (sum + d.sqrt(), count + 1)
        });
    Some(sum / f64::from(count))
}

/// Puts the cuts of a triangle in the order of its corners: the first from A to B, the next
/// from B to C, the last from C to A. Upstream sorts them with a comparison that has no order
/// for three cuts, which mixes up which new point goes on which edge.
fn order(edges: &mut [Cut]) {
    match edges.len() {
        2 if edges[0].b != edges[1].a => edges.swap(0, 1),
        3 => edges.sort_by_key(|e| e.a),
        _ => {}
    }
}

/// The triangle `t` in two, three or four triangles, by its cuts.
fn split(
    mesh: &TexturedMesh,
    t: usize,
    edges: &[Cut],
    triangles: &mut Vec<[u32; 3]>,
    triangle_uvs: &mut Vec<[u32; 3]>,
    uvs: &mut Vec<Vector2<f64>>,
) {
    let corners = mesh.mesh.triangles[t];
    let corner_uvs = mesh.triangle_uvs[t];
    let (a, b) = (edges[0].a, edges[0].b);
    let c = (b + 1) % 3;
    let (ia, ib, ic) = (corners[a], corners[b], corners[c]);
    let (ua, ub, uc) = (corner_uvs[a], corner_uvs[b], corner_uvs[c]);
    let middle = |uvs: &mut Vec<Vector2<f64>>, p: u32, q: u32| {
        let uv = (uvs[p as usize] + uvs[q as usize]) / 2.0;
        uvs.push(uv);
        (uvs.len() - 1) as u32
    };
    match edges.len() {
        1 => {
            let n = edges[0].point;
            let un = middle(uvs, ua, ub);
            triangles.extend([[ia, n, ic], [n, ib, ic]]);
            triangle_uvs.extend([[ua, un, uc], [un, ub, uc]]);
        }
        2 => {
            let (n1, n2) = (edges[0].point, edges[1].point);
            let u1 = middle(uvs, ua, ub);
            let u2 = middle(uvs, ub, uc);
            triangles.extend([[ia, n1, n2], [n1, ib, n2], [n2, ic, ia]]);
            triangle_uvs.extend([[ua, u1, u2], [u1, ub, u2], [u2, uc, ua]]);
        }
        3 => {
            let (n1, n2, n3) = (edges[0].point, edges[1].point, edges[2].point);
            let u1 = middle(uvs, ua, ub);
            let u2 = middle(uvs, ub, uc);
            let u3 = middle(uvs, uc, ua);
            triangles.extend([[ia, n1, n3], [n1, ib, n2], [n2, ic, n3], [n1, n2, n3]]);
            triangle_uvs.extend([[ua, u1, u3], [u1, ub, u2], [u2, uc, u3], [u1, u2, u3]]);
        }
        _ => unreachable!("a triangle has three edges"),
    }
}

#[cfg(test)]
#[path = "../tests/unit/subdivide.rs"]
mod tests;
