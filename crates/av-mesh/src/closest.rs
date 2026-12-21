//! The point of a triangle nearest to a point, as Geogram finds it (David Eberly's regions), in
//! any dimension. Texturing decides which texels a triangle covers and which triangle a point
//! belongs to by it, so its rounding is kept.

use nalgebra::SVector;

/// The nearest point of a segment: its squared distance, the point and the weights of the two ends.
fn segment<const N: usize>(
    point: &SVector<f64, N>,
    v0: &SVector<f64, N>,
    v1: &SVector<f64, N>,
) -> (f64, SVector<f64, N>, [f64; 2]) {
    let l2 = (v1 - v0).norm_squared();
    let t = (point - v0).dot(&(v1 - v0));
    if t <= 0.0 || l2 == 0.0 {
        ((point - v0).norm_squared(), *v0, [1.0, 0.0])
    } else if t > l2 {
        ((point - v1).norm_squared(), *v1, [0.0, 1.0])
    } else {
        let l1 = t / l2;
        let l0 = 1.0 - l1;
        let closest = v0 * l0 + v1 * l1;
        ((point - closest).norm_squared(), closest, [l0, l1])
    }
}

/// The squared distance from `point` to the triangle, the nearest point of it and that point's
/// barycentric weights for the three corners.
pub fn point_triangle<const N: usize>(
    point: &SVector<f64, N>,
    v0: &SVector<f64, N>,
    v1: &SVector<f64, N>,
    v2: &SVector<f64, N>,
) -> (f64, SVector<f64, N>, [f64; 3]) {
    let diff = v0 - point;
    let edge0 = v1 - v0;
    let edge1 = v2 - v0;
    let a00 = edge0.norm_squared();
    let a01 = edge0.dot(&edge1);
    let a11 = edge1.norm_squared();
    let b0 = diff.dot(&edge0);
    let b1 = diff.dot(&edge1);
    let c = diff.norm_squared();
    let det = (a00 * a11 - a01 * a01).abs();
    let mut s = a01 * b1 - a11 * b0;
    let mut t = a01 * b0 - a00 * b1;

    // A triangle that is a line: the nearest of its three sides.
    if det < 1e-30 {
        let (mut best, mut closest, l) = segment(point, v0, v1);
        let mut lambda = [l[0], l[1], 0.0];
        let (d, p, l) = segment(point, v0, v2);
        if d < best {
            (best, closest, lambda) = (d, p, [l[0], 0.0, l[1]]);
        }
        let (d, p, l) = segment(point, v1, v2);
        if d < best {
            (best, closest, lambda) = (d, p, [0.0, l[0], l[1]]);
        }
        return (best, closest, lambda);
    }

    let square: f64;
    // The part of the line from the corner `0` to the corner `1` (or `2`) nearest to the point.
    let along = |b: f64, a: f64, c: f64| -> (f64, f64) {
        // (parameter, squared distance) for a point whose projection is before the corner.
        if b >= 0.0 {
            (0.0, c)
        } else if -b >= a {
            (1.0, a + 2.0 * b + c)
        } else {
            let p = -b / a;
            (p, b * p + c)
        }
    };
    if s + t <= det {
        if s < 0.0 {
            if t < 0.0 {
                // Region 4.
                if b0 < 0.0 {
                    t = 0.0;
                    (s, square) = along(b0, a00, c);
                } else {
                    s = 0.0;
                    (t, square) = along(b1, a11, c);
                }
            } else {
                // Region 3.
                s = 0.0;
                (t, square) = along(b1, a11, c);
            }
        } else if t < 0.0 {
            // Region 5.
            t = 0.0;
            (s, square) = along(b0, a00, c);
        } else {
            // Region 0: the point is above the triangle.
            let inverse = 1.0 / det;
            s *= inverse;
            t *= inverse;
            square = s * (a00 * s + a01 * t + 2.0 * b0) + t * (a01 * s + a11 * t + 2.0 * b1) + c;
        }
    } else if s < 0.0 {
        // Region 2.
        let tmp0 = a01 + b0;
        let tmp1 = a11 + b1;
        if tmp1 > tmp0 {
            let numer = tmp1 - tmp0;
            let denom = a00 - 2.0 * a01 + a11;
            if numer >= denom {
                s = 1.0;
                t = 0.0;
                square = a00 + 2.0 * b0 + c;
            } else {
                s = numer / denom;
                t = 1.0 - s;
                square =
                    s * (a00 * s + a01 * t + 2.0 * b0) + t * (a01 * s + a11 * t + 2.0 * b1) + c;
            }
        } else {
            s = 0.0;
            if tmp1 <= 0.0 {
                t = 1.0;
                square = a11 + 2.0 * b1 + c;
            } else if b1 >= 0.0 {
                t = 0.0;
                square = c;
            } else {
                t = -b1 / a11;
                square = b1 * t + c;
            }
        }
    } else if t < 0.0 {
        // Region 6.
        let tmp0 = a01 + b1;
        let tmp1 = a00 + b0;
        if tmp1 > tmp0 {
            let numer = tmp1 - tmp0;
            let denom = a00 - 2.0 * a01 + a11;
            if numer >= denom {
                t = 1.0;
                s = 0.0;
                square = a11 + 2.0 * b1 + c;
            } else {
                t = numer / denom;
                s = 1.0 - t;
                square =
                    s * (a00 * s + a01 * t + 2.0 * b0) + t * (a01 * s + a11 * t + 2.0 * b1) + c;
            }
        } else {
            t = 0.0;
            if tmp1 <= 0.0 {
                s = 1.0;
                square = a00 + 2.0 * b0 + c;
            } else if b0 >= 0.0 {
                s = 0.0;
                square = c;
            } else {
                s = -b0 / a00;
                square = b0 * s + c;
            }
        }
    } else {
        // Region 1.
        let numer = a11 + b1 - a01 - b0;
        if numer <= 0.0 {
            s = 0.0;
            t = 1.0;
            square = a11 + 2.0 * b1 + c;
        } else {
            let denom = a00 - 2.0 * a01 + a11;
            if numer >= denom {
                s = 1.0;
                t = 0.0;
                square = a00 + 2.0 * b0 + c;
            } else {
                s = numer / denom;
                t = 1.0 - s;
                square =
                    s * (a00 * s + a01 * t + 2.0 * b0) + t * (a01 * s + a11 * t + 2.0 * b1) + c;
            }
        }
    }
    // Rounding can leave a hair below zero.
    let square = square.max(0.0);
    (square, v0 + edge0 * s + edge1 * t, [1.0 - s - t, s, t])
}

