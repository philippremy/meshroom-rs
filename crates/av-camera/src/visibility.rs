//! Which directions a camera sees.

use nalgebra::{Vector2, Vector3};

use crate::{Intrinsic, Projection};

/// A camera, with what is needed to tell what it sees worked out once.
pub struct Visibility<'a> {
    camera: &'a Intrinsic,
    /// For a pinhole camera, the least and greatest position on the plane at distance 1 that
    /// is in the image.
    bounds: (Vector2<f64>, Vector2<f64>),
    /// For an equidistant camera, the greatest angle to the axis.
    max_angle: f64,
}

impl<'a> Visibility<'a> {
    pub fn new(camera: &'a Intrinsic) -> Self {
        let (w, h) = (f64::from(camera.width), f64::from(camera.height));
        let mut bounds = (Vector2::repeat(f64::MAX), Vector2::repeat(f64::MIN));
        if camera.projection == Projection::Pinhole {
            // Distortion can bend a side past its corners.
            for (x, y) in [
                (0.0, 0.0),
                (0.5, 0.0),
                (1.0, 0.0),
                (1.0, 0.5),
                (1.0, 1.0),
                (0.5, 1.0),
                (0.0, 1.0),
                (0.0, 0.5),
            ] {
                let corner = camera.image_to_camera(Vector2::new(x * w, y * h));
                let p = camera.remove_distortion(corner);
                bounds = (bounds.0.inf(&p), bounds.1.sup(&p));
            }
        }
        // As upstream: a little more than the field of view across the shorter side.
        let shorter = camera.sensor_width.min(camera.sensor_height);
        let focal = camera.scale.x * (camera.sensor_width / w.max(h));
        Self {
            camera,
            bounds,
            max_angle: 1.2 * (0.5 * (shorter / focal)),
        }
    }

    /// Where the camera sees a direction, given in its own frame, if it does.
    ///
    /// Outside of the image a distortion can turn round and put a point back into it, so the
    /// direction is looked at before the pixel.
    pub fn project(&self, ray: &Vector3<f64>) -> Option<Vector2<f32>> {
        let camera = self.camera;
        let pixel = match &camera.projection {
            Projection::Pinhole => {
                if ray.z < f64::EPSILON {
                    return None;
                }
                let (p, (least, greatest)) = (ray.xy() / ray.z, &self.bounds);
                if p.x < least.x || p.x > greatest.x || p.y < least.y || p.y > greatest.y {
                    return None;
                }
                camera.project(*ray)
            }
            Projection::Equidistant(circle) => {
                if (ray.z / ray.norm()).clamp(-1.0, 1.0).acos() > self.max_angle {
                    return None;
                }
                let pixel = camera.project(*ray);
                if (pixel - circle.center).norm() > circle.radius {
                    return None;
                }
                pixel
            }
            Projection::Equirectangular => camera.project(*ray),
        };
        let pixel = pixel.cast::<f32>();
        let inside = pixel.x >= 0.0
            && pixel.x < camera.width as f32
            && pixel.y >= 0.0
            && pixel.y < camera.height as f32;
        inside.then_some(pixel)
    }
}

#[cfg(test)]
#[path = "../tests/unit/visibility.rs"]
mod tests;
