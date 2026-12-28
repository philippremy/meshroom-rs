//! From observed (distorted) positions to those of the ideal camera.

use crate::Projection;
use nalgebra::{Matrix2, Matrix3, Vector2, Vector3};

use crate::{Distortion, DistortionKind, Intrinsic, Undistortion, UndistortionKind};

/// The squared undistorted radius which `distorted_squared` maps to `target`, by bisection.
fn solve_radius(target: f64, epsilon: f64, distorted_squared: impl Fn(f64) -> f64) -> f64 {
    // Bounds that cannot be found, with a model that folds back, would loop forever.
    const WIDENINGS: usize = 2000;
    let (mut low, mut high) = (target, target);
    for _ in 0..WIDENINGS {
        if distorted_squared(low) <= target {
            break;
        }
        low /= 1.05;
    }
    for _ in 0..WIDENINGS {
        if distorted_squared(high) >= target {
            break;
        }
        high *= 1.05;
    }
    while epsilon < high - low {
        let middle = 0.5 * (low + high);
        if middle <= low || middle >= high {
            break;
        }
        if distorted_squared(middle) > target {
            high = middle;
        } else {
            low = middle;
        }
    }
    0.5 * (low + high)
}

/// Below this, a point is taken to be on the lens's axis.
pub(crate) const SMALL_RADIUS: f64 = 1e-12;

/// Whether a point of an equidistant image is less than 90 degrees from the axis.
pub(crate) fn in_front(focal: f64, r: f64) -> bool {
    focal > 0.0 && r / focal < std::f64::consts::FRAC_PI_2
}

impl Distortion {
    /// The undistorted position, in the camera plane, of a distorted one.
    pub fn remove(&self, p: Vector2<f64>) -> Vector2<f64> {
        Self::remove_with(self.kind, &self.params, p)
    }

    /// `remove` of the model with these parameters.
    pub(crate) fn remove_with(
        kind: DistortionKind,
        params: &[f64],
        p: Vector2<f64>,
    ) -> Vector2<f64> {
        let k = |i: usize| params.get(i).copied().unwrap_or(0.0);
        let r2 = p.x * p.x + p.y * p.y;
        let radial = |epsilon: f64, coefficient: &dyn Fn(f64) -> f64| {
            if r2 == 0.0 {
                return p;
            }
            let squared = solve_radius(r2, epsilon, |x| {
                let c = coefficient(x);
                x * (c * c)
            });
            p * (squared / r2).sqrt()
        };
        match kind {
            DistortionKind::RadialK1 => radial(1e-8, &|x| 1.0 + x * k(0)),
            DistortionKind::RadialK3 => radial(1e-8, &|x| 1.0 + x * (k(0) + x * (k(1) + x * k(2)))),
            DistortionKind::RadialK3Pt => radial(1e-12, &|x| {
                (1.0 + k(0) * x + k(1) * (x * x) + k(2) * (x * x * x)) / (1.0 + k(0) + k(1) + k(2))
            }),
            DistortionKind::Brown => Self::remove_brown(params, p),
            DistortionKind::Fisheye => {
                let distorted = p.x.hypot(p.y);
                if distorted <= 1e-8 {
                    return p;
                }
                let mut theta = distorted;
                for _ in 0..20 {
                    let t2 = theta * theta;
                    let t4 = t2 * t2;
                    let t6 = t4 * t2;
                    let t8 = t6 * t2;
                    theta = distorted / (1.0 + k(0) * t2 + k(1) * t4 + k(2) * t6 + k(3) * t8);
                }
                p * (theta.tan() / distorted)
            }
            DistortionKind::Fisheye1 => {
                let r = p.x.hypot(p.y);
                if k(0) * r < 1e-8 {
                    return p;
                }
                p * (0.5 * (r * k(0)).tan() / ((0.5 * k(0)).tan() * r))
            }
        }
    }

