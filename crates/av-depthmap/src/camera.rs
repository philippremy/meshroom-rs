//! A camera as the kernels see it.

use av_mesh::geometry::inverse;
use cubecl::prelude::*;
use nalgebra::{Matrix3x4, Vector3};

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
    /// The camera of an image, at images `downscale` times smaller: upstream's
    /// `getCameraParameters`. `None` if its matrices cannot be inverted.
    pub fn at_downscale(camera: &av_mesh::Camera, downscale: u32) -> Option<Self> {
        let shrink = 1.0 / f64::from(downscale as f32);
        let mut calibration = camera.calibration;
        calibration
            .rows_mut(0, 2)
            .iter_mut()
            .for_each(|v| *v *= shrink);
        let inverse_calibration = inverse(&calibration)?;
        let mut extrinsic = Matrix3x4::zeros();
        extrinsic
            .fixed_view_mut::<3, 3>(0, 0)
            .copy_from(&camera.rotation);
        extrinsic.set_column(3, &-(camera.rotation * camera.center));
        let projection = calibration * extrinsic;
        let pixel_to_ray = camera.inverse_rotation * inverse_calibration;
        let single = |v: Vector3<f64>| Float3 {
            x: v.x as f32,
            y: v.y as f32,
            z: v.z as f32,
        };
        let of_projection = |i: usize| single(projection.column(i).into_owned());
        let of_inverse = |i: usize| single(pixel_to_ray.column(i).into_owned());
        // The viewing direction is normalized in single precision.
        let forward = camera.inverse_rotation.column(2).map(|v| v as f32);
        let length = forward.norm();
        Some(Self {
            projection_x: of_projection(0),
            projection_y: of_projection(1),
            projection_z: of_projection(2),
            projection_w: of_projection(3),
            inverse_x: of_inverse(0),
            inverse_y: of_inverse(1),
            inverse_z: of_inverse(2),
            centre: single(camera.center),
            forward: Float3 {
                x: forward.x / length,
                y: forward.y / length,
                z: forward.z / length,
            },
        })
    }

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
