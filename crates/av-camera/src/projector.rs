//! Projection with its derivatives, for bundle adjustment. The parameters that are refined are
//! given with each call; `Projector` is the rest of the camera.

use nalgebra::{Matrix2, Matrix2x3, Matrix3, Vector2, Vector3};

use crate::{Distortion, DistortionKind, Intrinsic, Projection, Undistortion};

/// The most parameters a distortion model has.
pub const MAX_DISTORTION: usize = 5;

/// A distorted position and its derivatives.
struct Distorted {
    position: Vector2<f64>,
    by_position: Matrix2<f64>,
    /// A column for each parameter the model has.
    by_params: [Vector2<f64>; MAX_DISTORTION],
}

impl Distorted {
    fn unchanged(p: Vector2<f64>) -> Self {
        Self {
            position: p,
            by_position: Matrix2::identity(),
            by_params: Default::default(),
        }
    }

    /// `p` times a factor which depends on its radius. `slope` is the factor's derivative by
    /// the radius, over the radius.
    fn radial<const N: usize>(
        p: Vector2<f64>,
        factor: f64,
        slope: f64,
        by_params: [f64; N],
    ) -> Self {
        let mut columns = [Vector2::zeros(); MAX_DISTORTION];
        for (column, by_param) in columns.iter_mut().zip(by_params) {
            *column = p * by_param;
        }
        Self {
            position: p * factor,
            by_position: Matrix2::identity() * factor + p * p.transpose() * slope,
            by_params: columns,
        }
    }
}

/// `Distortion::add` with its derivatives.
fn distort(kind: DistortionKind, params: &[f64], p: Vector2<f64>) -> Distorted {
    let k = |i: usize| params.get(i).copied().unwrap_or(0.0);
    let r2 = p.norm_squared();
    let r4 = r2 * r2;
    let r6 = r4 * r2;
    match kind {
        DistortionKind::RadialK1 => Distorted::radial(p, 1.0 + k(0) * r2, 2.0 * k(0), [r2]),
        DistortionKind::RadialK3 => Distorted::radial(
            p,
            1.0 + k(0) * r2 + k(1) * r4 + k(2) * r6,
            2.0 * k(0) + 4.0 * k(1) * r2 + 6.0 * k(2) * r4,
            [r2, r4, r6],
        ),
        DistortionKind::RadialK3Pt => {
            let sum = 1.0 + k(0) + k(1) + k(2);
            let factor = (1.0 + k(0) * r2 + k(1) * r4 + k(2) * r6) / sum;
            Distorted::radial(
                p,
                factor,
                (2.0 * k(0) + 4.0 * k(1) * r2 + 6.0 * k(2) * r4) / sum,
                [r2, r4, r6].map(|power| (power - factor) / sum),
            )
        }
        DistortionKind::Brown => {
            let (x, y) = (p.x, p.y);
            let (t1, t2) = (k(3), k(4));
            let factor = 1.0 + k(0) * r2 + k(1) * r4 + k(2) * r6;
            let slope = 2.0 * k(0) + 4.0 * k(1) * r2 + 6.0 * k(2) * r4;
            let mut out = Distorted::radial(p, factor, slope, [r2, r4, r6]);
            out.by_params[3] = Vector2::new(2.0 * x * y, r2 + 2.0 * y * y);
            out.by_params[4] = Vector2::new(r2 + 2.0 * x * x, 2.0 * x * y);
            out.position += out.by_params[3] * t1 + out.by_params[4] * t2;
            let mixed = 2.0 * (x * t1 + y * t2);
            out.by_position += Matrix2::new(
                6.0 * x * t2 + 2.0 * y * t1,
                mixed,
                mixed,
                2.0 * x * t2 + 6.0 * y * t1,
            );
            out
        }
        DistortionKind::Fisheye => {
            let r = r2.sqrt();
            if r < 1e-8 {
                return Distorted::unchanged(p);
            }
            let theta = r.atan();
            let t2 = theta * theta;
            let powers = [t2, t2 * t2, t2 * t2 * t2, t2 * t2 * t2 * t2];
            let mut distorted = 1.0;
            let mut by_theta = 1.0;
            for (i, power) in powers.into_iter().enumerate() {
                distorted += k(i) * power;
                by_theta += (2 * i + 3) as f64 * k(i) * power;
            }
            let factor = distorted * theta / r;
            Distorted::radial(
                p,
                factor,
                (by_theta / (1.0 + r2) - factor) / r2,
                powers.map(|power| power * theta / r),
            )
        }
        DistortionKind::Fisheye1 => {
            let r = r2.sqrt();
            let k = k(0);
            if k < 1e-8 {
                return Distorted::unchanged(p);
            }
            let (sin, cos) = (0.5 * k).sin_cos();
            let widening = 2.0 * sin / cos;
            if k * r < 1e-8 {
                // `add` leaves the point as it is, which makes no difference to it, but its
                // derivative is this.
                return Distorted::radial(p, widening / k, 0.0, [0.0]);
            }
            let tangent = widening * r;
            let by_tangent = 1.0 / (1.0 + tangent * tangent);
            let factor = tangent.atan() / (k * r);
            Distorted::radial(
                p,
                factor,
                (by_tangent * widening / k - factor) / r2,
                [(by_tangent / (cos * cos) - factor) / k],
            )
        }
    }
}

