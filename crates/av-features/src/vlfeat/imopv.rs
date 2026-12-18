//! `imopv.c`: separable convolution and image gradients.

use super::math;
use super::parallel::for_rows;

/// Modulus and angle of the gradient at a pixel.
pub type Gradient = [f32; 2];

/// Convolves the columns with `filter_y`, then the rows with `filter_x`, repeating the
/// border pixels. Both filters have an odd length and are symmetric.
///
/// Every output sums its terms in upstream's order. Upstream walks column by column;
/// going row by row gives the same sums and lets the compiler vectorize.
pub(super) fn convolve(
    image: &mut [f32],
    width: usize,
    height: usize,
    filter_x: &[f32],
    filter_y: &[f32],
    columns: &mut Vec<f32>,
) {
    if width == 0 || height == 0 {
        return;
    }
    let image = &mut image[..width * height];

    let radius = filter_y.len() / 2;
    columns.resize(width * height, 0.0);
    for_rows(
        columns,
        width,
        || (),
        |(), y, out| {
            out.fill(0.0);
            for (n, &weight) in filter_y.iter().rev().enumerate() {
                let source = (y + n).saturating_sub(radius).min(height - 1);
                accumulate(out, &image[source * width..][..width], weight);
            }
        },
    );

    let radius = filter_x.len() / 2;
    let padded = || vec![0.0f32; width + 2 * radius];
    for_rows(image, width, padded, |padded, y, out| {
        let row = &columns[y * width..][..width];
        padded[..radius].fill(row[0]);
        padded[radius..radius + width].copy_from_slice(row);
        padded[radius + width..].fill(row[width - 1]);
        out.fill(0.0);
        for (n, &weight) in filter_x.iter().rev().enumerate() {
            accumulate(out, &padded[n..n + width], weight);
        }
    });
}

fn accumulate(sums: &mut [f32], values: &[f32], weight: f32) {
    for (sum, &value) in sums.iter_mut().zip(values) {
        *sum = value.mul_add(weight, *sum);
    }
}

/// The normalized Gaussian of `vl_imsmooth_f`.
fn gaussian(sigma: f64) -> Vec<f32> {
    let radius = (sigma * 3.0).ceil() as usize;
    let mut filter = vec![1.0f32; 2 * radius + 1];
    let mut mass = 1.0f32;
    for i in 1..=radius {
        let x = i as f64 / sigma;
        let g = (-0.5 * x * x).exp();
        mass = (f64::from(mass) + (g + g)) as f32;
        filter[radius - i] = g as f32;
        filter[radius + i] = g as f32;
    }
    for value in &mut filter {
        *value /= mass;
    }
    filter
}

/// `vl_imsmooth_f`, in place.
pub(super) fn smooth(
    image: &mut [f32],
    width: usize,
    height: usize,
    sigma_x: f64,
    sigma_y: f64,
    columns: &mut Vec<f32>,
) {
    let filter_x = gaussian(sigma_x);
    if sigma_x == sigma_y {
        convolve(image, width, height, &filter_x, &filter_x, columns);
    } else {
        convolve(image, width, height, &filter_x, &gaussian(sigma_y), columns);
    }
}

/// The gradient of every pixel in polar form (`vl_imgradient_polar_f`): central
/// differences inside, one-sided ones on the border.
///
/// Images less than two pixels wide or high have no gradient and give zeros.
pub fn polar_gradient(image: &[f32], width: usize, height: usize, out: &mut [Gradient]) {
    let out = &mut out[..width * height];
    if width < 2 || height < 2 {
        out.fill([0.0; 2]);
        return;
    }
    let image = &image[..width * height];
    for_rows(
        out,
        width,
        || (),
        |(), y, out| {
            let row = &image[y * width..][..width];
            let above = &image[y.saturating_sub(1) * width..][..width];
            let below = &image[(y + 1).min(height - 1) * width..][..width];
            let scale_y = if y == 0 || y == height - 1 { 1.0 } else { 0.5 };
            for (x, out) in out.iter_mut().enumerate() {
                let gx = if x == 0 {
                    row[1] - row[0]
                } else if x == width - 1 {
                    row[x] - row[x - 1]
                } else {
                    0.5 * (row[x + 1] - row[x - 1])
                };
                let gy = scale_y * (below[x] - above[x]);
                *out = math::polar(gx, gy);
            }
        },
    );
}
