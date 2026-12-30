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