/// How a direction is laid out on the camera plane.
#[derive(Clone, Copy, Debug)]
enum Plane {
    Pinhole,
    Equidistant {
        /// Of the image circle, in pixels.
        radius: f64,
        /// The angle on the circle's edge, times the focal length in pixels along x.
        edge: f64,
    },
    Equirectangular,
}

/// Where a point is seen, in pixels, and the derivatives of that. By the principal point it is
/// the identity.
#[derive(Clone, Debug)]
pub struct Projected {
    pub pixel: Vector2<f64>,
    pub by_scale: Matrix2<f64>,
    /// A column for each parameter the distortion has.
    pub by_distortion: [Vector2<f64>; MAX_DISTORTION],
    pub by_point: Matrix2x3<f64>,
}

/// The unit direction along which a pixel is seen, and its derivatives. By the principal point
/// they are those by the pixel, negated.
#[derive(Clone, Debug)]
pub struct Lifted {
    pub ray: Vector3<f64>,
    pub by_scale: [Vector3<f64>; 2],
    pub by_offset: [Vector3<f64>; 2],
    /// One for each parameter the distortion has.
    pub by_distortion: [Vector3<f64>; MAX_DISTORTION],
}

/// The part of a camera that bundle adjustment does not refine.
#[derive(Clone, Copy, Debug)]
pub struct Projector {
    plane: Plane,
    distortion: Option<DistortionKind>,
    half_size: Vector2<f64>,
}

impl Projector {
    /// The camera without its `Undistortion`.
    pub fn new(intrinsic: &Intrinsic) -> Self {
        let plane = match &intrinsic.projection {
            Projection::Pinhole => Plane::Pinhole,
            Projection::Equidistant(circle) => Plane::Equidistant {
                radius: circle.radius,
                edge: 0.5 * intrinsic.equidistant_field() * intrinsic.scale.x,
            },
            Projection::Equirectangular => Plane::Equirectangular,
        };
        Self {
            plane,
            // Longitude and latitude are never distorted.
            distortion: intrinsic
                .distortion
                .as_ref()
                .map(|d| d.kind)
                .filter(|_| !matches!(plane, Plane::Equirectangular)),
            half_size: Vector2::new(f64::from(intrinsic.width), f64::from(intrinsic.height)) * 0.5,
        }
    }

    /// `Intrinsic::project` for a camera with these parameters.
    pub fn project(
        &self,
        scale: Vector2<f64>,
        offset: Vector2<f64>,
        distortion: &[f64],
        point: Vector3<f64>,
    ) -> Vector2<f64> {
        let mut p = self.lay_out(scale, point);
        if let Some(kind) = self.distortion {
            p = Distortion::add_with(kind, distortion, p);
        }
        p.component_mul(&self.unit(scale)) + offset + self.half_size
    }

