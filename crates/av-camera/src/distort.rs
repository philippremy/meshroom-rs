//! From the positions of the ideal camera to observed (distorted) ones, and from points to
//! pixels. `undistort` goes the other way.

use nalgebra::{Matrix2, Vector2, Vector3};

use crate::undistort::{SMALL_RADIUS, in_front};
use crate::{Distortion, DistortionKind, Intrinsic, Projection, Undistortion, UndistortionKind};

impl Distortion {
    /// The distorted position, in the camera plane, of an undistorted one.
    pub fn add(&self, p: Vector2<f64>) -> Vector2<f64> {
        Self::add_with(self.kind, &self.params, p)
    }

    /// `add` of the model with these parameters.
    pub(crate) fn add_with(kind: DistortionKind, params: &[f64], p: Vector2<f64>) -> Vector2<f64> {
        let k = |i: usize| params.get(i).copied().unwrap_or(0.0);
        let (x, y) = (p.x, p.y);
        let r2 = x * x + y * y;
        let r4 = r2 * r2;
        let r6 = r4 * r2;
        match kind {
            DistortionKind::RadialK1 => p * (1.0 + k(0) * r2),
            DistortionKind::RadialK3 => p * (1.0 + k(0) * r2 + k(1) * r4 + k(2) * r6),
            DistortionKind::RadialK3Pt => {
                p * ((1.0 + k(0) * r2 + k(1) * r4 + k(2) * r6) / (1.0 + k(0) + k(1) + k(2)))
            }
            DistortionKind::Brown => {
                let (t1, t2) = (k(3), k(4));
                let radial = k(0) * r2 + k(1) * r4 + k(2) * r6;
                let tangential_x = t2 * (r2 + 2.0 * x * x) + 2.0 * t1 * x * y;
                let tangential_y = t1 * (r2 + 2.0 * y * y) + 2.0 * t2 * x * y;
                Vector2::new(x + x * radial + tangential_x, y + y * radial + tangential_y)
            }
            DistortionKind::Fisheye => {
                let r = x.hypot(y);
                if r < 1e-8 {
                    return p;
                }
                let theta = r.atan();
                let theta2 = theta * theta;
                let theta3 = theta2 * theta;
                let theta4 = theta2 * theta2;
                let theta5 = theta4 * theta;
                let theta6 = theta3 * theta3;
                let theta7 = theta6 * theta;
                let theta8 = theta4 * theta4;
                let theta9 = theta8 * theta;
                let distorted =
                    theta + k(0) * theta3 + k(1) * theta5 + k(2) * theta7 + k(3) * theta9;
                p * (distorted / r)
            }
            DistortionKind::Fisheye1 => {
                let r = r2.sqrt();
                if k(0) * r < 1e-8 {
                    return p;
                }
                p * (((2.0 * r * (0.5 * k(0)).tan()).atan() / k(0)) / r)
            }
        }
    }
}

impl Undistortion {
    /// The distorted position, in pixels, of an undistorted one: what `undistort` takes back.
    pub fn distort(&self, p: Vector2<f64>) -> Vector2<f64> {
        let (center, ratio) = self.frame();
        let normalized = Vector2::new(
            (p.x - center.x) / self.diagonal,
            (p.y - center.y) / (self.diagonal * ratio),
        );
        let distorted = self.distort_normalized(normalized);
        Vector2::new(
            distorted.x * self.diagonal + center.x,
            distorted.y * self.diagonal * ratio + center.y,
        )
    }

    /// The models only go from distorted to undistorted, so this is solved by Newton's method.
    /// Upstream's stops there too, converged or not.
    fn distort_normalized(&self, mut target: Vector2<f64>) -> Vector2<f64> {
        if self.kind == UndistortionKind::Anamorphic4Fisheye {
            target = self.to_equidistant(target);
        }
        let mut p = target;
        let mut difference = self.undistort_polynomial(p) - target;
        let mut steps = 0;
        // A NaN is not above the limit and stops it.
        while difference.norm() > 1e-8 && steps <= 100 {
            let j = self.polynomial_jacobian(p);
            let scale = 1.0 / (j.m11 * j.m22 - j.m12 * j.m21);
            let inverse = Matrix2::new(j.m22, -j.m12, -j.m21, j.m11) * scale;
            p -= inverse * difference;
            difference = self.undistort_polynomial(p) - target;
            steps += 1;
        }
        p
    }

    /// The derivative of `undistort_normalized` with respect to its point.
    pub(crate) fn undistort_jacobian(&self, p: Vector2<f64>) -> Matrix2<f64> {
        let polynomial = self.polynomial_jacobian(p);
        match self.kind {
            UndistortionKind::Anamorphic4Fisheye => {
                self.rectilinear_jacobian(self.undistort_polynomial(p)) * polynomial
            }
            _ => polynomial,
        }
    }