#[cfg(test)]
mod tests {
    use super::*;
    use nalgebra::{Vector2, Vector3};

    #[test]
    fn a_point_above_the_triangle_is_its_own_nearest_point() {
        let (d, p, l) = point_triangle(
            &Vector3::new(0.25, 0.25, 1.0),
            &Vector3::new(0.0, 0.0, 0.0),
            &Vector3::new(1.0, 0.0, 0.0),
            &Vector3::new(0.0, 1.0, 0.0),
        );
        assert!((d - 1.0).abs() < 1e-15);
        assert!((p - Vector3::new(0.25, 0.25, 0.0)).norm() < 1e-15);
        assert!((l[0] - 0.5).abs() < 1e-15 && (l[1] - 0.25).abs() < 1e-15);
    }

    #[test]
    fn every_region_gives_the_distance_a_brute_force_search_finds() {
        let v = [
            Vector2::new(0.0, 0.0),
            Vector2::new(4.0, 1.0),
            Vector2::new(1.0, 3.0),
        ];
        let mut seed = 7u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64 * 10.0 - 3.0
        };
        for _ in 0..2000 {
            let p = Vector2::new(next(), next());
            let (d, closest, l) = point_triangle(&p, &v[0], &v[1], &v[2]);
            assert!((d - (p - closest).norm_squared()).abs() < 1e-9);
            assert!((l.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            assert!(l.iter().all(|&w| w >= -1e-12));
            // No point of a fine sampling is nearer.
            let n = 40;
            for i in 0..=n {
                for j in 0..=(n - i) {
                    let (a, b) = (i as f64 / n as f64, j as f64 / n as f64);
                    let q = v[0] * (1.0 - a - b) + v[1] * a + v[2] * b;
                    assert!((p - q).norm_squared() >= d - 1e-9);
                }
            }
        }
    }

    #[test]
    fn a_flat_triangle_uses_its_sides() {
        let (d, p, _) = point_triangle(
            &Vector2::new(2.0, 1.0),
            &Vector2::new(0.0, 0.0),
            &Vector2::new(1.0, 0.0),
            &Vector2::new(3.0, 0.0),
        );
        assert!((d - 1.0).abs() < 1e-15);
        assert!((p - Vector2::new(2.0, 0.0)).norm() < 1e-15);
    }
}
