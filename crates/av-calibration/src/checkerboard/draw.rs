//! A picture of what was found.

use av_image::RgbImage;
use nalgebra::Vector2;

use super::Checkerboards;

const CORNER: [u8; 3] = [255, 255, 0];
const BOARDS: [[u8; 3]; 7] = [
    [255, 0, 0],
    [255, 255, 0],
    [255, 255, 255],
    [0, 255, 0],
    [0, 255, 255],
    [0, 0, 255],
    [255, 0, 255],
];

/// Draws a line, `radius` pixels to each side.
fn line(image: &mut RgbImage, from: Vector2<f64>, to: Vector2<f64>, radius: f64, color: [u8; 3]) {
    let steps = (to - from).amax().ceil().max(1.0);
    for step in 0..=steps as usize {
        let p = from + (to - from) * (step as f64 / steps);
        let range = |v: f64, size: usize| {
            let first = (v - radius).floor().clamp(0.0, size as f64) as usize;
            first..((v + radius).floor() + 1.0).clamp(0.0, size as f64) as usize
        };
        for y in range(p.y, image.height) {
            for x in range(p.x, image.width) {
                let middle = Vector2::new(x as f64 + 0.5, y as f64 + 0.5);
                if (middle - p).norm() <= radius.max(0.75) {
                    image.pixels[y * image.width + x] = color;
                }
            }
        }
    }
}

impl Checkerboards {
    /// Draws the corners, and the boards as grids in different colours.
    pub fn draw(&self, image: &mut RgbImage, nested: bool) {
        for corner in &self.corners {
            for arm in [Vector2::new(2.0, 0.0), Vector2::new(0.0, 2.0)] {
                let p = corner.position;
                line(image, p - arm, p + arm, 0.0, CORNER);
            }
        }
        // Between nested boards the next corner is up to four cells away.
        let reach: &[usize] = if nested { &[1, 2, 4] } else { &[1] };
        for (board, &color) in self.boards.iter().zip(BOARDS.iter().cycle()) {
            for (row, column, corner) in board.corners() {
                for (down, right) in [(0, 1), (1, 0)] {
                    let next =
                        (reach.iter()).find_map(|n| board.get(row + n * down, column + n * right));
                    if let Some(next) = next {
                        let [a, b] = [corner, next].map(|c| self.corners[c as usize].position);
                        line(image, a, b, 2.5, color);
                    }
                }
            }
        }
    }
}
