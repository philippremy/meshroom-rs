use super::*;
use crate::Mesh;
use nalgebra::Vector3;

/// A closed box of 12 triangles.
fn cube() -> TexturedMesh {
    let points = (0..8)
        .map(|i| Vector3::new(f64::from(i & 1), f64::from((i >> 1) & 1), f64::from(i >> 2)))
        .collect();
    let triangles = vec![
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ];
    let count = 12;
    TexturedMesh {
        mesh: Mesh { points, triangles },
        uvs: Vec::new(),
        triangle_uvs: vec![[0; 3]; count],
        triangle_atlas: vec![0; count],
        atlas_count: 0,
    }
}

#[test]
fn a_cube_is_cut_into_charts_inside_one_unit_square() {
    let mut mesh = cube();
    let charts = unwrap_charts(&mut mesh, 256, 2).expect("unwraps");
    assert!(charts >= 2);
    assert_eq!(mesh.atlas_count, 1);
    assert_eq!(mesh.triangle_uvs.len(), 12);
    assert!(
        mesh.uvs
            .iter()
            .all(|uv| (0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y))
    );
    // No triangle is flat or turned over in the flattening: all have the same sign.
    let signs: Vec<f64> = mesh
        .triangle_uvs
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.uvs[i as usize]);
            (b - a).perp(&(c - a))
        })
        .collect();
    assert!(signs.iter().all(|&s| s > 0.0) || signs.iter().all(|&s| s < 0.0));
}
