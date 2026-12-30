//! Angles between directions in degrees, in upstream's ways, which differ in the last bits and at
//! 0 and 180 degrees.

use nalgebra::Vector3;

/// The angle kept just off 0 and 180 (`angleBetweenRays`).
pub fn angle_between(a: &Vector3<f64>, b: &Vector3<f64>) -> f64 {
    let cosine = a.dot(b) / (a.norm() * b.norm());
    cosine.clamp(-1.0 + 1e-8, 1.0 - 1e-8).acos().to_degrees()
}

/// The angle, or zero if rounding puts the cosine above 1 or a direction has no length.
pub fn angle_or_zero(a: &Vector3<f64>, b: &Vector3<f64>) -> f64 {
    let angle = a.normalize().dot(&b.normalize()).acos();
    if angle.is_nan() {
        0.0
    } else {
        angle.to_degrees().abs()
    }
}

/// The same as [`angle_or_zero`], but divided by the degrees' size in radians instead of
/// multiplied by its inverse (`angleBetwV1andV2`).
pub fn angle_or_zero_divided(a: &Vector3<f64>, b: &Vector3<f64>) -> f64 {
    let angle = a.normalize().dot(&b.normalize()).acos();
    if angle.is_nan() {
        0.0
    } else {
        (angle / (std::f64::consts::PI / 180.0)).abs()
    }
}