    /// Brown's model is inverted by Newton's method.
    fn remove_brown(params: &[f64], p: Vector2<f64>) -> Vector2<f64> {
        let k = |i: usize| params.get(i).copied().unwrap_or(0.0);
        let (k1, k2, k3, t1, t2) = (k(0), k(1), k(2), k(3), k(4));
        let add = |q: Vector2<f64>| {
            let (x, y) = (q.x, q.y);
            let r2 = x * x + y * y;
            let r4 = r2 * r2;
            let radial = k1 * r2 + k2 * r4 + k3 * (r4 * r2);
            Vector2::new(
                x + x * radial + t2 * (r2 + 2.0 * x * x) + 2.0 * t1 * x * y,
                y + y * radial + t1 * (r2 + 2.0 * y * y) + 2.0 * t2 * x * y,
            )
        };
        let jacobian = |q: Vector2<f64>| {
            let (x, y) = (q.x, q.y);
            let r2 = x * x + y * y;
            let r4 = r2 * r2;
            let radial = k1 * r2 + k2 * r4 + k3 * (r4 * r2);
            let slope = k1 + 2.0 * k2 * r2 + 3.0 * k3 * r4;
            let mixed = 2.0 * x * y * slope + 2.0 * x * t1 + 2.0 * y * t2;
            Matrix2::new(
                radial + 2.0 * x * x * slope + 6.0 * x * t2 + 2.0 * y * t1 + 1.0,
                mixed,
                mixed,
                radial + 2.0 * x * t2 + 2.0 * y * y * slope + 6.0 * y * t1 + 1.0,
            )
        };
        let mut q = p;
        let mut difference = add(q) - p;
        for _ in 0..11 {
            if difference.norm() <= 1e-8 {
                break;
            }
            let Some(inverse) = jacobian(q).try_inverse() else {
                break;
            };
            q -= inverse * difference;
            difference = add(q) - p;
        }
        q
    }
}

impl Undistortion {
    /// The distortion's centre in pixels, and the ratio that widens the normalised `y`.
    pub(crate) fn frame(&self) -> (Vector2<f64>, f64) {
        let (width, height) = self.size();
        // Whole pixels, as upstream computes the image centre.
        let center = Vector2::new(f64::from(width / 2), f64::from(height / 2)) + self.offset;
        let ratio = if self.is_desqueezed() {
            1.0
        } else {
            self.pixel_aspect_ratio()
        };
        (center, ratio)
    }

    /// The undistorted position, in pixels, of a distorted one.
    pub fn undistort(&self, p: Vector2<f64>) -> Vector2<f64> {
        let (center, ratio) = self.frame();
        let normalized = Vector2::new(
            (p.x - center.x) / self.diagonal,
            (p.y - center.y) / (ratio * self.diagonal),
        );
        let undistorted = self.undistort_normalized(normalized);
        Vector2::new(
            undistorted.x * self.diagonal + center.x,
            undistorted.y * self.diagonal * ratio + center.y,
        )
    }

    pub(crate) fn undistort_normalized(&self, p: Vector2<f64>) -> Vector2<f64> {
        let undistorted = self.undistort_polynomial(p);
        match self.kind {
            UndistortionKind::Anamorphic4Fisheye => self.to_rectilinear(undistorted),
            _ => undistorted,
        }
    }

    /// The focal length of the step from an equidistant image, for the lens that has one.
    pub(crate) fn fisheye_focal(&self) -> f64 {
        self.params.get(13).copied().unwrap_or(0.0)
    }

    /// From an equidistant to a rectilinear image. What is 90 degrees or more from the axis has no
    /// place in that, and becomes NaN.
    fn to_rectilinear(&self, p: Vector2<f64>) -> Vector2<f64> {
        let focal = self.fisheye_focal();
        let r = p.norm();
        if !in_front(focal, r) {
            return Vector2::repeat(f64::NAN);
        }
        if r < SMALL_RADIUS {
            return p;
        }
        p * (focal * (r / focal).tan() / r)
    }