    /// The same with its derivatives.
    pub fn differentiate(
        &self,
        scale: Vector2<f64>,
        offset: Vector2<f64>,
        distortion: &[f64],
        point: Vector3<f64>,
    ) -> Projected {
        let p = self.lay_out(scale, point);
        let distorted = match self.distortion {
            Some(kind) => distort(kind, distortion, p),
            None => Distorted::unchanged(p),
        };
        let unit = self.unit(scale);
        let widen = Matrix2::from_diagonal(&unit);
        let by_plane = widen * distorted.by_position;
        let by_scale = match self.plane {
            // The plane's points move in proportion to the focal length along x, and the
            // image circle stays.
            Plane::Equidistant { .. } => {
                Matrix2::from_columns(&[by_plane * p / scale.x, Vector2::zeros()])
            }
            _ => Matrix2::from_diagonal(&distorted.position),
        };
        Projected {
            pixel: distorted.position.component_mul(&unit) + offset + self.half_size,
            by_scale,
            by_distortion: distorted.by_params.map(|c| c.component_mul(&unit)),
            by_point: by_plane * self.lay_out_derivative(scale, point),
        }
    }

    /// `Intrinsic::back_project` for a camera with these parameters.
    pub fn lift(
        &self,
        scale: Vector2<f64>,
        offset: Vector2<f64>,
        distortion: &[f64],
        pixel: Vector2<f64>,
    ) -> Vector3<f64> {
        let mut p = (pixel - offset - self.half_size).component_div(&self.unit(scale));
        if let Some(kind) = self.distortion {
            p = Distortion::remove_with(kind, distortion, p);
        }
        match self.plane {
            Plane::Pinhole => Vector3::new(p.x, p.y, 1.0).normalize(),
            Plane::Equidistant { edge, .. } => {
                let (sin, cos) = (p.norm() * edge / scale.x).sin_cos();
                outward(p.push(0.0)).push(0.0) * sin + Vector3::z() * cos
            }
            Plane::Equirectangular => {
                let (longitude, latitude) = (p.x, p.y);
                Vector3::new(
                    latitude.cos() * longitude.sin(),
                    latitude.sin(),
                    latitude.cos() * longitude.cos(),
                )
            }
        }
    }

    /// The same with its derivatives. They follow from those of the projection, as the ray
    /// keeps its length and is seen at the same pixel whatever the parameters. Where the
    /// projection cannot be turned round they are zero.
    pub fn differentiate_lift(
        &self,
        scale: Vector2<f64>,
        offset: Vector2<f64>,
        distortion: &[f64],
        pixel: Vector2<f64>,
    ) -> Lifted {
        let ray = self.lift(scale, offset, distortion, pixel);
        let seen = self.differentiate(scale, offset, distortion, ray);
        let mut system = Matrix3::zeros();
        system.fixed_rows_mut::<2>(0).copy_from(&seen.by_point);
        system.set_row(2, &ray.transpose());
        let inverse = system
            .try_inverse()
            .filter(|m| m.iter().all(|v| v.is_finite()))
            .unwrap_or_else(Matrix3::zeros);
        let against = |by: Vector2<f64>| -(inverse * by.push(0.0));
        Lifted {
            ray,
            by_scale: [0, 1].map(|i| against(seen.by_scale.column(i).into_owned())),
            by_offset: [Vector2::x(), Vector2::y()].map(against),
            by_distortion: seen.by_distortion.map(against),
        }
    }

    /// The pixels in a unit of the camera plane.
    fn unit(&self, scale: Vector2<f64>) -> Vector2<f64> {
        match self.plane {
            Plane::Equidistant { radius, .. } => Vector2::new(radius, radius),
            _ => scale,
        }
    }

    /// Where the camera plane has a point, before distortion.
    fn lay_out(&self, scale: Vector2<f64>, point: Vector3<f64>) -> Vector2<f64> {
        let (x, y, z) = (point.x, point.y, point.z);
        match self.plane {
            Plane::Pinhole => Vector2::new(x / z, y / z),
            Plane::Equidistant { edge, .. } => {
                let across = x.hypot(y);
                outward(point) * (across.atan2(z) * scale.x / edge)
            }
            Plane::Equirectangular => Vector2::new(x.atan2(z), y.atan2(x.hypot(z))),
        }
    }

