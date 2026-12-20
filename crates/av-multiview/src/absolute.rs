//! The pose of a camera from points it sees whose positions are known.

use nalgebra::{Complex, Matrix3, Matrix3x4, Vector3};

/// The real parts of the four roots of `a x⁴ + b x³ + c x² + d x + e`, by Ferrari's method.
fn quartic_roots([a, b, c, d, e]: [f64; 5]) -> [f64; 4] {
    let (a2, b2) = (a * a, b * b);
    let (a3, b3) = (a2 * a, b2 * b);
    let (a4, b4) = (a3 * a, b3 * b);
    let alpha = -3.0 * b2 / (8.0 * a2) + c / a;
    let beta = b3 / (8.0 * a3) - b * c / (2.0 * a2) + d / a;
    let gamma = -3.0 * b4 / (256.0 * a4) + b2 * c / (16.0 * a3) - b * d / (4.0 * a2) + e / a;

    let real = |x: f64| Complex::new(x, 0.0);
    // libc++'s `std::pow`.
    let power = |z: Complex<f64>, y: f64| (z.ln() * y).exp();
    let p = real(-(alpha * alpha) / 12.0 - gamma);
    let q = real(-(alpha * alpha * alpha) / 108.0 + alpha * gamma / 3.0 - beta * beta / 8.0);
    let r = -q / 2.0 + (power(q, 2.0) / 4.0 + power(p, 3.0) / 27.0).sqrt();
    let u = power(r, 1.0 / 3.0);
    let y = if u.re == 0.0 {
        real(-5.0 * alpha / 6.0) - power(q, 1.0 / 3.0)
    } else {
        real(-5.0 * alpha / 6.0) - p / (u * 3.0) + u
    };
    let w = (real(alpha) + y * 2.0).sqrt();
    let root = |first: f64, second: f64| {
        let inner = -(real(3.0 * alpha) + y * 2.0 + real(first * 2.0 * beta) / w);
        (real(-b / (4.0 * a)) + (w * first + inner.sqrt() * second) * 0.5).re
    };
    [
        root(1.0, 1.0),
        root(1.0, -1.0),
        root(-1.0, 1.0),
        root(-1.0, -1.0),
    ]
}

