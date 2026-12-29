//! Filling the holes of an image: OpenImageIO's `fillholes_pushpull`, as upstream's
//! `imageAlgo::fillHoles` uses it.

use crate::resize::{Filter, resize_with};

/// Fills the pixels whose `alpha` is zero with the colours around them. The image is made
/// half as large again and again, each pixel the average of the defined ones it covers; then
/// each level is put over the next larger one, so that what a level lacks comes from the
/// coarser ones. `rgb` has three values per pixel, `alpha` one.
pub fn fill_holes(width: usize, height: usize, rgb: &mut [f32], alpha: &[f32]) {
    assert_eq!(rgb.len(), width * height * 3);
    assert_eq!(alpha.len(), width * height);
    let mut top = Vec::with_capacity(width * height * 4);
    for (colour, &a) in rgb.as_chunks::<3>().0.iter().zip(alpha) {
        top.extend_from_slice(&[colour[0], colour[1], colour[2], a]);
    }
    fill_holes_rgba(width, height, &mut top);
    for (colour, pixel) in rgb
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(top.as_chunks::<4>().0)
    {
        colour.copy_from_slice(&pixel[..3]);
    }
}

/// The same for pixels of four values, the alpha last, which is filled as well.
pub(crate) fn fill_holes_rgba(width: usize, height: usize, pixels: &mut Vec<f32>) {
    let mut levels = vec![(width, height, std::mem::take(pixels))];
    // Push: smaller and smaller, the defined part spreading out.
    while levels.last().is_some_and(|&(w, h, _)| w > 1 || h > 1) {
        let (w, h, pixels) = levels.last().expect("there is a level");
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut small = resize_with(pixels, *w, *h, 4, nw, nh, Filter::Triangle);
        for pixel in small.as_chunks_mut::<4>().0 {
            let a = pixel[3];
            if a != 0.0 {
                pixel.iter_mut().for_each(|v| *v /= a);
            }
        }
        levels.push((nw, nh, small));
    }
    // Pull: each level over a larger version of the one after it.
    for i in (0..levels.len() - 1).rev() {
        let (small_w, small_h, small) = &levels[i + 1];
        let (w, h, _) = &levels[i];
        let blowup = resize_with(small, *small_w, *small_h, 4, *w, *h, Filter::Triangle);
        let (_, _, big) = &mut levels[i];
        for (pixel, blown) in big
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(blowup.as_chunks::<4>().0)
        {
            let through = 1.0 - pixel[3];
            for c in 0..4 {
                pixel[c] = through.mul_add(blown[c], pixel[c]);
            }
        }
    }
    *pixels = levels.swap_remove(0).2;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_takes_the_colour_around_it_and_the_rest_is_left_alone() {
        let (w, h) = (8, 8);
        let mut rgb = vec![0.0f32; w * h * 3];
        let mut alpha = vec![1.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if (3..5).contains(&x) && (3..5).contains(&y) {
                    alpha[i] = 0.0;
                } else {
                    rgb[i * 3..i * 3 + 3].copy_from_slice(&[0.5, 0.25, 1.0]);
                }
            }
        }
        fill_holes(w, h, &mut rgb, &alpha);
        for (i, a) in alpha.iter().enumerate() {
            let want = [0.5, 0.25, 1.0];
            for c in 0..3 {
                assert!(
                    (rgb[i * 3 + c] - want[c]).abs() < 1e-5,
                    "pixel {i} (alpha {a}) channel {c} is {}",
                    rgb[i * 3 + c]
                );
            }
        }
    }

    #[test]
    fn an_image_without_holes_is_unchanged() {
        let (w, h) = (6, 5);
        let rgb: Vec<f32> = (0..w * h * 3).map(|i| i as f32 / 100.0).collect();
        let mut filled = rgb.clone();
        fill_holes(w, h, &mut filled, &vec![1.0; w * h]);
        assert_eq!(filled, rgb);
    }
}
