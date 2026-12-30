//! Boxes as upstream describes them: eight corners, 0 to 3 the front face, 4 to 7 the back face.

use nalgebra::Vector3;

use av_mvs::geometry::oriented_point_plane_distance;

pub type Hexahedron = [Vector3<f64>; 8];

/// Whether a point is inside: on the side of each face where the opposite corner is.
pub fn contains(hexahedron: &Hexahedron, p: &Vector3<f64>) -> bool {
    let h = hexahedron;
    // For each face: three corners that span it, and a corner that is not on it.
    let faces = [
        (0, 1, 3, 4),
        (0, 1, 4, 3),
        (1, 2, 5, 0),
        (2, 6, 3, 1),
        (0, 4, 3, 1),
        (4, 5, 7, 0),
    ];
    faces.iter().all(|&(a, b, c, d)| {
        let (a, b, c, d) = (h[a], h[b], h[c], h[d]);
        let normal = (a - b).cross(&(b - c)).normalize();
        let d1 = oriented_point_plane_distance(p, &a, &normal);
        let d2 = oriented_point_plane_distance(&d, &a, &normal);
        (d1 * d2).partial_cmp(&0.0) != Some(std::cmp::Ordering::Less)
    })
}

/// The volume as upstream takes it: the lengths of three edges in the directions of the axes.
pub fn volume(h: &Hexahedron) -> f64 {
    let w = (h[1].x - h[0].x).abs();
    let height = (h[3].y - h[0].y).abs();
    let l = (h[4].z - h[0].z).abs();
    l * w * height
}

/// The box scaled around its centre.
pub fn inflate(h: &Hexahedron, scale: f32) -> Hexahedron {
    let centre = h.iter().fold(Vector3::zeros(), |sum, p| sum + p) / f64::from(8.0f32);
    h.map(|p| centre + (p - centre) * f64::from(scale))
}

/// The corners of the box that axis-aligned limits make, in upstream's order.
pub fn from_limits(min: Vector3<f64>, max: Vector3<f64>) -> Hexahedron {
    [
        Vector3::new(max.x, max.y, max.z),
        Vector3::new(min.x, max.y, max.z),
        Vector3::new(min.x, min.y, max.z),
        Vector3::new(max.x, min.y, max.z),
        Vector3::new(max.x, max.y, min.z),
        Vector3::new(min.x, max.y, min.z),
        Vector3::new(min.x, min.y, min.z),
        Vector3::new(max.x, min.y, min.z),
    ]
}

/// Two triangles for each of the six faces.
pub fn triangles(h: &Hexahedron) -> [[Vector3<f64>; 3]; 12] {
    let (a1, a2) = (h[0], h[4]);
    let (b1, b2) = (h[1], h[5]);
    let (c1, c2) = (h[2], h[6]);
    let (d1, d2) = (h[3], h[7]);
    [
        [a1, a2, b1],
        [b1, a2, b2],
        [b1, b2, c2],
        [b1, c2, c1],
        [c1, c2, d2],
        [c1, d2, d1],
        [d1, d2, a2],
        [d1, a2, a1],
        [a1, b1, d1],
        [b1, c1, d1],
        [d2, b2, a2],
        [d2, c2, b2],
    ]
}

/// Whether two boxes meet: a face of one crosses a face of the other, or a corner is inside.
pub fn intersects(a: &Hexahedron, b: &Hexahedron) -> bool {
    let (ta, tb) = (triangles(a), triangles(b));
    for t1 in &ta {
        for t2 in &tb {
            if triangles_meet(t1, t2) {
                return true;
            }
        }
    }
    (0..8).any(|i| contains(b, &a[i]) || contains(a, &b[i]))
}

/// Where a segment crosses the faces of the box.
pub fn segment_crossings(
    h: &Hexahedron,
    from: &Vector3<f64>,
    to: &Vector3<f64>,
) -> Vec<Vector3<f64>> {
    triangles(h)
        .iter()
        .filter_map(|[a, b, c]| segment_in_triangle(a, b, c, from, to))
        .collect()
}

