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
