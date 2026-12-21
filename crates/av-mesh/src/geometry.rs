//! The pieces of upstream's `mvsData` geometry that work on rays and planes.

use nalgebra::{Matrix3, Vector2, Vector3};

/// The inverse by cofactors, as upstream computes it; `None` for a singular matrix.
pub fn inverse(m: &Matrix3<f64>) -> Option<Matrix3<f64>> {
    let [m11, m12, m13] = [m[(0, 0)], m[(0, 1)], m[(0, 2)]];
    let [m21, m22, m23] = [m[(1, 0)], m[(1, 1)], m[(1, 2)]];
    let [m31, m32, m33] = [m[(2, 0)], m[(2, 1)], m[(2, 2)]];
    let determinant =
        m11 * m22 * m33 - m11 * m23 * m32 - m12 * m21 * m33 + m12 * m23 * m31 + m13 * m21 * m32
            - m13 * m22 * m31;
    if determinant.abs() < f64::from(0.000_000_01f32) || determinant.is_nan() {
        return None;
    }
    let d = determinant;
    Some(Matrix3::new(
        (m33 * m22 - m32 * m23) / d,
        -(m33 * m12 - m32 * m13) / d,
        (m23 * m12 - m22 * m13) / d,
        -(m33 * m21 - m31 * m23) / d,
        (m33 * m11 - m31 * m13) / d,
        -(m23 * m11 - m21 * m13) / d,
        (m32 * m21 - m31 * m22) / d,
        -(m32 * m11 - m31 * m12) / d,
        (m22 * m11 - m21 * m12) / d,
    ))
}

/// The angle between two directions in degrees; zero if it cannot be told.
pub fn angle_between(a: &Vector3<f64>, b: &Vector3<f64>) -> f64 {
    let angle = a.normalize().dot(&b.normalize()).acos();
    if angle.is_nan() {
        0.0
    } else {
        angle.to_degrees().abs()
    }
}

/// Upstream's `angleBetwV1andV2`: the angle between two vectors in degrees, divided out as
/// upstream does; zero if it cannot be told.
pub fn angle_between_vectors(a: &Vector3<f64>, b: &Vector3<f64>) -> f64 {
    let angle = a.normalize().dot(&b.normalize()).acos();
    if angle.is_nan() {
        0.0
    } else {
        (angle / (std::f64::consts::PI / 180.0)).abs()
    }
}

/// The distance of a point to a plane, negative behind it.
pub fn oriented_point_plane_distance(
    point: &Vector3<f64>,
    plane_point: &Vector3<f64>,
    normal: &Vector3<f64>,
) -> f64 {
    (point.dot(normal) - plane_point.dot(normal)) / normal.dot(normal).sqrt()
}

/// The distance of a point to a plane.
pub fn point_plane_distance(
    point: &Vector3<f64>,
    plane_point: &Vector3<f64>,
    normal: &Vector3<f64>,
) -> f64 {
    (point.dot(normal) - plane_point.dot(normal)).abs() / normal.dot(normal).sqrt()
}

/// The solid angle a triangle spans seen from `O`, from the vectors `OA`, `OB` and `OC`
/// (Van Oosterom and Strackee, 1983).
pub fn tetrahedron_solid_angle(oa: &Vector3<f64>, ob: &Vector3<f64>, oc: &Vector3<f64>) -> f64 {
    let (a, b, c) = (oa.norm(), ob.norm(), oc.norm());
    let numerator = oa.dot(&ob.cross(oc));
    let denominator = a * b * c + oa.dot(ob) * c + oa.dot(oc) * b + ob.dot(oc) * a;
    (numerator.atan2(denominator) * 2.0).abs()
}

/// The point halfway between two lines where they come closest; each line is given by two of
/// its points. `None` if a line has no length or the two are parallel.
pub fn lines_meet(
    p1: Vector3<f64>,
    p2: Vector3<f64>,
    p3: Vector3<f64>,
    p4: Vector3<f64>,
) -> Option<Vector3<f64>> {
    let tiny = f64::from(f32::EPSILON);
    let p13 = p1 - p3;
    let p43 = p4 - p3;
    let p21 = p2 - p1;
    if p43.amax() < tiny || p21.amax() < tiny {
        return None;
    }
    let d1343 = p13.dot(&p43);
    let d4321 = p43.dot(&p21);
    let d1321 = p13.dot(&p21);
    let d4343 = p43.dot(&p43);
    let d2121 = p21.dot(&p21);
    let denominator = d2121 * d4343 - d4321 * d4321;
    if denominator.abs() < tiny {
        return None;
    }
    let first = (d1343 * d4321 - d1321 * d4343) / denominator;
    let second = (d1343 + d4321 * first) / d4343;
    Some((p1 + p21 * first + (p3 + p43 * second)) / 2.0)
}

/// Where the line through two points of an image of `width` by `height` crosses its border,
/// the crossing nearer to the first point first. As upstream, the ends that the line does not
/// give are left at `(0, 0)`.
pub fn line_in_image(
    first: Vector2<f64>,
    second: Vector2<f64>,
    width: f64,
    height: f64,
) -> (Vector2<f64>, Vector2<f64>) {
    let mut ends = (Vector2::zeros(), Vector2::zeros());
    let direction = second - first;
    if direction.norm() < f64::from(f32::EPSILON) {
        return ends;
    }
    let direction = direction.normalize();
    let a = -direction.y;
    let b = direction.x;
    let c = -a * first.x - b * first.y;

    let left = Vector2::new(0.0, -c / b);
    let right = Vector2::new(width, (-c - a * width) / b);
    let top = Vector2::new(-c / a, 0.0);
    let bottom = Vector2::new((-c - b * height) / a, height);
    let crossings = [
        (left, left.y >= 0.0 && left.y < height),
        (right, right.y >= 0.0 && right.y < height),
        (top, top.x >= 0.0 && top.x < width),
        (bottom, bottom.x >= 0.0 && bottom.x < width),
    ];
    let mut found = 0;
    for (point, inside) in crossings {
        if !inside {
            continue;
        }
        if found == 0 {
            ends.0 = point;
        } else {
            ends.1 = point;
        }
        found += 1;
    }
    if found == 2 && (first - ends.0).norm() > (first - ends.1).norm() {
        ends = (ends.1, ends.0);
    }
    ends
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_lines_meet() {
        let at = |x, y, z| Vector3::new(x, y, z);
        let point = lines_meet(
            at(0., 0., 0.),
            at(1., 1., 2.),
            at(2., 0., 0.),
            at(1., 1., 2.),
        );
        assert!((point.unwrap() - at(1., 1., 2.)).norm() < 1e-12);
        assert!(
            lines_meet(
                at(0., 0., 0.),
                at(1., 0., 0.),
                at(0., 1., 0.),
                at(1., 1., 0.)
            )
            .is_none()
        );
    }

    #[test]
    fn a_line_crosses_the_border_twice() {
        let (from, to) = line_in_image(Vector2::new(3.0, 5.0), Vector2::new(7.0, 5.0), 10.0, 8.0);
        assert_eq!(
            (from, to),
            (Vector2::new(0.0, 5.0), Vector2::new(10.0, 5.0))
        );
    }
}
