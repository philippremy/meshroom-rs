//! The mesh that everything here works on.

use nalgebra::Vector3;

/// The surface: points and triangles through them.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub points: Vec<Vector3<f64>>,
    pub triangles: Vec<[u32; 3]>,
}