    /// The inverse of `to_rectilinear`.
    pub(crate) fn to_equidistant(&self, p: Vector2<f64>) -> Vector2<f64> {
        let focal = self.fisheye_focal();
        // A NaN is not above zero either.
        if focal.is_nan() || focal <= 0.0 {
            return Vector2::repeat(f64::NAN);
        }
        let r = p.norm();
        if r < SMALL_RADIUS {
            return p;
        }
        p * (focal * (r / focal).atan() / r)
    }

    /// How much the step to a rectilinear image magnifies there, at an undistorted pixel, along x
    /// and y as they are in the scene (`y` divided by the pixels' aspect ratio). `None` for lenses
    /// without that step. A calibration divides its residuals by it, or the edges would count most.
    pub fn residual_scaling(&self, p: Vector2<f64>) -> Option<Matrix2<f64>> {
        if self.kind != UndistortionKind::Anamorphic4Fisheye {
            return None;
        }
        let focal = self.fisheye_focal();
        let (center, ratio) = self.frame();
        let p = p - center;
        let p = Vector2::new(p.x / self.diagonal, p.y / (ratio * self.diagonal));
        let r = p.norm();
        if r < SMALL_RADIUS || focal <= 0.0 {
            return Some(Matrix2::identity());
        }
        let rho = r / focal;
        let along = p / r;
        let across = Vector2::new(-along.y, along.x);
        let (radial, tangential) = (1.0 + rho * rho, rho / rho.atan());
        Some(along * along.transpose() * radial + across * across.transpose() * tangential)
    }

    /// The model's polynomial, which all have.
    pub(crate) fn undistort_polynomial(&self, p: Vector2<f64>) -> Vector2<f64> {
        let k = |i: usize| self.params.get(i).copied().unwrap_or(0.0);
        let (x, y) = (p.x, p.y);
        let (x2, y2) = (x * x, y * y);
        let r2 = x2 + y2;
        let r4 = r2 * r2;
        match self.kind {
            UndistortionKind::RadialK3 => p * (1.0 + k(0) * r2 + k(1) * r4 + k(2) * (r4 * r2)),
            UndistortionKind::Anamorphic4 | UndistortionKind::Anamorphic4Fisheye => {
                let (phi, squeeze_x, squeeze_y) = (k(10), k(11), k(12));
                let ratio = self.pixel_aspect_ratio();
                let (sin, cos) = phi.sin_cos();
                let (u, v) = (x / ratio, y);
                let (u, v) = (cos * u - sin * v, sin * u + cos * v);
                let r2 = u * u + v * v;
                let r4 = r2 * r2;
                let theta = v.atan2(u);
                let c2 = (2.0 * theta).cos();
                let c4 = (4.0 * theta).cos();
                let coefficient = |i: usize| {
                    1.0 + k(i) * r2
                        + k(i + 4) * r4
                        + k(i + 2) * r2 * c2
                        + k(i + 6) * r4 * c2
                        + k(i + 8) * r4 * c4
                };
                let u = u * coefficient(0) * ratio * squeeze_x;
                let v = v * coefficient(1) * squeeze_y;
                Vector2::new(cos * u + sin * v, -sin * u + cos * v)
            }
            UndistortionKind::ClassicLd => {
                let (c2, squeeze, cx, cy, c4) = (k(0), k(1), k(2), k(3), k(4));
                let (x4, y4, x2y2) = (x2 * x2, y2 * y2, x2 * y2);
                Vector2::new(
                    x * (1.0
                        + c2 / squeeze * x2
                        + (c2 + cx) / squeeze * y2
                        + c4 / squeeze * x4
                        + 2.0 * c4 / squeeze * x2y2
                        + c4 / squeeze * y4),
                    y * (1.0 + (c2 + cy) * x2 + c2 * y2 + c4 * x4 + 2.0 * c4 * x2y2 + c4 * y4),
                )
            }
            UndistortionKind::Radial4 => {
                let (c2, u1, v1, c4, u3, v3) = (k(0), k(1), -k(2), k(3), k(4), -k(5));
                let (phi, bending) = (-k(6), k(7));
                let q = (1.0 + bending).sqrt();
                let (sin, cos) = phi.sin_cos();
                let m11 = cos * cos * q + sin * sin / q;
                let m12 = (q - 1.0 / q) * cos * sin;
                let m22 = cos * cos / q + sin * sin * q;
                let xy = x * y;
                let radial = 1.0 + c2 * r2 + c4 * r4;
                let u = x * radial + (r2 + 2.0 * x2) * (u1 + u3 * r2) + 2.0 * xy * (v1 + v3 * r2);
                let v = y * radial + (r2 + 2.0 * y2) * (v1 + v3 * r2) + 2.0 * xy * (u1 + u3 * r2);
                Vector2::new(m11 * u + m12 * v, m12 * u + m22 * v)
            }
        }
    }
}

