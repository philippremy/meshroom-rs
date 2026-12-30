use super::*;
use crate::mesh::Mesh;

fn square() -> TexturedMesh {
    TexturedMesh {
        mesh: Mesh {
            points: vec![
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(4.0, 0.0, 0.0),
                Vector3::new(4.0, 4.0, 0.0),
                Vector3::new(0.0, 4.0, 0.0),
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        },
        uvs: vec![
            Vector2::new(0.0, 0.0),
            Vector2::new(1.0, 0.0),
            Vector2::new(1.0, 1.0),
            Vector2::new(0.0, 1.0),
        ],
        triangle_uvs: vec![[0, 1, 2], [0, 2, 3]],
        triangle_atlas: vec![0, 0],
        atlas_count: 1,
    }
}

/// Reference points on a grid a quarter as wide as the square.
fn grid(step: f64) -> Vec<Vector3<f64>> {
    let n = (4.0 / step) as usize;
    (0..=n)
        .flat_map(|i| (0..=n).map(move |j| Vector3::new(i as f64 * step, j as f64 * step, 0.0)))
        .collect()
}

#[test]
fn a_coarse_mesh_is_cut_where_the_reference_is_dense() {
    let mut mesh = square();
    let area = |m: &TexturedMesh| -> f64 {
        m.mesh
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| m.mesh.points[i as usize]);
                (b - a).cross(&(c - a)).norm() / 2.0
            })
            .sum()
    };
    let cut = subdivide(&mut mesh, &grid(0.5), 100.0).unwrap();
    assert!(cut > 0);
    assert!(mesh.mesh.triangles.len() > 2);
    assert_eq!(mesh.triangle_uvs.len(), mesh.mesh.triangles.len());
    assert_eq!(mesh.triangle_atlas.len(), mesh.mesh.triangles.len());
    // The surface is the same, and the texture coordinates went along with the points.
    assert!((area(&mesh) - 16.0).abs() < 1e-9);
    for (t, uv) in mesh.mesh.triangles.iter().zip(&mesh.triangle_uvs) {
        for k in 0..3 {
            let p = mesh.mesh.points[t[k] as usize];
            let expected = Vector2::new(p.x / 4.0, p.y / 4.0);
            assert!((mesh.uvs[uv[k] as usize] - expected).norm() < 1e-12);
        }
    }
}

#[test]
fn a_mesh_that_is_dense_enough_is_left_alone() {
    let mut mesh = square();
    assert_eq!(subdivide(&mut mesh, &grid(2.0), 0.5).unwrap(), 0);
    assert_eq!(mesh.mesh.triangles.len(), 2);
}

#[test]
fn three_cuts_in_a_triangle_give_four_triangles_whatever_their_order() {
    for order in [[0, 1, 2], [1, 2, 0], [2, 0, 1], [0, 2, 1]] {
        let mesh = TexturedMesh {
            mesh: Mesh {
                points: vec![
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(2.0, 0.0, 0.0),
                    Vector3::new(0.0, 2.0, 0.0),
                ],
                triangles: vec![[0, 1, 2]],
            },
            uvs: vec![
                Vector2::new(0.0, 0.0),
                Vector2::new(2.0, 0.0),
                Vector2::new(0.0, 2.0),
            ],
            triangle_uvs: vec![[0, 1, 2]],
            triangle_atlas: vec![0],
            atlas_count: 1,
        };
        // Cuts of the sides (0,1), (1,2), (2,0) with new points 3, 4, 5 at their middles.
        let all = [
            Cut {
                a: 0,
                b: 1,
                point: 3,
            },
            Cut {
                a: 1,
                b: 2,
                point: 4,
            },
            Cut {
                a: 2,
                b: 0,
                point: 5,
            },
        ];
        let mut edges = order.map(|i| all[i]);
        super::order(&mut edges);
        let (mut triangles, mut triangle_uvs, mut uvs) = (Vec::new(), Vec::new(), mesh.uvs.clone());
        split(
            &mesh,
            0,
            &edges,
            &mut triangles,
            &mut triangle_uvs,
            &mut uvs,
        );
        assert_eq!(triangles.len(), 4);
        assert_eq!(triangles[3], [3, 4, 5]);
        assert_eq!(triangles[0], [0, 3, 5]);
    }
}
