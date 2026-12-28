//! How the undistorted position of a point changes with the model's parameters and centre, for
//! calibrating them.

use nalgebra::{Matrix2, Matrix2xX, Vector2};

use crate::undistort::{SMALL_RADIUS, in_front};
use crate::{Undistortion, UndistortionKind};

/// An undistorted position and its derivatives, all in pixels.
#[derive(Clone, Debug)]
pub struct Undistorted {
    pub position: Vector2<f64>,
    /// A column for each of the model's parameters.
    pub by_parameters: Matrix2xX<f64>,
    pub by_offset: Matrix2<f64>,
}

impl Undistortion {
    /// `undistort` with its derivatives. `None` for a point the model has no place for.
    pub fn undistort_with_derivatives(&self, p: Vector2<f64>) -> Option<Undistorted> {
        let position = self.undistort(p);
        if !(position.x.is_finite() && position.y.is_finite()) {
            return None;
        }
        let (center, ratio) = self.frame();
        let normalized = Vector2::new(
            (p.x - center.x) / self.diagonal,
            (p.y - center.y) / (ratio * self.diagonal),
        );
        let mut by_parameters = self.normalized_by_parameters(normalized);
        by_parameters.row_mut(0).scale_mut(self.diagonal);
        by_parameters.row_mut(1).scale_mut(self.diagonal * ratio);
        let j = self.undistort_jacobian(normalized);
        Some(Undistorted {
            position,
            by_parameters,
            by_offset: Matrix2::new(1.0 - j.m11, -j.m12 / ratio, -j.m21 * ratio, 1.0 - j.m22),
        })
    }

    /// The derivatives of `undistort_normalized`.
    fn normalized_by_parameters(&self, p: Vector2<f64>) -> Matrix2xX<f64> {
        let k = |i: usize| self.params.get(i).copied().unwrap_or(0.0);
        let (x, y) = (p.x, p.y);
        let (x2, y2) = (x * x, y * y);
        let r2 = x2 + y2;
        let r4 = r2 * r2;
        match self.kind {
            UndistortionKind::RadialK3 => Matrix2xX::from_columns(&[p * r2, p * r4, p * (r4 * r2)]),
            UndistortionKind::Anamorphic4 => {
                Matrix2xX::from_columns(&self.anamorphic_by_parameters(p))
            }
            UndistortionKind::Anamorphic4Fisheye => {
                let equidistant = self.undistort_polynomial(p);
                let step = self.rectilinear_jacobian(equidistant);
                let focal = self.fisheye_focal();
                let r = equidistant.norm();
                let by_focal = if r < SMALL_RADIUS || !in_front(focal, r) {
                    Vector2::zeros()
                } else {
                    let (sin, cos) = (r / focal).sin_cos();
                    equidistant * ((sin / cos - r / focal / (cos * cos)) / r)
                };
                let mut columns: Vec<_> = (self.anamorphic_by_parameters(p).iter())
                    .map(|column| step * column)
                    .collect();
                columns.push(by_focal);
                Matrix2xX::from_columns(&columns)
            }
            UndistortionKind::ClassicLd => {
                let (c2, squeeze, cx, c4) = (k(0), k(1), k(2), k(4));
                let widening = c2 * x2 + (c2 + cx) * y2 + c4 * r4;
                Matrix2xX::from_columns(&[
                    Vector2::new(x * r2 / squeeze, y * r2),
                    Vector2::new(-x * widening / (squeeze * squeeze), 0.0),
                    Vector2::new(x * y2 / squeeze, 0.0),
                    Vector2::new(0.0, y * x2),
                    Vector2::new(x * r4 / squeeze, y * r4),
                ])
            }
            UndistortionKind::Radial4 => {
                let (c2, u1, v1, c4, u3, v3) = (k(0), k(1), -k(2), k(3), k(4), -k(5));
                let q = (1.0 + k(7)).sqrt();
                let (sin, cos) = (-k(6)).sin_cos();
                let m11 = cos * cos * q + sin * sin / q;
                let m12 = (q - 1.0 / q) * cos * sin;
                let m22 = cos * cos / q + sin * sin * q;
                let bend = Matrix2::new(m11, m12, m12, m22);
                let along_u = Vector2::new(r2 + 2.0 * x2, 2.0 * x * y);
                let along_v = Vector2::new(2.0 * x * y, r2 + 2.0 * y2);
                let radial = p * (1.0 + c2 * r2 + c4 * r4)
                    + along_u * (u1 + u3 * r2)
                    + along_v * (v1 + v3 * r2);
                let by_angle = Matrix2::new(-2.0 * m12, m11 - m22, m11 - m22, 2.0 * m12);
                let mixed = (1.0 + 1.0 / (q * q)) * cos * sin;
                let by_q = Matrix2::new(
                    cos * cos - sin * sin / (q * q),
                    mixed,
                    mixed,
                    sin * sin - cos * cos / (q * q),
                );
                Matrix2xX::from_columns(&[
                    bend * p * r2,
                    bend * along_u,
                    -bend * along_v,
                    bend * p * r4,
                    bend * along_u * r2,
                    -bend * along_v * r2,
                    -by_angle * radial,
                    by_q * radial * (0.5 / q),
                ])
            }
        }
    }

