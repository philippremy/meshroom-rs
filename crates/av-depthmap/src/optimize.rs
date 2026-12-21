//! The volume optimisation of semi-global matching: upstream's `sycl_volumeOptimize`.
//!
//! Costs are summed along paths through the volume, along the image's columns and rows, both
//! ways: a change of depth from one pixel to the next costs `p1` for one plane and `p2` for
//! more, and `p2` is smaller where the image's colour changes. The four paths are averaged.

use cubecl::prelude::*;
use cubecl::server::Handle;
use half::f16;

use crate::pyramid::{Pyramid, bilinear, level_info};
use crate::similarity::{SimilaritySettings, SimilarityVolume};

/// Upstream's `SgmParams`, as far as the optimisation reads them.
#[derive(Clone, Copy, Debug)]
pub struct OptimizeSettings {
    /// The cost of a step to the next depth plane.
    pub p1: f32,
    /// Where the cost of a larger step, weighed by the colour difference, is halfway between
    /// its bounds. A negative value is that cost itself, whatever the colours.
    pub p2: f32,
}

/// How one path lies in the volume's buffers: columns side by side, each walked slice by slice.
#[derive(CubeType, CubeLaunch, Clone, Copy)]
struct Path {
    columns: u32,
    slices: u32,
    planes: u32,
    column_stride: u32,
    slice_stride: u32,
    plane_stride: u32,
    /// Whether the slices are the image's columns, not its rows.
    along_x: u32,
    /// Whether the path goes towards smaller coordinates.
    backwards: u32,
    /// Which of the paths this is, for the running average.
    index: u32,
}

/// What the colour difference needs.
#[derive(CubeType, CubeLaunch, Clone, Copy)]
struct Guide {
    width: u32,
    height: u32,
    level_width: u32,
    level_height: u32,
    /// The pyramid's level: a whole one, as downscales are powers of two.
    level: u32,
    origin_x: u32,
    origin_y: u32,
    step: u32,
    p2: f32,
}

/// The most cubes along one dimension of a grid that Vulkan (and so wgpu) allows; CUDA and Metal
/// allow far more along the first.
const MAX_CUBES_PER_DIMENSION: u32 = 65_535;

/// A grid of at least `cubes` cubes, in two dimensions if one cannot hold them. The kernel must
/// use `ABSOLUTE_POS`, which counts the units of all cubes whatever the shape, and skip the
/// positions past its data.
fn linear_grid(cubes: u32) -> CubeCount {
    if cubes <= MAX_CUBES_PER_DIMENSION {
        return CubeCount::new_1d(cubes);
    }
    let rows = cubes.div_ceil(MAX_CUBES_PER_DIMENSION);
    CubeCount::new_2d(cubes.div_ceil(rows), rows)
}

/// Replaces a second best value that no view gave by the best.
#[cube(launch)]
fn fill_kernel(best: &[u8], second: &mut [u8], units: u32) {
    // The grid may be two-dimensional (see `linear_grid`): the linear position is the unit's.
    if ABSOLUTE_POS >= units as usize {
        terminate!();
    }
    let at = ABSOLUTE_POS;
    if second[at] == 255u8 {
        second[at] = best[at];
    }
}

/// A path starts from the slice at its end of the volume. Upstream starts the backward ones
/// from the first slice too, the other end. The first slice of the result is left at `255`.
#[cube(launch)]
fn start_kernel(volume: &[u8], state: &mut [u32], out: &mut [u8], path: Path) {
    let column = ABSOLUTE_POS_X;
    let plane = ABSOLUTE_POS_Y;
    if column >= path.columns || plane >= path.planes {
        terminate!();
    }
    let at = (plane * path.plane_stride + column * path.column_stride) as usize;
    let mut end = at;
    if path.backwards != 0 {
        end += ((path.slices - 1) * path.slice_stride) as usize;
    }
    state[(plane * path.columns + column) as usize] = volume[end] as u32;
    out[at] = 255;
}

/// For each column of a slice: the cheapest of the previous slice, and the cost of a jump.
#[cube(launch)]
fn column_kernel(
    pixels: &[f16],
    previous: &[u32],
    cheapest: &mut [u32],
    jump: &mut [f32],
    path: Path,
    guide: Guide,
    slice: u32,
) {
    let column = ABSOLUTE_POS_X;
    if column >= path.columns {
        terminate!();
    }
    let mut lowest = previous[column as usize];
    for plane in 1..path.planes {
        lowest = u32::min(lowest, previous[(plane * path.columns + column) as usize]);
    }
    cheapest[column as usize] = lowest;

    let mut p2 = guide.p2.abs();
    if guide.p2 >= 0.0 {
        let mut vx = column;
        let mut vy = slice;
        if path.along_x != 0 {
            vx = slice;
            vy = column;
        }
        let x = ((guide.origin_x + vx) * guide.step) as i32;
        let y = ((guide.origin_y + vy) * guide.step) as i32;
        // The pixel the path comes from.
        let mut back = guide.step as i32;
        if path.backwards != 0 {
            back = -(guide.step as i32);
        }
        let mut from_x = x;
        let mut from_y = y;
        if path.along_x != 0 {
            from_x = x - back;
        } else {
            from_y = y - back;
        }
        let level = level_info(guide.width, guide.height, guide.level);
        let inverse_width = 1.0f32 / guide.level_width as f32;
        let inverse_height = 1.0f32 / guide.level_height as f32;
        let here = bilinear(
            pixels,
            &level,
            x as f32 * inverse_width,
            y as f32 * inverse_height,
        );
        let there = bilinear(
            pixels,
            &level,
            from_x as f32 * inverse_width,
            from_y as f32 * inverse_height,
        );
        let dl = f32::cast_from(here.l) - f32::cast_from(there.l);
        let da = f32::cast_from(here.a) - f32::cast_from(there.a);
        let db = f32::cast_from(here.b) - f32::cast_from(there.b);
        let difference = (dl * dl + da * da + db * db).sqrt();
        // A sigmoid from 255 at no difference down to 80, with its middle at `p2`.
        let exponent = (difference - guide.p2) / 80.0f32 * 10.0f32;
        let falling = 1.0f32 / (1.0f32 + exponent.exp());
        p2 = 80.0f32 + 175.0f32 * falling;
    }
    jump[column as usize] = p2;
}