    /// The derivative of `to_rectilinear`.
    pub(crate) fn rectilinear_jacobian(&self, p: Vector2<f64>) -> Matrix2<f64> {
        let focal = self.fisheye_focal();
        let r = p.norm();
        if !in_front(focal, r) {
            return Matrix2::repeat(f64::NAN);
        }
        if r < SMALL_RADIUS {
            return Matrix2::identity();
        }
        let (sin, cos) = (r / focal).sin_cos();
        let factor = focal * (sin / cos) / r;
        let slope = (1.0 / (cos * cos) - factor) / r;
        Matrix2::identity() * factor + p * p.transpose() * (slope / r)
    }

    /// The derivative of `undistort_polynomial`.
    fn polynomial_jacobian(&self, p: Vector2<f64>) -> Matrix2<f64> {
        let k = |i: usize| self.params.get(i).copied().unwrap_or(0.0);
        let (x, y) = (p.x, p.y);
        let (x2, y2) = (x * x, y * y);
        let r2 = x2 + y2;
        let r4 = r2 * r2;
        match self.kind {
            UndistortionKind::RadialK3 => {
                if r2 < 1e-21 {
                    return Matrix2::identity();
                }
                let factor = 1.0 + k(0) * r2 + k(1) * r4 + k(2) * (r4 * r2);
                let slope = 2.0 * k(0) + 4.0 * k(1) * r2 + 6.0 * k(2) * r4;
                Matrix2::new(
                    factor + x * slope * x,
                    x * slope * y,
                    y * slope * x,
                    factor + y * slope * y,
                )
            }
            UndistortionKind::Anamorphic4 | UndistortionKind::Anamorphic4Fisheye => {
                let (phi, squeeze_x, squeeze_y) = (k(10), k(11), k(12));
                let ratio = self.pixel_aspect_ratio();
                let (sin, cos) = phi.sin_cos();
                let (u, v) = (x / ratio, y);
                let (u, v) = (cos * u - sin * v, sin * u + cos * v);
                // The model in the lens's own axes, as polynomials of `u` and `v`.
                let (uu, vv) = (u * u, v * v);
                let terms = |i: usize| {
                    let (c02, c22, c04, c24, c44) = (k(i), k(i + 2), k(i + 4), k(i + 6), k(i + 8));
                    [
                        c02 + c22,
                        c02 - c22,
                        c04 + c24 + c44,
                        2.0 * c04 - 6.0 * c44,
                        c04 - c24 + c44,
                    ]
                };
                // The factor of one coordinate, and its derivatives by `u` and by `v`.
                let factor = |[cxx, cyy, cxxxx, cxxyy, cyyyy]: [f64; 5]| {
                    (
                        1.0 + uu * cxx
                            + vv * cyy
                            + uu * uu * cxxxx
                            + uu * vv * cxxyy
                            + vv * vv * cyyyy,
                        cxx * (2.0 * u) + cxxxx * (4.0 * u * uu) + cxxyy * (2.0 * u * vv),
                        cyy * (2.0 * v) + cxxyy * (2.0 * v * uu) + cyyyy * (4.0 * v * vv),
                    )
                };
                let (fx, fx_u, fx_v) = factor(terms(0));
                let (fy, fy_u, fy_v) = factor(terms(1));
                let model = Matrix2::new(fx + u * fx_u, u * fx_v, v * fy_u, fy + v * fy_v);
                let out = Matrix2::new(cos, sin, -sin, cos);
                let squeeze = Matrix2::new(ratio * squeeze_x, 0.0, 0.0, squeeze_y);
                let turn = Matrix2::new(cos, -sin, sin, cos);
                let widen = Matrix2::new(1.0 / ratio, 0.0, 0.0, 1.0);
                out * squeeze * model * turn * widen
            }
            UndistortionKind::ClassicLd => {
                let (c2, squeeze, cx, cy, c4) = (k(0), k(1), k(2), k(3), k(4));
                let (cxx, cxy) = (c2 / squeeze, (c2 + cx) / squeeze);
                let (cxxx, cxxy, cxyy) = (c4 / squeeze, 2.0 * c4 / squeeze, c4 / squeeze);
                let (cyx, cyy) = (c2 + cy, c2);
                let (cyxx, cyyx, cyyy) = (c4, 2.0 * c4, c4);
                let (x3, y3) = (x2 * x, y2 * y);
                let (x4, y4, x2y2) = (x2 * x2, y2 * y2, x2 * y2);
                let fx = 1.0 + cxx * x2 + cxy * y2 + cxxx * x4 + cxxy * x2y2 + cxyy * y4;
                let fy = 1.0 + cyx * x2 + cyy * y2 + cyxx * x4 + cyyx * x2y2 + cyyy * y4;
                let fx_x = cxx * 2.0 * x + cxxx * 4.0 * x3 + cxxy * 2.0 * x * y2;
                let fx_y = cxy * 2.0 * y + cxxy * 2.0 * y * x2 + cxyy * 4.0 * y3;
                let fy_x = cyx * 2.0 * x + cyxx * 4.0 * x3 + cyyx * 2.0 * x * y2;
                let fy_y = cyy * 2.0 * y + cyyx * 2.0 * y * x2 + cyyy * 4.0 * y3;
                Matrix2::new(fx + x * fx_x, x * fx_y, y * fy_x, fy + y * fy_y)
            }
            UndistortionKind::Radial4 => {
                let (c2, u1, v1, c4, u3, v3) = (k(0), k(1), -k(2), k(3), k(4), -k(5));
                let (phi, bending) = (-k(6), k(7));
                let q = (1.0 + bending).sqrt();
                let (sin, cos) = phi.sin_cos();
                let m11 = cos * cos * q + sin * sin / q;
                let m12 = (q - 1.0 / q) * cos * sin;
                let m22 = cos * cos / q + sin * sin * q;
                let radial = c2 * r2 + c4 * r4;
                let slope = 2.0 * c2 + 4.0 * c4 * r2;
                let u = u1 + u3 * r2;
                let v = v1 + v3 * r2;
                let inner = Matrix2::new(
                    1.0 + radial
                        + x2 * slope
                        + 6.0 * x * u
                        + 2.0 * u3 * x * (3.0 * x2 + y2)
                        + 2.0 * y * v
                        + 4.0 * v3 * x2 * y,
                    x * y * slope
                        + 2.0 * y * u
                        + 2.0 * u3 * y * (3.0 * x2 + y2)
                        + 2.0 * x * v
                        + 4.0 * v3 * x * y2,
                    x * y * slope
                        + 2.0 * x * v
                        + 2.0 * v3 * x * (x2 + 3.0 * y2)
                        + 2.0 * y * u
                        + 4.0 * u3 * x2 * y,
                    1.0 + radial
                        + y2 * slope
                        + 6.0 * y * v
                        + 2.0 * v3 * y * (x2 + 3.0 * y2)
                        + 2.0 * x * u
                        + 4.0 * u3 * x * y2,
                );
                Matrix2::new(m11, m12, m12, m22) * inner
            }
        }
    }
}