impl Intrinsic {
    /// Whether observed positions differ from those of the ideal camera.
    pub fn has_distortion(&self) -> bool {
        self.distortion.is_some() || self.undistortion.is_some()
    }

    /// In pixels, from the image's corner.
    pub fn principal_point(&self) -> Vector2<f64> {
        self.offset + Vector2::new(f64::from(self.width) * 0.5, f64::from(self.height) * 0.5)
    }

    /// From pixels to the camera plane. An equidistant camera's plane is measured in radii of
    /// its image circle, not in focal lengths.
    pub fn image_to_camera(&self, p: Vector2<f64>) -> Vector2<f64> {
        let from_center = p - self.principal_point();
        match &self.projection {
            Projection::Equidistant(circle) => from_center / circle.radius,
            _ => from_center.component_div(&self.scale),
        }
    }

    /// From the camera plane to pixels.
    pub fn camera_to_image(&self, p: Vector2<f64>) -> Vector2<f64> {
        let from_center = match &self.projection {
            Projection::Equidistant(circle) => p * circle.radius,
            _ => p.component_mul(&self.scale),
        };
        from_center + self.principal_point()
    }

    /// Removes the distortion from a point of the camera plane.
    pub fn remove_distortion(&self, mut p: Vector2<f64>) -> Vector2<f64> {
        if let Some(undistortion) = &self.undistortion {
            p = self.image_to_camera(undistortion.undistort(self.camera_to_image(p)));
        }
        if let Some(distortion) = &self.distortion {
            p = distortion.remove(p);
        }
        p
    }

    /// Where the ideal camera would have seen the point observed at `p`, both in pixels.
    pub fn undistorted_pixel(&self, p: Vector2<f64>) -> Vector2<f64> {
        self.camera_to_image(self.remove_distortion(self.image_to_camera(p)))
    }

    /// The matrix K, from camera coordinates to pixels.
    pub fn calibration_matrix(&self) -> Matrix3<f64> {
        let center = self.principal_point();
        Matrix3::new(
            self.scale.x,
            0.0,
            center.x,
            0.0,
            self.scale.y,
            center.y,
            0.0,
            0.0,
            1.0,
        )
    }

    /// The unit direction, in the camera's frame, along which a pixel is seen.
    pub fn back_project(&self, pixel: Vector2<f64>) -> Vector3<f64> {
        let p = self.remove_distortion(self.image_to_camera(pixel));
        match self.projection {
            Projection::Pinhole => Vector3::new(p.x, p.y, 1.0).normalize(),
            Projection::Equidistant(_) => self.unit_sphere_ray(p),
            // Longitude and latitude.
            Projection::Equirectangular => {
                let (longitude, latitude) = (p.x, p.y);
                Vector3::new(
                    latitude.cos() * longitude.sin(),
                    latitude.sin(),
                    latitude.cos() * longitude.cos(),
                )
            }
        }
    }