/// Where a segment meets a triangle, if it does, strictly inside it.
fn segment_in_triangle(
    a: &Vector3<f64>,
    b: &Vector3<f64>,
    c: &Vector3<f64>,
    p1: &Vector3<f64>,
    p2: &Vector3<f64>,
) -> Option<Vector3<f64>> {
    let v0 = c - a;
    let v1 = b - a;
    let n = v0.normalize().cross(&v1.normalize()).normalize();
    let line = p2 - p1;
    let k = (a.dot(&n) - n.dot(p1)) / n.dot(&line);
    let at = p1 + line * k;
    let v2 = at - a;
    let (dot00, dot01, dot02) = (v0.dot(&v0), v0.dot(&v1), v0.dot(&v2));
    let (dot11, dot12) = (v1.dot(&v1), v1.dot(&v2));
    let inverse = 1.0 / (dot00 * dot11 - dot01 * dot01);
    let u = (dot11 * dot02 - dot01 * dot12) * inverse;
    let v = (dot00 * dot12 - dot01 * dot02) * inverse;
    ((0.0..=1.0).contains(&k) && u > 0.0 && v > 0.0 && u + v < 1.0).then_some(at)
}

/// Whether two triangles share a point (Möller, 1997).
pub fn triangles_meet(t1: &[Vector3<f64>; 3], t2: &[Vector3<f64>; 3]) -> bool {
    const EPSILON: f64 = 0.000001;
    let [v0, v1, v2] = *t1;
    let [u0, u1, u2] = *t2;

    // The plane of the first triangle, and the second's corners' distances to it.
    let n1 = (v1 - v0).cross(&(v2 - v0));
    let d1 = -n1.dot(&v0);
    let snap = |d: f64| if d.abs() < EPSILON { 0.0 } else { d };
    let (du0, du1, du2) = (
        snap(n1.dot(&u0) + d1),
        snap(n1.dot(&u1) + d1),
        snap(n1.dot(&u2) + d1),
    );
    if du0 * du1 > 0.0 && du0 * du2 > 0.0 {
        return false;
    }
    let n2 = (u1 - u0).cross(&(u2 - u0));
    let d2 = -n2.dot(&u0);
    let (dv0, dv1, dv2) = (
        snap(n2.dot(&v0) + d2),
        snap(n2.dot(&v1) + d2),
        snap(n2.dot(&v2) + d2),
    );
    if dv0 * dv1 > 0.0 && dv0 * dv2 > 0.0 {
        return false;
    }

    // The direction of the line where the planes meet, and its largest component.
    let direction = n1.cross(&n2);
    let (mut max, mut index) = (direction.x.abs(), 0);
    if direction.y.abs() > max {
        max = direction.y.abs();
        index = 1;
    }
    if direction.z.abs() > max {
        index = 2;
    }
    let vp = [v0[index], v1[index], v2[index]];
    let up = [u0[index], u1[index], u2[index]];

    let Some(mut first) = interval(vp, [dv0, dv1, dv2]) else {
        return coplanar(&n1, t1, t2);
    };
    let Some(mut second) = interval(up, [du0, du1, du2]) else {
        return coplanar(&n1, t1, t2);
    };
    if first.0 > first.1 {
        first = (first.1, first.0);
    }
    if second.0 > second.1 {
        second = (second.1, second.0);
    }
    !(first.1 < second.0 || second.1 < first.0)
}

/// Where a triangle crosses the line of the planes' intersection, from its corners' projections
/// and their distances to the other plane; `None` if the triangles are coplanar.
fn interval(vv: [f64; 3], d: [f64; 3]) -> Option<(f64, f64)> {
    let cross = |a: usize, b: usize, c: usize| {
        (
            vv[a] + (vv[b] - vv[a]) * d[a] / (d[a] - d[b]),
            vv[a] + (vv[c] - vv[a]) * d[a] / (d[a] - d[c]),
        )
    };
    if d[0] * d[1] > 0.0 {
        Some(cross(2, 0, 1))
    } else if d[0] * d[2] > 0.0 {
        Some(cross(1, 0, 2))
    } else if d[1] * d[2] > 0.0 || d[0] != 0.0 {
        Some(cross(0, 1, 2))
    } else if d[1] != 0.0 {
        Some(cross(1, 0, 2))
    } else if d[2] != 0.0 {
        Some(cross(2, 0, 1))
    } else {
        None
    }
}

