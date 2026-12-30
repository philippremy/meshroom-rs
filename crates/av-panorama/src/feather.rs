//! Filling what an image does not show with the colours nearest to it.

use crate::raster::{Raster, Rgb};

/// Gives the pixels that are not in the mask the mean colour of ever larger squares around
/// them, the smallest that has any.
pub fn feather(colors: &Raster<Rgb>, mask: &Raster<bool>) -> Raster<Rgb> {
    let mut levels = vec![(colors.clone(), mask.clone())];
    while let Some((colors, mask)) = levels.last()
        && colors.width >= 2
        && colors.height >= 2
    {
        let half = Raster::from_fn(colors.width / 2, colors.height / 2, |x, y| {
            let mut sum = [0.0f32; 3];
            let mut count = 0u8;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, y) = (2 * x + dx, 2 * y + dy);
                if mask.at(x, y) {
                    let color = colors.at(x, y);
                    sum.iter_mut().zip(color).for_each(|(s, c)| *s += c);
                    count += 1;
                }
            }
            let divisor = f32::from(count.max(1));
            (sum.map(|s| s / divisor), count > 0)
        });
        let (width, height) = (half.width, half.height);
        let (colors, mask) = half.values.into_iter().unzip();
        levels.push((
            Raster::new(width, height, colors),
            Raster::new(width, height, mask),
        ));
    }

    if let Some((colors, mask)) = levels.last_mut() {
        let shown = || colors.values.iter().zip(&mask.values).filter(|p| *p.1);
        let count = shown().count() as f32;
        if count > 0.0 {
            let mean = [0, 1, 2].map(|k| shown().map(|(c, _)| c[k]).sum::<f32>() / count);
            for (color, shown) in colors.values.iter_mut().zip(&mut mask.values) {
                if !*shown {
                    (*color, *shown) = (mean, true);
                }
            }
        }
    }
    while let Some((coarse, known)) = levels.pop() {
        let Some((colors, mask)) = levels.last_mut() else {
            return coarse;
        };
        let width = colors.width;
        for (k, (color, shown)) in colors.values.iter_mut().zip(&mut mask.values).enumerate() {
            if !*shown {
                let x = (k % width / 2).min(coarse.width - 1);
                let y = (k / width / 2).min(coarse.height - 1);
                (*color, *shown) = (coarse.at(x, y), known.at(x, y));
            }
        }
    }
    colors.clone()
}

#[cfg(test)]
#[path = "../tests/unit/feather.rs"]
mod tests;