    /// The angle that a distance of `pixels` at the middle of the image covers.
    pub fn pixel_to_angle(&self, pixels: f64) -> f64 {
        let center = Vector2::new(f64::from(self.width), f64::from(self.height)) * 0.5;
        let middle = self.back_project(center);
        [Vector2::new(pixels, 0.0), Vector2::new(0.0, pixels)]
            .map(|offset| {
                let other = self.back_project(center + offset);
                middle.cross(&other).norm().atan2(middle.dot(&other))
            })
            .into_iter()
            .fold(0.0, f64::max)
    }

    /// The probability that a random point of the image is within a pixel of a given one,
    /// for the a-contrario estimation of poses.
    pub fn pixel_probability(&self) -> f64 {
        match self.projection {
            // The angle of one pixel, as a share of the field of view.
            Projection::Pinhole => {
                let focal = self.sensor_height * self.scale.y / f64::from(self.height);
                let field = 2.0 * (self.sensor_height / 2.0).atan2(focal);
                (1.0 / self.scale.x).atan() / field
            }
            Projection::Equidistant(_) | Projection::Equirectangular => 1.0 / f64::from(self.width),
        }
    }

    /// The angle an equidistant camera sees across its smaller sensor side.
    pub(crate) fn equidistant_field(&self) -> f64 {
        let sensor = self.sensor_width.min(self.sensor_height);
        let millimetres =
            self.scale.x * (self.sensor_width / f64::from(self.width.max(self.height)));
        sensor / millimetres
    }

    /// The direction an equidistant camera sees at a point of the camera plane.
    pub fn unit_sphere_ray(&self, p: Vector2<f64>) -> Vector3<f64> {
        let field = self.equidistant_field();
        let radial = p.y.atan2(p.x);
        let axial = p.norm() * 0.5 * field;
        Vector3::new(
            radial.cos() * axial.sin(),
            radial.sin() * axial.sin(),
            axial.cos(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CameraModel;

    #[test]
    fn removing_inverts_adding() {
        let radial = |k: [f64; 3], p: Vector2<f64>| {
            let r2 = p.norm_squared();
            p * (1.0 + r2 * (k[0] + r2 * (k[1] + r2 * k[2])))
        };
        let mut distortion = Distortion::new(DistortionKind::RadialK3);
        distortion.params = vec![-0.1, 0.02, -0.003];
        for p in [
            Vector2::new(0.3, -0.2),
            Vector2::new(-0.5, 0.4),
            Vector2::zeros(),
        ] {
            let distorted = radial([-0.1, 0.02, -0.003], p);
            assert!((distortion.remove(distorted) - p).norm() < 1e-6);
        }

        let mut brown = Distortion::new(DistortionKind::Brown);
        brown.params = vec![-0.1, 0.02, -0.003, 0.001, -0.002];
        let p = Vector2::new(0.3, -0.2);
        let undistorted = brown.remove(p);
        let (x, y) = (undistorted.x, undistorted.y);
        let r2 = x * x + y * y;
        let radial = -0.1 * r2 + 0.02 * r2 * r2 - 0.003 * r2 * r2 * r2;
        let back = Vector2::new(
            x + x * radial - 0.002 * (r2 + 2.0 * x * x) + 0.002 * x * y,
            y + y * radial + 0.001 * (r2 + 2.0 * y * y) - 0.004 * x * y,
        );
        assert!((back - p).norm() < 1e-8);
    }

    #[test]
    fn a_camera_without_distortion_leaves_pixels_alone() {
        let mut camera = Intrinsic::new(
            CameraModel::Pinhole,
            Some(DistortionKind::RadialK3),
            Some(UndistortionKind::Anamorphic4),
            640,
            480,
        );
        camera.scale = Vector2::new(500.0, 500.0);
        let p = Vector2::new(12.5, 400.25);
        assert!((camera.undistorted_pixel(p) - p).norm() < 1e-9);
    }
}