    /// The derivatives of the anamorphic polynomial.
    fn anamorphic_by_parameters(&self, p: Vector2<f64>) -> [Vector2<f64>; 13] {
        let k = |i: usize| self.params.get(i).copied().unwrap_or(0.0);
        let ratio = self.pixel_aspect_ratio();
        let (sin, cos) = k(10).sin_cos();
        let (u, v) = (p.x / ratio, p.y);
        let (u, v) = (cos * u - sin * v, sin * u + cos * v);
        let r2 = u * u + v * v;
        let r4 = r2 * r2;
        let theta = v.atan2(u);
        let ((s2, c2), (s4, c4)) = ((2.0 * theta).sin_cos(), (4.0 * theta).sin_cos());
        // What the coefficients of one coordinate multiply.
        let terms = [r2, r2 * c2, r4, r4 * c2, r4 * c4];
        let factor = |i: usize| 1.0 + (0..5).map(|n| k(i + 2 * n) * terms[n]).sum::<f64>();
        let turned =
            |i: usize| -2.0 * s2 * (k(i + 2) * r2 + k(i + 6) * r4) - 4.0 * s4 * k(i + 8) * r4;
        let (wide, high) = (ratio * k(11), k(12));
        let back = Matrix2::new(cos, sin, -sin, cos);
        let (along_x, along_y) = (back.column(0).into_owned(), back.column(1).into_owned());
        let (x, y) = (u * factor(0), v * factor(1));
        let out = back * Vector2::new(x * wide, y * high);
        std::array::from_fn(|i| match i {
            0..10 if i % 2 == 0 => along_x * (u * wide * terms[i / 2]),
            0..10 => along_y * (v * high * terms[i / 2]),
            10 => {
                Vector2::new(out.y, -out.x)
                    + along_x * (wide * (u * turned(0) - v * factor(0)))
                    + along_y * (high * (v * turned(1) + u * factor(1)))
            }
            11 => along_x * (x * ratio),
            _ => along_y * y,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::distort::tests::{UNDISTORTIONS, undistortion};

    #[test]
    fn the_derivatives_are_those_of_the_model() {
        for kind in UNDISTORTIONS {
            let model = undistortion(kind);
            for p in [[100.0, 200.0], [2100.0, 1400.0], [3900.0, 2800.0]].map(Vector2::from) {
                let there = model.undistort_with_derivatives(p).unwrap();
                let slope = |step: f64, change: &dyn Fn(&mut Undistortion, f64)| {
                    let at = |step| {
                        let mut moved = model.clone();
                        change(&mut moved, step);
                        moved.undistort(p)
                    };
                    (at(step) - at(-step)) / (2.0 * step)
                };
                assert_eq!(there.by_parameters.ncols(), model.params.len());
                for (i, column) in there.by_parameters.column_iter().enumerate() {
                    let expected = slope(1e-6, &|m, step| m.params[i] += step);
                    let error = (column - expected).norm();
                    assert!(
                        error < 1e-4 * (1.0 + expected.norm()),
                        "{kind:?} {i} at {p}"
                    );
                }
                for (i, column) in there.by_offset.column_iter().enumerate() {
                    let expected = slope(1e-3, &|m, step| m.offset[i] += step);
                    assert!(
                        (column - expected).norm() < 1e-6,
                        "{kind:?} offset {i} at {p}"
                    );
                }
            }
        }
    }
}