    fn lay_out_derivative(&self, scale: Vector2<f64>, point: Vector3<f64>) -> Matrix2x3<f64> {
        let (x, y, z) = (point.x, point.y, point.z);
        match self.plane {
            Plane::Pinhole => {
                let inverse = 1.0 / z;
                Matrix2x3::new(
                    inverse,
                    0.0,
                    -x * inverse * inverse,
                    0.0,
                    inverse,
                    -y * inverse * inverse,
                )
            }
            Plane::Equidistant { edge, .. } => {
                let across = x.hypot(y);
                let squared = point.norm_squared();
                // How the angle to the axis moves, and how the point turns about the axis.
                let outward = outward(point);
                let turning = if across > 0.0 {
                    across.atan2(z) / across
                } else if z > 0.0 {
                    1.0 / z
                } else {
                    // Straight behind, the image is the whole circle.
                    0.0
                };
                let along = outward * outward.transpose();
                let by_xy = along * (z / squared) + (Matrix2::identity() - along) * turning;
                let by_z = -outward * (across / squared);
                Matrix2x3::from_columns(&[
                    by_xy.column(0).into_owned(),
                    by_xy.column(1).into_owned(),
                    by_z,
                ]) * (scale.x / edge)
            }
            Plane::Equirectangular => {
                let level = x * x + z * z;
                if level == 0.0 {
                    // A pole is a whole line of the image.
                    return Matrix2x3::zeros();
                }
                let across = level.sqrt();
                let squared = level + y * y;
                Matrix2x3::new(
                    z / level,
                    0.0,
                    -x / level,
                    -x * y / (squared * across),
                    across / squared,
                    -z * y / (squared * across),
                )
            }
        }
    }
}

/// The unit direction from the optical axis to the point, in the image.
fn outward(point: Vector3<f64>) -> Vector2<f64> {
    let across = point.x.hypot(point.y);
    if across > 0.0 {
        point.xy() / across
    } else {
        Vector2::new(1.0, 0.0)
    }
}

