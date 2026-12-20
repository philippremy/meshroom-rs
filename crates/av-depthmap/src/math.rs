//! Vectors, shared by host code and kernels.

use cubecl::prelude::*;

/// Three `f32`s. The host fills it in and kernels receive it as it is.
#[derive(CubeType, CubeLaunch, Clone, Copy, Debug, Default, PartialEq)]
pub struct Float3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[cube]
pub(crate) fn float3(x: f32, y: f32, z: f32) -> Float3 {
    Float3 { x, y, z }
}

#[cube]
pub(crate) fn add(a: &Float3, b: &Float3) -> Float3 {
    float3(a.x + b.x, a.y + b.y, a.z + b.z)
}

#[cube]
pub(crate) fn sub(a: &Float3, b: &Float3) -> Float3 {
    float3(a.x - b.x, a.y - b.y, a.z - b.z)
}

#[cube]
pub(crate) fn scale(a: &Float3, s: f32) -> Float3 {
    float3(a.x * s, a.y * s, a.z * s)
}

#[cube]
pub(crate) fn dot(a: &Float3, b: &Float3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

#[cube]
pub(crate) fn cross(a: &Float3, b: &Float3) -> Float3 {
    float3(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

#[cube]
pub(crate) fn length(a: &Float3) -> f32 {
    dot(a, a).sqrt()
}

#[cube]
pub(crate) fn normalize(a: &Float3) -> Float3 {
    scale(a, 1.0 / length(a))
}

/// `sum += a`. Kernel structs can't be reassigned as a whole, only field by field.
#[cube]
pub(crate) fn accumulate(sum: &mut Float3, a: &Float3) {
    sum.x += a.x;
    sum.y += a.y;
    sum.z += a.z;
}

/// `sqrt(a * a + b * b)` without underflow or overflow in the squares.
#[cube]
pub(crate) fn hypot(a: f32, b: f32) -> f32 {
    let largest = f32::max(a.abs(), b.abs());
    let mut result = 0.0f32;
    if largest > 0.0 {
        let x = a / largest;
        let y = b / largest;
        result = largest * (x * x + y * y).sqrt();
    }
    result
}