impl Intrinsic {
    /// Adds the distortion to a point of the camera plane.
    pub fn add_distortion(&self, mut p: Vector2<f64>) -> Vector2<f64> {
        if let Some(distortion) = &self.distortion {
            p = distortion.add(p);
        }
        if let Some(undistortion) = &self.undistortion {
            p = self.image_to_camera(undistortion.distort(self.camera_to_image(p)));
        }
        p
    }

    /// The pixel at which the camera sees a point given in its own frame, `R (X - C)`. A point
    /// behind a pinhole camera gets a pixel too, as upstream gives it one.
    pub fn project(&self, point: Vector3<f64>) -> Vector2<f64> {
        let mut p = self.plane_point(point);
        // Longitude and latitude are never distorted.
        if self.projection != Projection::Equirectangular {
            p = self.add_distortion(p);
        }
        self.camera_to_image(p)
    }

    /// Where the camera would see the point if it had no distortion.
    pub fn project_ideal(&self, point: Vector3<f64>) -> Vector2<f64> {
        self.camera_to_image(self.plane_point(point))
    }

    /// Where the camera plane has a point, before distortion.
    fn plane_point(&self, point: Vector3<f64>) -> Vector2<f64> {
        match self.projection {
            Projection::Pinhole => Vector2::new(point.x / point.z, point.y / point.z),
            Projection::Equidistant(_) => self.equidistant_point(point),
            Projection::Equirectangular => {
                let ray = point.normalize();
                Vector2::new(ray.x.atan2(ray.z), ray.y.asin())
            }
        }
    }