impl Undistortion {
    /// The derivative of `undistort` by its point.
    pub fn undistort_derivative(&self, p: Vector2<f64>) -> Matrix2<f64> {
        let (center, ratio) = self.frame();
        let unit = Vector2::new(self.diagonal, self.diagonal * ratio);
        let normalized = (p - center).component_div(&unit);
        let inner = self.undistort_jacobian(normalized);
        Matrix2::new(inner.m11, inner.m12 / ratio, inner.m21 * ratio, inner.m22)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CameraModel;
    use crate::distort::tests::{DISTORTIONS, UNDISTORTIONS, distortion, undistortion};

    fn close(found: f64, expected: f64, what: &str) {
        assert!(
            (found - expected).abs() < 1e-5 * expected.abs().max(1.0),
            "{what}: {found}, and by differences {expected}"
        );
    }

    fn check_lift(
        camera: &Intrinsic,
        projector: &Projector,
        params: &[f64],
        pixel: Vector2<f64>,
        what: &str,
    ) {
        let (scale, offset) = (camera.scale, camera.offset);
        let found = projector.differentiate_lift(scale, offset, params, pixel);
        assert!(
            (found.ray - camera.back_project(pixel)).norm() < 1e-9,
            "{what}"
        );
        // The distortions are taken off to 1e-8 only, so by wide steps.
        let check = |derivative: Vector3<f64>, h: f64, at: &dyn Fn(f64) -> Vector3<f64>| {
            let expected = (at(h) - at(-h)) / (2.0 * h);
            // Close to where a distortion folds back, a step is not small.
            assert!(
                derivative.norm() * h > 2e-3
                    || (derivative - expected).norm() < 1e-3 * expected.norm().max(1e-4 / h),
                "{what}: {derivative:?}, and by differences {expected:?}"
            );
        };
        for axis in 0..2 {
            check(found.by_scale[axis], 1.0, &|h| {
                let mut moved = scale;
                moved[axis] += h;
                projector.lift(moved, offset, params, pixel)
            });
            check(found.by_offset[axis], 1.0, &|h| {
                let mut moved = offset;
                moved[axis] += h;
                projector.lift(scale, moved, params, pixel)
            });
        }
        for i in 0..params.len() {
            check(found.by_distortion[i], 1e-3, &|h| {
                let mut moved = params.to_vec();
                moved[i] += h;
                projector.lift(scale, offset, &moved, pixel)
            });
        }
    }

    #[test]
    fn projection_is_the_cameras_and_its_derivatives_are_its_own() {
        let mut cameras = 0;
        for model in [
            CameraModel::Pinhole,
            CameraModel::Equidistant,
            CameraModel::Equirectangular,
        ] {
            for kind in std::iter::once(None).chain(DISTORTIONS.map(Some)) {
                let mut camera = Intrinsic::new(model, kind, None, 4000, 3000);
                camera.scale = Vector2::new(1700.0, 1650.0);
                camera.offset = Vector2::new(11.0, -4.0);
                if let Some(d) = &mut camera.distortion {
                    *d = distortion(d.kind);
                }
                cameras += 1;
                let projector = Projector::new(&camera);
                let params = camera.distortion.clone().map_or(vec![], |d| d.params);
                let mut points = vec![[0.4, -0.3, 2.0], [-1.0, 0.8, 1.5], [1e-7, 2e-7, 3.0]];
                if model != CameraModel::Pinhole {
                    points.extend([[1.0, 0.7, -0.4], [-0.6, -2.0, 0.1]]);
                }
                if model != CameraModel::Equirectangular {
                    points.push([0.0, 0.0, 5.0]);
                }
                for point in points.into_iter().map(Vector3::from) {
                    let what = format!("{model:?} {kind:?} at {point:?}");
                    let seen = projector.differentiate(camera.scale, camera.offset, &params, point);
                    let value = projector.project(camera.scale, camera.offset, &params, point);
                    assert!((seen.pixel - value).norm() < 1e-9, "{what}");
                    assert!((camera.project(point) - value).norm() < 1e-8, "{what}");

                    let difference =
                        |h: f64, at: &dyn Fn(f64) -> Vector2<f64>| (at(h) - at(-h)) / (2.0 * h);
                    for axis in 0..2 {
                        let found = difference(1e-3, &|h| {
                            let mut scale = camera.scale;
                            scale[axis] += h;
                            projector.project(scale, camera.offset, &params, point)
                        });
                        for row in 0..2 {
                            close(
                                seen.by_scale[(row, axis)],
                                found[row],
                                &format!("{what}, scale"),
                            );
                        }
                    }
                    for axis in 0..3 {
                        let found = difference(1e-6, &|h| {
                            let mut moved = point;
                            moved[axis] += h;
                            projector.project(camera.scale, camera.offset, &params, moved)
                        });
                        for row in 0..2 {
                            close(
                                seen.by_point[(row, axis)],
                                found[row],
                                &format!("{what}, point"),
                            );
                        }
                    }
                    // By the axis, what the distortions are taken off to is too coarse.
                    if point.xy().norm() > 1e-3 {
                        check_lift(&camera, &projector, &params, seen.pixel, &what);
                    }
                    for i in 0..params.len() {
                        let found = difference(1e-6, &|h| {
                            let mut moved = params.clone();
                            moved[i] += h;
                            projector.project(camera.scale, camera.offset, &moved, point)
                        });
                        for row in 0..2 {
                            close(
                                seen.by_distortion[i][row],
                                found[row],
                                &format!("{what}, k{i}"),
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(cameras, 21);
    }

    #[test]
    fn derivatives_are_finite_where_the_image_tears() {
        for (model, point) in [
            (CameraModel::Equidistant, Vector3::new(0.0, 0.0, -1.0)),
            (CameraModel::Equirectangular, Vector3::new(0.0, 1.0, 0.0)),
        ] {
            let camera = Intrinsic::new(model, None, None, 4000, 3000);
            let seen =
                Projector::new(&camera).differentiate(camera.scale, camera.offset, &[], point);
            assert!(
                seen.by_point
                    .iter()
                    .chain(&seen.pixel)
                    .all(|v| v.is_finite()),
                "{model:?}"
            );
        }
    }

    #[test]
    fn the_undistortion_derivative_in_pixels_is_that_of_undistort() {
        for kind in UNDISTORTIONS {
            let model = undistortion(kind);
            for p in [[100.0, 200.0], [2000.0, 1500.0], [3900.0, 2800.0]].map(Vector2::from) {
                let found = model.undistort_derivative(p);
                for axis in 0..2 {
                    let mut step = Vector2::zeros();
                    step[axis] = 1e-2;
                    let expected = (model.undistort(p + step) - model.undistort(p - step)) / 2e-2;
                    for row in 0..2 {
                        close(
                            found[(row, axis)],
                            expected[row],
                            &format!("{kind:?} at {p}"),
                        );
                    }
                }
            }
        }
    }
}
