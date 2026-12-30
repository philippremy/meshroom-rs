use super::*;

#[test]
fn spread_points_score_higher() {
    let corner = [Vector2::new(1.0, 1.0), Vector2::new(2.0, 2.0)];
    let apart = [Vector2::new(1.0, 1.0), Vector2::new(4000.0, 3000.0)];
    assert_eq!(coverage_score(&corner, 4032, 5), 0.0);
    // Two cells on each of the five grids that have more than one: 2 × (16+8+4+2+1).
    assert_eq!(coverage_score(&apart, 4032, 5), 62.0);
    assert_eq!(coverage_score(&[], 4032, 5), 0.0);
    assert_eq!(coverage_score(&apart, 0, 5), 0.0);
}