/// One slice of a path: each cost is its own plus the cheapest way to have got there.
#[cube(launch)]
fn slice_kernel(
    volume: &[u8],
    previous: &[u32],
    cheapest: &[u32],
    jump: &[f32],
    state: &mut [u32],
    out: &mut [u8],
    path: Path,
    slice: u32,
    p1: f32,
) {
    let column = ABSOLUTE_POS_X;
    let plane = ABSOLUTE_POS_Y;
    if column >= path.columns || plane >= path.planes {
        terminate!();
    }
    let at = (plane * path.plane_stride + slice * path.slice_stride + column * path.column_stride)
        as usize;
    let here = (plane * path.columns + column) as usize;
    let mut cost = 255.0f32;
    if plane >= 1 && plane < path.planes - 1 {
        let lowest = cheapest[column as usize] as f32;
        let same = previous[here] as f32;
        let nearer = previous[here - path.columns as usize] as f32 + p1;
        let farther = previous[here + path.columns as usize] as f32 + p1;
        let best = f32::min(
            f32::min(same, nearer),
            f32::min(farther, lowest + jump[column as usize]),
        );
        cost = volume[at] as f32 + best - lowest;
    }
    state[here] = cost as u32;
    cost = clamp(cost, 0.0f32, 255.0f32);
    out[at] = ((out[at] as f32 * path.index as f32 + cost) / (path.index + 1) as f32) as u8;
}

impl SimilarityVolume {
    /// Optimises the volume of the second best values into that of the best, guided by the
    /// reference image. `settings` are those the volume was computed with.
    pub fn optimize(
        &mut self,
        client: &Client,
        settings: &SimilaritySettings,
        optimize: &OptimizeSettings,
        reference: &Pyramid,
    ) {
        let units = self.units();
        let planes = self.planes as u32;
        // Safety, here and below: each handle holds as many values as its argument says.
        let buffer =
            |handle: &Handle, len: usize| unsafe { BufferArg::from_raw_parts(handle.clone(), len) };

        fill_kernel::launch(
            client,
            linear_grid((units as u32).div_ceil(256)),
            CubeDim::new_1d(256),
            buffer(&self.best, units),
            buffer(&self.second, units),
            units as u32,
        );

        let (level_width, level_height) = reference.level_size(settings.downscale);
        let (width, height) = self.size;
        // Forwards and backwards along the rows' direction, then along the columns'.
        let paths = [(false, false), (false, true), (true, false), (true, true)];
        for (index, (along_x, backwards)) in paths.into_iter().enumerate() {
            let (columns, slices, column_stride, slice_stride) = if along_x {
                (height, width, width, 1)
            } else {
                (width, height, 1, width)
            };
            let path = || {
                PathLaunch::new(
                    columns,
                    slices,
                    planes,
                    column_stride,
                    slice_stride,
                    width * height,
                    u32::from(along_x),
                    u32::from(backwards),
                    index as u32,
                )
            };
            let state = columns as usize * self.planes;
            let mut states = [0, 1].map(|_| client.empty(state * size_of::<u32>()));
            let cheapest = client.empty(columns as usize * size_of::<u32>());
            let jump = client.empty(columns as usize * size_of::<f32>());
            let square = CubeCount::new_2d(columns.div_ceil(8), planes.div_ceil(8));

            start_kernel::launch(
                client,
                square.clone(),
                CubeDim::new_2d(8, 8),
                buffer(&self.second, units),
                buffer(&states[0], state),
                buffer(&self.best, units),
                path(),
            );
            for step in 1..slices {
                let slice = if backwards { slices - 1 - step } else { step };
                column_kernel::launch(
                    client,
                    CubeCount::new_1d(columns.div_ceil(64)),
                    CubeDim::new_1d(64),
                    buffer(&reference.handle, reference.len),
                    buffer(&states[0], state),
                    buffer(&cheapest, columns as usize),
                    buffer(&jump, columns as usize),
                    path(),
                    GuideLaunch::new(
                        reference.width,
                        reference.height,
                        level_width,
                        level_height,
                        settings.downscale.ilog2(),
                        settings.origin.0,
                        settings.origin.1,
                        settings.step,
                        optimize.p2,
                    ),
                    slice,
                );
                slice_kernel::launch(
                    client,
                    square.clone(),
                    CubeDim::new_2d(8, 8),
                    buffer(&self.second, units),
                    buffer(&states[0], state),
                    buffer(&cheapest, columns as usize),
                    buffer(&jump, columns as usize),
                    buffer(&states[1], state),
                    buffer(&self.best, units),
                    path(),
                    slice,
                    optimize.p1,
                );
                states.swap(0, 1);
            }
            client.flush().expect("the device runs the kernels");
        }
    }
}
