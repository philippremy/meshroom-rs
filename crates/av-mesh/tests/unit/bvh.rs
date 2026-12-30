use super::*;

#[test]
fn the_nearest_triangle_is_the_one_brute_force_finds() {
    let mut seed = 99u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let points: Vec<Vector3<f64>> = (0..300)
        .map(|_| Vector3::new(next() * 10.0, next() * 10.0, next() * 2.0))
        .collect();
    let triangles: Vec<[u32; 3]> = (0..500)
        .map(|_| {
            let a = (next() * 299.0) as u32;
            [a, (a + 1 + (next() * 5.0) as u32) % 300, (a + 7) % 300]
        })
        .collect();
    let bvh = TriangleBvh::new(&points, &triangles);
    for _ in 0..300 {
        let q = Vector3::new(next() * 12.0 - 1.0, next() * 12.0 - 1.0, next() * 6.0 - 2.0);
        let brute = triangles
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let [a, b, c] = t.map(|k| points[k as usize]);
                (i as u32, point_triangle(&q, &a, &b, &c).0)
            })
            .min_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)))
            .unwrap();
        assert_eq!(bvh.nearest(&q), Some(brute));
    }
}

#[test]
fn a_ray_meets_the_triangle_brute_force_finds() {
    let mut seed = 7u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let points: Vec<Vector3<f64>> = (0..300)
        .map(|_| Vector3::new(next(), next(), next()) * 10.0)
        .collect();
    let triangles: Vec<[u32; 3]> = (0..400)
        .map(|_| {
            let a = (next() * 299.0) as u32;
            [a, (a + 1 + (next() * 5.0) as u32) % 300, (a + 7) % 300]
        })
        .collect();
    let mesh = RayMesh::new(Mesh {
        points: points.clone(),
        triangles: triangles.clone(),
    });
    let mut hits = 0;
    for k in 0..500 {
        let origin = Vector3::new(next(), next(), next()) * 14.0 - Vector3::repeat(2.0);
        let mut direction = Vector3::new(next(), next(), next()) - Vector3::repeat(0.5);
        // Some along an axis, whose inverse is infinite.
        if k % 10 == 0 {
            direction = Vector3::ith(k / 10 % 3, 1.0);
        }
        let direction = direction.normalize();
        let brute = triangles
            .iter()
            .filter_map(|t| {
                let corners = t.map(|i| points[i as usize]);
                ray_triangle(&origin, &direction, &corners)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let found = mesh.hit(&origin, &direction);
        assert_eq!(
            found.map(|h| (h.point, h.normal)),
            brute.map(|(t, n)| (origin + direction * t, n.normalize()))
        );
        hits += usize::from(found.is_some());
    }
    assert!((100..500).contains(&hits), "{hits}");
    let nothing = RayMesh::new(Mesh {
        points: Vec::new(),
        triangles: Vec::new(),
    });
    assert_eq!(nothing.hit(&Vector3::zeros(), &Vector3::x()), None);
}

#[test]
fn no_triangles_have_no_nearest() {
    let bvh = TriangleBvh::new(&[], &[]);
    assert_eq!(bvh.nearest(&Vector3::zeros()), None);
}