/// The camera poses `[R | t]`, from the world to the camera, in which three points lie along
/// three unit rays of the camera: up to four, not all of which need be right. None if the
/// points are in a line.
///
/// Kneip, Scaramuzza and Siegwart, "A novel parametrization of the P3P problem for a direct
/// computation of absolute camera position and orientation", CVPR 2011.
pub fn three_point_poses(
    rays: [Vector3<f64>; 3],
    points: [Vector3<f64>; 3],
    poses: &mut Vec<Matrix3x4<f64>>,
) {
    let [mut p1, mut p2, mut p3] = points;
    // Upstream takes the second difference from (1, 1, 1) instead of the first point.
    if (p2 - p1).cross(&(p3 - p1)).norm() == 0.0 {
        return;
    }
    let [mut f1, mut f2, third] = rays;

    // A frame of the camera in which the first ray is the first axis and the second lies in
    // the plane of the first two.
    let frame = |f1: Vector3<f64>, f2: Vector3<f64>| {
        let e1 = f1;
        let e3 = f1.cross(&f2).normalize();
        let e2 = e3.cross(&e1);
        Matrix3::from_rows(&[e1.transpose(), e2.transpose(), e3.transpose()])
    };
    let mut t = frame(f1, f2);
    let mut f3 = t * third;
    // Swapping the first two points puts the third ray below that plane.
    if f3.z > 0.0 {
        std::mem::swap(&mut f1, &mut f2);
        t = frame(f1, f2);
        f3 = t * third;
        std::mem::swap(&mut p1, &mut p2);
    }

    let n1 = (p2 - p1).normalize();
    let n3 = n1.cross(&(p3 - p1)).normalize();
    let n2 = n3.cross(&n1);
    let n = Matrix3::from_rows(&[n1.transpose(), n2.transpose(), n3.transpose()]);
    p3 = n * (p3 - p1);

    let d = (p2 - p1).norm();
    let (f_1, f_2) = (f3.x / f3.z, f3.y / f3.z);
    let (p_1, p_2) = (p3.x, p3.y);
    let cos_beta = f1.dot(&f2);
    let sign = if cos_beta < 0.0 { -1.0 } else { 1.0 };
    let b = sign * (1.0 / (1.0 - cos_beta * cos_beta) - 1.0).sqrt();

    let (f_12, f_22) = (f_1 * f_1, f_2 * f_2);
    let p_12 = p_1 * p_1;
    let p_13 = p_12 * p_1;
    let p_14 = p_13 * p_1;
    let p_22 = p_2 * p_2;
    let p_23 = p_22 * p_2;
    let p_24 = p_23 * p_2;
    let d2 = d * d;
    let b2 = b * b;

    let factors = [
        -f_22 * p_24 - p_24 * f_12 - p_24,
        2.0 * p_23 * d * b + 2.0 * f_22 * p_23 * d * b - 2.0 * f_2 * p_23 * f_1 * d,
        -f_22 * p_22 * p_12 - f_22 * p_22 * d2 * b2 - f_22 * p_22 * d2
            + f_22 * p_24
            + p_24 * f_12
            + 2.0 * p_1 * p_22 * d
            + 2.0 * f_1 * f_2 * p_1 * p_22 * d * b
            - p_22 * p_12 * f_12
            + 2.0 * p_1 * p_22 * f_22 * d
            - p_22 * d2 * b2
            - 2.0 * p_12 * p_22,
        2.0 * p_12 * p_2 * d * b + 2.0 * f_2 * p_23 * f_1 * d
            - 2.0 * f_22 * p_23 * d * b
            - 2.0 * p_1 * p_2 * d2 * b,
        -2.0 * f_2 * p_22 * f_1 * p_1 * d * b + f_22 * p_22 * d2 + 2.0 * p_13 * d - p_12 * d2
            + f_22 * p_22 * p_12
            - p_14
            - 2.0 * f_22 * p_22 * p_1 * d
            + p_22 * f_12 * p_12
            + f_22 * p_22 * d2 * b2,
    ];

    for cos_theta in quartic_roots(factors) {
        let cot_alpha =
            (-f_1 * p_1 / f_2 - cos_theta * p_2 + d * b) / (-f_1 * cos_theta * p_2 / f_2 + p_1 - d);
        let mut sin_theta = (1.0 - cos_theta * cos_theta).sqrt();
        let sin_alpha = (1.0 / (cot_alpha * cot_alpha + 1.0)).sqrt();
        let mut cos_alpha = (1.0 - sin_alpha * sin_alpha).sqrt();
        if cot_alpha < 0.0 {
            cos_alpha = -cos_alpha;
        }
        if !sin_theta.is_finite() {
            sin_theta = 0.0;
        }

        let length = sin_alpha * b + cos_alpha;
        let center = p1
            + n.transpose()
                * Vector3::new(
                    d * cos_alpha * length,
                    cos_theta * d * sin_alpha * length,
                    sin_theta * d * sin_alpha * length,
                );
        let local = Matrix3::new(
            -cos_alpha,
            -sin_alpha * cos_theta,
            -sin_alpha * sin_theta,
            sin_alpha,
            -cos_alpha * cos_theta,
            -cos_alpha * sin_theta,
            0.0,
            -sin_theta,
            cos_theta,
        );
        // From the camera to the world.
        let to_world = n.transpose() * local.transpose() * t;
        let rotation = to_world.transpose();
        let translation = -rotation * center;
        poses.push(Matrix3x4::from_columns(&[
            rotation.column(0).into_owned(),
            rotation.column(1).into_owned(),
            rotation.column(2).into_owned(),
            translation,
        ]));
    }
}

#[cfg(test)]
mod tests {
    use nalgebra::Rotation3;

    use super::*;

    #[test]
    fn one_of_the_poses_is_the_cameras() {
        for trial in 0..50 {
            let k = f64::from(trial);
            let rotation = Rotation3::from_euler_angles(0.1 * k, -0.07 * k, 0.03 * k).into_inner();
            let translation = Vector3::new(k.sin(), (1.7 * k).cos(), 0.5);
            let seen = [0.0, 1.0, 2.0].map(|i| {
                Vector3::new(
                    (k + 2.1 * i).sin(),
                    (0.3 * k + 1.3 * i).cos(),
                    4.0 + (i + k).sin(),
                )
            });
            let points = seen.map(|x| rotation.transpose() * (x - translation));
            let mut poses = Vec::new();
            three_point_poses(seen.map(|x| x.normalize()), points, &mut poses);
            let best = poses
                .iter()
                .map(|p| {
                    (p.fixed_view::<3, 3>(0, 0) - rotation).norm()
                        + (p.column(3) - translation).norm()
                })
                .fold(f64::INFINITY, f64::min);
            assert!(best < 1e-6, "trial {trial}: {best}");
        }
    }

    #[test]
    fn points_in_a_line_give_no_pose() {
        let points = [1.0, 2.0, 3.0].map(|k| Vector3::new(k, 2.0 * k, 5.0));
        let mut poses = Vec::new();
        three_point_poses(points.map(|x| x.normalize()), points, &mut poses);
        assert!(poses.is_empty());
    }
}
