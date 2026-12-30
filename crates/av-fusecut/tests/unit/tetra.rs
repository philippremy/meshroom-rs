use super::*;

fn cube() -> Vec<Vector3<f64>> {
    let mut points = Vec::new();
    for x in [0.0, 1.0] {
        for y in [0.0, 1.0] {
            for z in [0.0, 1.0] {
                points.push(Vector3::new(x, y, z));
            }
        }
    }
    // A point inside, a little off the centre so that nothing is cospherical.
    points.push(Vector3::new(0.4, 0.45, 0.55));
    points
}

#[test]
fn hull_cells_are_infinite_and_neighbours_agree() {
    let points = cube();
    let t = Tetrahedralization::new(&points).unwrap();
    let infinite = (0..t.cell_count() as Index)
        .filter(|&c| t.is_infinite(c))
        .count();
    // A cube's hull has 12 triangles.
    assert_eq!(infinite, 12);
    for c in 0..t.cell_count() as Index {
        for k in 0..4 {
            let n = t.cell_adjacent(c, k);
            assert_ne!(n, NO_CELL);
            // The neighbour points back.
            assert!((0..4).any(|j| t.cell_adjacent(n, j) == c));
            let mirror = t.mirror(Facet::new(c, k));
            assert_eq!(mirror.cell, n);
        }
    }
}

#[test]
fn the_circumcentre_is_equally_far_from_all_four_vertices() {
    let points = cube();
    let t = Tetrahedralization::new(&points).unwrap();
    let cell = (0..t.cell_count() as Index)
        .find(|&c| !t.is_infinite(c))
        .unwrap();
    let centre = t.circumcentre(cell);
    let distances: Vec<f64> = (0..4)
        .map(|k| (points[t.cell_vertex(cell, k) as usize] - centre).norm())
        .collect();
    // The centre is kept as floats, as upstream does.
    assert!(distances.iter().all(|d| (d - distances[0]).abs() < 1e-5));
}
