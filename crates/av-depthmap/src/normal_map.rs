//! A depth map's normals: upstream's `sycl_depthMapComputeNormal`. Each pixel gets the normal of
//! the plane fitted to the 3D points around it.

use cubecl::prelude::*;

use crate::eigen::decompose;
use crate::math::{
    Float3, Float3Launch, accumulate, add, dot, float3, length, normalize, scale, sub,
};

/// Half the side of the window the plane is fitted to.
const RADIUS: i32 = 3;

/// What a kernel needs of a camera: the inverse of `K * R` by columns, and the centre.
#[derive(CubeType, CubeLaunch, Clone, Copy, Debug)]
pub struct Camera {
    pub inverse_x: Float3,
    pub inverse_y: Float3,
    pub inverse_z: Float3,
    pub centre: Float3,
}

/// The 3D point at `depth` along the ray of pixel `(x, y)`.
#[cube]
fn point(camera: &Camera, x: f32, y: f32, depth: f32) -> Float3 {
    let ray = normalize(&add(
        &add(&scale(&camera.inverse_x, x), &scale(&camera.inverse_y, y)),
        &camera.inverse_z,
    ));
    add(&camera.centre, &scale(&ray, depth))
}

#[cube(launch)]
fn normals_kernel(depth: &[f32], normals: &mut [f32], camera: Camera, width: u32, height: u32) {
    let x = ABSOLUTE_POS_X;
    let y = ABSOLUTE_POS_Y;
    if x >= width || y >= height {
        terminate!();
    }
    let at = (y * width + x) as usize;
    let mut normal = float3(-1.0f32, -1.0f32, -1.0f32);
    let d = depth[at];
    if d > 0.0 {
        let p = point(&camera, x as f32, y as f32, d);
        let pixel_size = length(&sub(&p, &point(&camera, x as f32 + 1.0, y as f32, d)));

        // Sums of the neighbours, relative to the centre point so that f32 holds them.
        let mut sum = float3(0.0, 0.0, 0.0);
        let mut squares = float3(0.0, 0.0, 0.0);
        let mut mixed = float3(0.0, 0.0, 0.0); // xy, xz, yz
        let mut count = 0.0f32;
        for dy in 0..(2 * RADIUS + 1) {
            for dx in 0..(2 * RADIUS + 1) {
                let nx = x as i32 + dx - RADIUS;
                let ny = y as i32 + dy - RADIUS;
                // CubeCL has no `continue`.
                if nx >= 0 && nx < width as i32 && ny >= 0 && ny < height as i32 {
                    let neighbour = depth[(ny as u32 * width + nx as u32) as usize];
                    if neighbour > 0.0 && (neighbour - d).abs() < pixel_size * 30.0f32 {
                        let q = sub(&point(&camera, nx as f32, ny as f32, neighbour), &p);
                        accumulate(&mut sum, &q);
                        accumulate(&mut squares, &float3(q.x * q.x, q.y * q.y, q.z * q.z));
                        accumulate(&mut mixed, &float3(q.x * q.y, q.x * q.z, q.y * q.z));
                        count += 1.0;
                    }
                }
            }
        }

        if count >= 3.0 {
            let mean = float3(sum.x / count, sum.y / count, sum.z / count);
            let mut v = Array::<f32>::new(9usize);
            let mut values = Array::<f32>::new(3usize);
            // Written as upstream writes it, so that rounding matches.
            v[0] = (squares.x - sum.x * mean.x - sum.x * mean.x + mean.x * mean.x * count) / count;
            v[1] = (mixed.x - sum.y * mean.x - sum.x * mean.y + mean.x * mean.y * count) / count;
            v[2] = (mixed.y - sum.z * mean.x - sum.x * mean.z + mean.x * mean.z * count) / count;
            v[3] = (mixed.x - sum.x * mean.y - sum.y * mean.x + mean.y * mean.x * count) / count;
            v[4] = (squares.y - sum.y * mean.y - sum.y * mean.y + mean.y * mean.y * count) / count;
            v[5] = (mixed.z - sum.z * mean.y - sum.y * mean.z + mean.y * mean.z * count) / count;
            v[6] = (mixed.y - sum.x * mean.z - sum.z * mean.x + mean.z * mean.x * count) / count;
            v[7] = (mixed.z - sum.y * mean.z - sum.z * mean.y + mean.z * mean.y * count) / count;
            v[8] = (squares.z - sum.z * mean.z - sum.z * mean.z + mean.z * mean.z * count) / count;
            decompose(&mut v, &mut values);

            // The eigenvector of the smallest eigenvalue, turned towards the camera.
            let found = normalize(&float3(v[0], v[3], v[6]));
            let towards = normalize(&sub(&camera.centre, &p));
            let mut side = 1.0f32;
            if dot(&sub(&add(&mean, &found), &mean), &towards) < 0.0 {
                side = -1.0f32;
            }
            normal.x = found.x * side;
            normal.y = found.y * side;
            normal.z = found.z * side;
        }
    }
    normals[at * 3] = normal.x;
    normals[at * 3 + 1] = normal.y;
    normals[at * 3 + 2] = normal.z;
}

fn launch(v: Float3) -> Float3Launch {
    Float3Launch::new(v.x, v.y, v.z)
}

/// The normals of a depth map stored row by row, three values per pixel. A pixel without a depth
/// or with too few neighbours gets `(-1, -1, -1)`, as upstream's maps have it.
pub fn normal_map(
    client: &Client,
    camera: Camera,
    depth: &[f32],
    width: u32,
    height: u32,
) -> Vec<f32> {
    assert_eq!(depth.len(), width as usize * height as usize);
    let input = client.create_from_slice(f32::as_bytes(depth));
    let output = client.empty(depth.len() * 3 * size_of::<f32>());
    // Safety: each handle holds as many values as its argument says.
    let (input, output_argument) = unsafe {
        (
            BufferArg::from_raw_parts(input, depth.len()),
            BufferArg::from_raw_parts(output.clone(), depth.len() * 3),
        )
    };
    normals_kernel::launch(
        client,
        CubeCount::new_2d(width.div_ceil(8), height.div_ceil(8)),
        CubeDim::new_2d(8, 8),
        input,
        output_argument,
        CameraLaunch::new(
            launch(camera.inverse_x),
            launch(camera.inverse_y),
            launch(camera.inverse_z),
            launch(camera.centre),
        ),
        width,
        height,
    );
    f32::from_bytes(&client.read_one_unchecked(output)).to_vec()
}
