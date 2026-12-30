//! What becomes of a camera when its images are resized or turned.

use nalgebra::Vector2;

use crate::{Distortion, DistortionKind, Intrinsic, Projection, Undistortion, UndistortionKind};

impl Intrinsic {
    /// The camera for images made larger or smaller by these factors along x and y, which then
    /// have this size: rounded, so not exactly that of the factors.
    pub fn rescale(&mut self, factor: Vector2<f64>, (width, height): (u32, u32)) {
        self.scale.component_mul_assign(&factor);
        self.offset.component_mul_assign(&factor);
        // Negative if it is unknown.
        if self.initial_scale.x >= 0.0 {
            self.initial_scale.component_mul_assign(&factor);
        }
        if let Projection::Equidistant(circle) = &mut self.projection {
            circle.center.component_mul_assign(&factor);
            circle.radius *= factor.x;
        }
        // Distortion works on the camera plane, whatever the image's size, but undistortion in
        // units of the image's diagonal.
        if let Some(undistortion) = &mut self.undistortion {
            undistortion.rescale(factor, (width, height));
        }
        (self.width, self.height) = (width, height);
    }

    /// The camera for images turned upright from this EXIF orientation, 1 to 8. False if the
    /// lens model cannot be turned: it is then the one for images that are not.
    ///
    /// The sensor keeps its sides, as its width is that of the images' longer side however
    /// they are turned.
    pub fn reorient(&mut self, orientation: i32) -> bool {
        let turn = |p: Vector2<f64>| turned(orientation, p);
        let swapped = |v: Vector2<f64>| if orientation >= 5 { v.yx() } else { v };
        let middle = Vector2::new(f64::from(self.width), f64::from(self.height)) * 0.5;

        self.scale = swapped(self.scale);
        self.initial_scale = swapped(self.initial_scale);
        self.offset = turn(self.offset);
        if let Projection::Equidistant(circle) = &mut self.projection {
            circle.center = turn(circle.center - middle) + swapped(middle);
        }
        if orientation >= 5 {
            std::mem::swap(&mut self.width, &mut self.height);
        }
        if let Some(Distortion {
            kind: DistortionKind::Brown,
            params,
            ..
        }) = &mut self.distortion
        {
            // The tangential part is a direction in the image, y first.
            let direction = turn(Vector2::new(params[4], params[3]));
            (params[4], params[3]) = (direction.x, direction.y);
        }
        match &mut self.undistortion {
            Some(undistortion) if undistortion.kind == UndistortionKind::RadialK3 => {
                undistortion.offset = turn(undistortion.offset);
                undistortion.set_size(self.width, self.height);
                true
            }
            Some(_) => orientation == 1,
            None => true,
        }
    }
}

impl Undistortion {
    fn rescale(&mut self, factor: Vector2<f64>, (width, height): (u32, u32)) {
        const CLOSE: f64 = 1e-6;
        // How much y is stretched against x.
        let squeeze = self.pixel_aspect_ratio();
        let ratio = if self.is_desqueezed() { 1.0 } else { squeeze } * factor.y / factor.x;
        let diagonal = self.diagonal * factor.x;
        let centre = |(w, h): (u32, u32)| Vector2::new(f64::from(w / 2), f64::from(h / 2));
        let scaled = (centre(self.size()) + self.offset).component_mul(&factor);

        self.set_size(width, height);
        self.offset = scaled - centre((width, height));
        if (ratio - 1.0).abs() < CLOSE {
            self.set_desqueezed(true);
        } else {
            self.set_desqueezed(false);
            if (ratio - squeeze).abs() >= CLOSE {
                self.set_pixel_aspect_ratio(ratio);
            }
        }
        self.diagonal = diagonal;
    }
}

/// Where a position relative to the image's middle is once the image is upright.
fn turned(orientation: i32, p: Vector2<f64>) -> Vector2<f64> {
    let (x, y) = match orientation {
        2 => (-p.x, p.y),
        3 => (-p.x, -p.y),
        4 => (p.x, -p.y),
        5 => (p.y, p.x),
        6 => (-p.y, p.x),
        7 => (-p.y, -p.x),
        8 => (p.y, -p.x),
        _ => (p.x, p.y),
    };
    Vector2::new(x, y)
}

#[cfg(test)]
#[path = "../tests/unit/resize.rs"]
mod tests;