/// Two triangles in one plane: projected onto the axes plane where the normal is largest, they
/// meet if an edge crosses an edge or one lies inside the other.
fn coplanar(n: &Vector3<f64>, t1: &[Vector3<f64>; 3], t2: &[Vector3<f64>; 3]) -> bool {
    let a = n.abs();
    let (i0, i1) = if a.x > a.y {
        if a.x > a.z { (1, 2) } else { (0, 1) }
    } else if a.z > a.y {
        (0, 1)
    } else {
        (0, 2)
    };
    let flat = |t: &[Vector3<f64>; 3]| t.map(|p| [p[i0], p[i1]]);
    let (p, q) = (flat(t1), flat(t2));

    // Edge against edge.
    for i in 0..3 {
        let (v0, v1) = (p[i], p[(i + 1) % 3]);
        for j in 0..3 {
            let (u0, u1) = (q[j], q[(j + 1) % 3]);
            if segments_cross(v0, v1, u0, u1) {
                return true;
            }
        }
    }
    inside(&p, q[0]) || inside(&q, p[0])
}

fn segments_cross(v0: [f64; 2], v1: [f64; 2], u0: [f64; 2], u1: [f64; 2]) -> bool {
    let (ax, ay) = (v1[0] - v0[0], v1[1] - v0[1]);
    let (bx, by) = (u0[0] - u1[0], u0[1] - u1[1]);
    let (cx, cy) = (v0[0] - u0[0], v0[1] - u0[1]);
    let f = ay * bx - ax * by;
    let d = by * cx - bx * cy;
    if (f > 0.0 && d >= 0.0 && d <= f) || (f < 0.0 && d <= 0.0 && d >= f) {
        let e = ax * cy - ay * cx;
        if f > 0.0 {
            return e >= 0.0 && e <= f;
        }
        return e <= 0.0 && e >= f;
    }
    false
}

/// Whether a point is inside a triangle, in 2D.
fn inside(t: &[[f64; 2]; 3], point: [f64; 2]) -> bool {
    let side = |a: [f64; 2], b: [f64; 2]| {
        (b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0])
    };
    let (s0, s1, s2) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
    (s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(min: f64, max: f64) -> Hexahedron {
        from_limits(Vector3::repeat(min), Vector3::repeat(max))
    }

    #[test]
    fn a_point_is_inside_or_not() {
        let h = cube(0.0, 2.0);
        assert!(contains(&h, &Vector3::new(1.0, 1.0, 1.0)));
        assert!(!contains(&h, &Vector3::new(3.0, 1.0, 1.0)));
        assert!(!contains(&h, &Vector3::new(1.0, -0.1, 1.0)));
        assert_eq!(volume(&h), 8.0);
    }

    #[test]
    fn boxes_meet_when_they_overlap_or_one_holds_the_other() {
        assert!(intersects(&cube(0.0, 2.0), &cube(1.0, 3.0)));
        assert!(intersects(&cube(0.0, 4.0), &cube(1.0, 2.0)));
        assert!(!intersects(&cube(0.0, 1.0), &cube(2.0, 3.0)));
    }

    #[test]
    fn triangles_cross_or_do_not() {
        let t = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
            [a, b, c].map(|p| Vector3::new(p[0], p[1], p[2]))
        };
        let flat = t([0., 0., 0.], [2., 0., 0.], [0., 2., 0.]);
        let through = t([0.5, 0.5, -1.], [0.5, 0.5, 1.], [1.5, 1.5, 1.]);
        let away = t([5., 5., -1.], [5., 5., 1.], [6., 6., 1.]);
        assert!(triangles_meet(&flat, &through));
        assert!(!triangles_meet(&flat, &away));
        // Coplanar and overlapping, and coplanar and apart.
        let beside = t([0.5, 0.5, 0.], [3., 0.5, 0.], [0.5, 3., 0.]);
        let far = t([5., 5., 0.], [6., 5., 0.], [5., 6., 0.]);
        assert!(triangles_meet(&flat, &beside));
        assert!(!triangles_meet(&flat, &far));
    }
}
