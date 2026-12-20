//! A camera as the kernels see it.

use cubecl::prelude::*;

use crate::math::{Float3, Float3Launch, add, dot, normalize, scale};

/// What the kernels need of a camera: upstream's `CameraParams`, matrices by columns.
#[derive(CubeType, CubeLaunch, Clone, Copy, Debug, Default)]
pub struct Camera {
    /// The four columns of the 3x4 projection matrix.
    pub projection_x: Float3,
    pub projection_y: Float3,
    pub projection_z: Float3,
    pub projection_w: Float3,
    /// The three columns of the inverse of `K * R`.
    pub inverse_x: Float3,
    pub inverse_y: Float3,
    pub inverse_z: Float3,
    pub centre: Float3,
    /// The viewing direction.
    pub forward: Float3,
}

impl Camera {
    pub(crate) fn launch(&self) -> CameraLaunch {
        let v = |v: Float3| Float3Launch::new(v.x, v.y, v.z);
        CameraLaunch::new(
            v(self.projection_x),
            v(self.projection_y),
            v(self.projection_z),
            v(self.projection_w),
            v(self.inverse_x),
            v(self.inverse_y),
            v(self.inverse_z),
            v(self.centre),
            v(self.forward),
        )
    }
}

/// The direction of the ray through pixel `(x, y)`.
#[cube]
pub(crate) fn ray(camera: &Camera, x: f32, y: f32) -> Float3 {
    normalize(&add(
        &add(&scale(&camera.inverse_x, x), &scale(&camera.inverse_y, y)),
        &camera.inverse_z,
    ))
}

/// The 3D point at `depth` along the ray of pixel `(x, y)`.
#[cube]
pub(crate) fn point(camera: &Camera, x: f32, y: f32, depth: f32) -> Float3 {
    add(&camera.centre, &scale(&ray(camera, x, y), depth))
}

/// Where the ray of pixel `(x, y)` meets the plane that lies `depth` along the camera's viewing
/// direction, facing it.
#[cube]
pub(crate) fn point_on_plane(camera: &Camera, x: f32, y: f32, depth: f32) -> Float3 {
    let on_plane = add(&camera.centre, &scale(&camera.forward, depth));
    let direction = ray(camera, x, y);
    let along = (dot(&on_plane, &camera.forward) - dot(&camera.forward, &camera.centre))
        / dot(&camera.forward, &direction);
    add(&camera.centre, &scale(&direction, along))
}