    /// Where an equidistant camera's plane has a point, before distortion: the inverse of
    /// `unit_sphere_ray`.
    fn equidistant_point(&self, point: Vector3<f64>) -> Vector2<f64> {
        let axial = (point.x * point.x + point.y * point.y)
            .sqrt()
            .atan2(point.z);
        let radial = point.y.atan2(point.x);
        let radius = axial / (0.5 * self.equidistant_field());
        Vector2::new(radial.cos() * radius, radial.sin() * radius)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::CameraModel;

    pub(crate) fn distortion(kind: DistortionKind) -> Distortion {
        let mut distortion = Distortion::new(kind);
        distortion.params = match kind {
            DistortionKind::RadialK1 => vec![-0.1],
            DistortionKind::RadialK3 | DistortionKind::RadialK3Pt => vec![-0.1, 0.02, -0.003],
            DistortionKind::Brown => vec![-0.1, 0.02, -0.003, 0.001, -0.002],
            DistortionKind::Fisheye => vec![0.02, -0.01, 0.003, -0.001],
            DistortionKind::Fisheye1 => vec![0.8],
        };
        distortion
    }

    pub(crate) fn undistortion(kind: UndistortionKind) -> Undistortion {
        let mut undistortion = Undistortion::new(kind, 4000, 3000);
        undistortion.params = match kind {
            UndistortionKind::RadialK3 => vec![-0.1, 0.02, -0.003],
            UndistortionKind::Anamorphic4 => vec![
                0.03, -0.02, 0.01, 0.015, -0.008, 0.006, 0.004, -0.003, 0.002, 0.001, 0.2, 1.02,
                0.98,
            ],
            UndistortionKind::Anamorphic4Fisheye => vec![
                0.03, -0.02, 0.01, 0.015, -0.008, 0.006, 0.004, -0.003, 0.002, 0.001, 0.2, 1.02,
                0.98, 1.5,
            ],
            UndistortionKind::ClassicLd => vec![0.05, 1.1, 0.01, -0.02, 0.004],
            UndistortionKind::Radial4 => {
                vec![0.05, 0.004, -0.003, -0.01, 0.002, 0.001, 0.3, 0.02]
            }
        };
        undistortion.offset = Vector2::new(12.0, -7.0);
        undistortion.set_pixel_aspect_ratio(1.3);
        undistortion
    }

    const POINTS: [[f64; 2]; 5] = [
        [0.3, -0.2],
        [-0.5, 0.4],
        [0.05, 0.6],
        [1e-12, 0.0],
        [0.0, 0.0],
    ];

    pub(crate) const DISTORTIONS: [DistortionKind; 6] = [
        DistortionKind::RadialK1,
        DistortionKind::RadialK3,
        DistortionKind::RadialK3Pt,
        DistortionKind::Brown,
        DistortionKind::Fisheye,
        DistortionKind::Fisheye1,
    ];

    #[test]
    fn adding_is_taken_back_by_removing() {
        for kind in DISTORTIONS {
            let distortion = distortion(kind);
            for p in POINTS.map(Vector2::from) {
                let back = distortion.remove(distortion.add(p));
                // Removing is only as exact as its search.
                assert!((back - p).norm() < 1e-4, "{kind:?} at {p}: {back}");
            }
        }
    }

    pub(crate) const UNDISTORTIONS: [UndistortionKind; 5] = [
        UndistortionKind::RadialK3,
        UndistortionKind::Anamorphic4,
        UndistortionKind::ClassicLd,
        UndistortionKind::Radial4,
        UndistortionKind::Anamorphic4Fisheye,
    ];

    #[test]
    fn distorting_is_taken_back_by_undistorting() {
        for kind in UNDISTORTIONS {
            let undistortion = undistortion(kind);
            for p in [[100.0, 200.0], [2000.0, 1500.0], [3900.0, 2800.0]].map(Vector2::from) {
                let back = undistortion.undistort(undistortion.distort(p));
                assert!((back - p).norm() < 1e-4, "{kind:?} at {p}: {back}");
            }
        }
    }

    #[test]
    fn the_undistortion_derivatives_are_those_of_the_model() {
        for kind in UNDISTORTIONS {
            let undistortion = undistortion(kind);
            for p in POINTS.map(Vector2::from) {
                let h = 1e-6;
                let column = |step: Vector2<f64>| {
                    (undistortion.undistort_normalized(p + step)
                        - undistortion.undistort_normalized(p - step))
                        / (2.0 * h)
                };
                let numeric = Matrix2::from_columns(&[
                    column(Vector2::new(h, 0.0)),
                    column(Vector2::new(0.0, h)),
                ]);
                let found = undistortion.undistort_jacobian(p);
                assert!(
                    (found - numeric).abs().max() < 1e-8,
                    "{kind:?} at {p}: {found} and {numeric}"
                );
            }
        }
    }

    fn fisheye_step(focal: f64) -> Undistortion {
        let mut undistortion = Undistortion::new(UndistortionKind::Anamorphic4Fisheye, 1920, 1080);
        undistortion.params[13] = focal;
        undistortion
    }

    #[test]
    fn a_very_long_fisheye_is_the_anamorphic_lens() {
        let plain = undistortion(UndistortionKind::Anamorphic4);
        let mut fisheye = undistortion(UndistortionKind::Anamorphic4Fisheye);
        fisheye.params[13] = 1e8;
        for p in [[100.0, 200.0], [2000.0, 1500.0], [3900.0, 2800.0]].map(Vector2::from) {
            assert!((fisheye.undistort(p) - plain.undistort(p)).norm() < 1e-6);
        }
    }

    #[test]
    fn the_fisheye_step_is_that_from_an_angle_to_its_tangent() {
        let found = fisheye_step(1.0).undistort_normalized(Vector2::new(0.3, 0.4));
        let expected = Vector2::new(0.3, 0.4) * (0.5f64.tan() / 0.5);
        assert!((found - expected).norm() < 1e-12);
        // The same in every direction of the scene, on squeezed pixels too.
        let mut squeezed = fisheye_step(0.8);
        squeezed.set_pixel_aspect_ratio(2.0);
        let (center, _) = squeezed.frame();
        let right = squeezed.undistort(center + Vector2::new(300.0, 0.0)) - center;
        let down = squeezed.undistort(center + Vector2::new(0.0, 600.0)) - center;
        assert!(right.x > 303.0 && (right.x - down.y / 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_fisheye_has_no_place_for_what_is_beside_the_camera() {
        let nan = |p: Vector2<f64>| p.x.is_nan() && p.y.is_nan();
        assert!(nan(
            fisheye_step(0.5).undistort_normalized(Vector2::new(0.8, 0.0))
        ));
        for focal in [0.0, -1.0] {
            for p in [Vector2::new(0.3, 0.1), Vector2::zeros()] {
                let lens = fisheye_step(focal);
                assert!(nan(lens.undistort_normalized(p)) && nan(lens.distort_normalized(p)));
                assert!(lens.undistort_jacobian(p).iter().all(|v| v.is_nan()));
            }
        }
    }

    #[test]
    fn the_residual_scaling_is_what_the_fisheye_step_magnifies() {
        let lens = fisheye_step(1.0);
        let (center, _) = lens.frame();
        let found = lens.residual_scaling(center + Vector2::new(0.5 * lens.diagonal, 0.0));
        let expected = Matrix2::new(1.25, 0.0, 0.0, 0.5 / 0.5f64.atan());
        assert!((found.unwrap() - expected).abs().max() < 1e-12);
        assert_eq!(lens.residual_scaling(center), Some(Matrix2::identity()));
        let plain = undistortion(UndistortionKind::Anamorphic4);
        assert_eq!(plain.residual_scaling(center), None);
    }

    #[test]
    fn a_fisheye_measures_its_plane_in_radii_of_its_circle() {
        let mut camera = Intrinsic::new(CameraModel::Equidistant, None, None, 4000, 3000);
        camera.scale = Vector2::new(1700.0, 1700.0);
        let Projection::Equidistant(circle) = &mut camera.projection else {
            unreachable!()
        };
        circle.radius = 1200.0;
        // At half the field of view, a point falls on the circle.
        let half = 0.5 * camera.equidistant_field();
        let seen = camera.project(Vector3::new(half.sin(), 0.0, half.cos()));
        assert!(
            (seen - Vector2::new(3200.0, 1500.0)).norm() < 1e-9,
            "{seen}"
        );
    }

    #[test]
    fn a_point_is_seen_along_the_ray_to_it() {
        for model in [
            CameraModel::Pinhole,
            CameraModel::Equidistant,
            CameraModel::Equirectangular,
        ] {
            let mut camera =
                Intrinsic::new(model, Some(DistortionKind::RadialK3), None, 4000, 3000);
            camera.scale = match model {
                CameraModel::Equirectangular => Vector2::new(4000.0 / 6.3, 3000.0 / 3.15),
                _ => Vector2::new(1700.0, 1700.0),
            };
            camera.offset = Vector2::new(11.0, -4.0);
            if let Some(distortion) = &mut camera.distortion {
                distortion.params = vec![-0.02, 0.003, -0.0002];
            }
            for point in [[0.4, -0.3, 2.0], [-1.0, 0.8, 3.0], [0.0, 0.0, 5.0]].map(Vector3::from) {
                let ray = camera.back_project(camera.project(point));
                assert!(
                    (ray - point.normalize()).norm() < 1e-4,
                    "{model:?} at {point}: {ray}"
                );
            }
        }
    }
}
