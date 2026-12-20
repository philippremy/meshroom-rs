//! Images made smaller on the GPU: [`av_image::downscale`] with the same weights and the same
//! arithmetic, so that the results are equal bit for bit.

use av_image::Taps;
use cubecl::prelude::*;

/// About as many source pixels as one dispatch adds up, to stay well under the system's limit
/// on a GPU command.
const TAPS_PER_DISPATCH: usize = 1 << 29;
/// About as many source pixels as are on the GPU at once. The whole image there took 0.9 GB
/// more memory, with the copies made on its way.
const SOURCE_PIXELS_PER_DISPATCH: usize = 1 << 20;

/// An RGBA image, row by row from the top, downscaled by `factor`: the new pixels and the new
/// width and height, both rounded down.
pub fn downscale(
    client: &Client,
    pixels: &[f32],
    width: usize,
    height: usize,
    factor: usize,
) -> (Vec<f32>, usize, usize) {
    assert_eq!(pixels.len(), width * height * 4);
    assert!(factor >= 1);
    let (new_width, new_height) = (width / factor, height / factor);
    if factor == 1 {
        return (pixels.to_vec(), width, height);
    }
    if new_width == 0 || new_height == 0 {
        return (Vec::new(), new_width, new_height);
    }
    let columns = Taps::new(width, new_width);
    let rows = Taps::new(height, new_height);
    let lines = (TAPS_PER_DISPATCH / (new_width * columns.count * rows.count)).min(
        (SOURCE_PIXELS_PER_DISPATCH / width).saturating_sub(rows.count) / (height / new_height),
    );
    let out = in_bands(client, pixels, width, height, &columns, &rows, lines.max(1));
    (out, new_width, new_height)
}

/// The downscaled pixels, made `lines` rows at a time.
fn in_bands(
    client: &Client,
    pixels: &[f32],
    width: usize,
    height: usize,
    columns: &Taps,
    rows: &Taps,
    lines: usize,
) -> Vec<f32> {
    let (new_width, new_height) = (columns.first.len(), rows.first.len());
    let column_first = client.create_from_slice(i32::as_bytes(&columns.first));
    let column_weights = client.create_from_slice(f32::as_bytes(&columns.weights));
    let row_first = client.create_from_slice(i32::as_bytes(&rows.first));
    let row_weights = client.create_from_slice(f32::as_bytes(&rows.weights));
    let mut out = Vec::with_capacity(new_width * new_height * 4);
    for first in (0..new_height).step_by(lines) {
        let end = new_height.min(first + lines);
        // The source rows these read; rows past the border are the border's.
        let top = rows.first[first].max(0) as usize;
        let bottom = height.min((rows.first[end - 1] + rows.count as i32) as usize);
        let band = &pixels[top * width * 4..bottom * width * 4];
        let size = new_width * (end - first) * 4;
        let source = client.create_from_slice(f32::as_bytes(band));
        let target = client.empty(size * size_of::<f32>());
        // SAFETY: the buffers have the lengths given here, and the kernel stays inside them.
        unsafe {
            downscale_kernel::launch(
                client,
                CubeCount::new_2d(
                    (new_width as u32).div_ceil(8),
                    ((end - first) as u32).div_ceil(8),
                ),
                CubeDim::new_2d(8, 8),
                BufferArg::from_raw_parts(source, band.len()),
                BufferArg::from_raw_parts(column_first.clone(), columns.first.len()),
                BufferArg::from_raw_parts(column_weights.clone(), columns.weights.len()),
                BufferArg::from_raw_parts(row_first.clone(), rows.first.len()),
                BufferArg::from_raw_parts(row_weights.clone(), rows.weights.len()),
                BufferArg::from_raw_parts(target.clone(), size),
                width as u32,
                height as u32,
                top as u32,
                new_width as u32,
                first as u32,
                end as u32,
                columns.count as u32,
                rows.count as u32,
            );
        }
        // Reading each band back before the next is made lets its buffers be used again.
        out.extend_from_slice(f32::from_bytes(&client.read_one_unchecked(target)));
    }
    out
}

/// The rows from `first_line` up to `end_line` of the new image, from the source rows from
/// `top` on.
#[cube(launch)]
fn downscale_kernel(
    source: &[f32],
    column_first: &[i32],
    column_weights: &[f32],
    row_first: &[i32],
    row_weights: &[f32],
    out: &mut [f32],
    width: u32,
    height: u32,
    top: u32,
    new_width: u32,
    first_line: u32,
    end_line: u32,
    columns: u32,
    rows: u32,
) {
    let x = ABSOLUTE_POS_X;
    let y = first_line + ABSOLUTE_POS_Y;
    if x >= new_width || y >= end_line {
        terminate!();
    }
    let mut r = 0.0f32;
    let mut g = 0.0f32;
    let mut b = 0.0f32;
    let mut a = 0.0f32;
    // A weight of zero is passed over, as on the CPU.
    for j in 0..rows {
        let row_weight = row_weights[(y * rows + j) as usize];
        if row_weight != 0.0f32 {
            let row = clamp(row_first[y as usize] + j as i32, 0i32, height as i32 - 1) as u32;
            for i in 0..columns {
                let weight = row_weight * column_weights[(x * columns + i) as usize];
                if weight != 0.0f32 {
                    let column =
                        clamp(column_first[x as usize] + i as i32, 0i32, width as i32 - 1) as u32;
                    let at = ((row - top) * width + column) as usize * 4;
                    r = fma(weight, source[at], r);
                    g = fma(weight, source[at + 1], g);
                    b = fma(weight, source[at + 2], b);
                    a = fma(weight, source[at + 3], a);
                }
            }
        }
    }
    let at = (ABSOLUTE_POS_Y * new_width + x) as usize * 4;
    out[at] = r;
    out[at + 1] = g;
    out[at + 2] = b;
    out[at + 3] = a;
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn equals_the_cpu_filter_in_one_dispatch_or_several() {
        let device = cubecl::metal::MetalDevice::default();
        let client = cubecl::Device::metal(device).unwrap().client();
        for (width, height, factor) in [(61, 43, 2), (97, 50, 8), (40, 27, 3)] {
            // Values that differ from pixel to pixel, below zero and above one among them.
            let pixels: Vec<f32> = (0..width * height * 4)
                .map(|i| ((i * 7919) % 1009) as f32 / 251.0 - 1.0)
                .collect();
            let (want, new_width, new_height) =
                av_image::downscale(&pixels, width, height, 4, factor);
            let columns = Taps::new(width, new_width);
            let rows = Taps::new(height, new_height);
            for lines in [new_height, 3] {
                let got = in_bands(&client, &pixels, width, height, &columns, &rows, lines);
                assert!(
                    got.iter()
                        .map(|v| v.to_bits())
                        .eq(want.iter().map(|v| v.to_bits())),
                    "{width}x{height} by {factor}, {lines} rows at a time"
                );
            }
        }
    }
}
