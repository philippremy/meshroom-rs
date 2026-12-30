use super::*;

/// Points scattered in the unit cube, from a small generator.
pub(crate) fn scattered(count: usize) -> Vec<Vector3<f64>> {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut points: Vec<Vector3<f64>> = (0..8)
        .map(|i| {
            Vector3::new(
                f64::from(i & 1) * 1.2 - 0.1,
                f64::from((i >> 1) & 1) * 1.2 - 0.1,
                f64::from((i >> 2) & 1) * 1.2 - 0.1,
            )
        })
        .collect();
    points.extend((0..count).map(|_| Vector3::new(next(), next(), next())));
    points
}

#[test]
fn a_ray_between_two_vertices_arrives_at_the_second() {
    let points = scattered(300);
    let tetra = Tetrahedralization::new(&points).unwrap();
    let mut arrived = 0;
    let pairs = 40;
    for k in 0..pairs {
        let (from, to) = (8 + k as Index, 8 + 100 + k as Index);
        let mut marching = RayMarching::new(&tetra, from, to, false);
        let mut last = 0.0;
        let mut found = false;
        for _ in 0..1000 {
            let geometry = marching.advance();
            let distance = (marching.point() - points[from as usize]).norm();
            match geometry {
                Geometry::None => break,
                Geometry::Vertex(v) if v == to => {
                    found = true;
                    break;
                }
                _ => {}
            }
            // Each step goes forward.
            assert!(distance > last);
            last = distance;
        }
        arrived += usize::from(found);
    }
    // A step may stop where a ray passes a vertex or an edge too closely to tell.
    assert!(arrived >= pairs * 9 / 10, "{arrived} of {pairs} arrived");
}

#[test]
fn a_ray_away_from_a_vertex_goes_the_other_way() {
    let points = scattered(100);
    let tetra = Tetrahedralization::new(&points).unwrap();
    let (from, to) = (20, 21);
    let mut marching = RayMarching::new(&tetra, from, to, true);
    let direction = (points[to as usize] - points[from as usize]).normalize();
    for _ in 0..5 {
        if marching.advance() == Geometry::None {
            break;
        }
        let moved = marching.point() - points[from as usize];
        assert!(moved.dot(&direction) < 0.0);
    }
}
