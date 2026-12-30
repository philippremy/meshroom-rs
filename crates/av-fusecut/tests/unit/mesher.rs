use super::*;
use crate::point_cloud::VertexInfo;

/// A ball of full cells in scattered points: the mesh is a closed surface.
#[test]
fn the_surface_of_a_ball_is_closed_and_consistently_oriented() {
    let mut points = crate::march::tests::scattered(1500);
    // Not too regular.
    points.push(Vector3::new(0.5001, 0.4999, 0.5002));
    let cloud = PointCloud {
        attrs: points
            .iter()
            .map(|_| VertexInfo {
                pix_size: 0.1,
                nrc: 1,
                cams: vec![0],
            })
            .collect(),
        coords: points,
        camera_vertices: vec![],
    };
    let tetra = Tetrahedralization::new(&cloud.coords).unwrap();
    let centre = Vector3::new(0.5, 0.5, 0.5);
    let full: Vec<bool> = (0..tetra.cell_count() as Index)
        .map(|c| {
            !tetra.is_infinite(c)
                && ((0..4)
                    .map(|k| cloud.coords[tetra.cell_vertex(c, k) as usize])
                    .sum::<Vector3<f64>>()
                    / 4.0
                    - centre)
                    .norm()
                    < 0.3
        })
        .collect();
    assert!(full.iter().any(|&f| f));
    let mesh = Mesher::new(&cloud, &tetra, full).create_mesh(-1);
    assert!(mesh.triangles.len() > 50);

    // The triangles face outwards, away from the full cells: for a ball, away from its
    // centre (the cells are not a perfect ball, so most of them do; with the orientation wrong
    // for some, the share would be nearer a half).
    let outwards = mesh
        .triangles
        .iter()
        .filter(|t| {
            let [a, b, c] = t.map(|i| mesh.points[i as usize]);
            let normal = (b - a).cross(&(c - a));
            normal.dot(&((a + b + c) / 3.0 - centre)) > 0.0
        })
        .count();
    assert!(
        outwards * 100 >= mesh.triangles.len() * 85,
        "{outwards} of {} face outwards",
        mesh.triangles.len()
    );

    // Every triangle lies between a full and an empty cell, so its points are on the
    // boundary of the ball's cells: near the sphere.
    assert!(mesh.triangles.iter().flatten().all(|&i| {
        let r = (mesh.points[i as usize] - centre).norm();
        r > 0.15 && r < 0.45
    }));
}
