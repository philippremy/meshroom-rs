//! What overlays on the 2D viewer share: where a pixel of the image file is on
//! screen, and drawing many small marks at once.

use eframe::egui::{Color32, Mesh, Pos2, Rect, Vec2, vec2};

/// From the pixels of the image file, as AliceVision reads it, to the screen.
///
/// The viewer shows images turned by their Exif orientation, while features
/// and shapes are in the file's own pixels: upstream turns its overlays as
/// its `ExifOrientedViewer` does.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// The Exif orientation tag, 1 to 8.
    pub orientation: u8,
    /// The size of the image as shown, after turning.
    pub shown: Vec2,
    /// Where the shown image's top left corner is on screen.
    pub origin: Pos2,
    /// Screen points for one pixel.
    pub zoom: f32,
}

impl Placement {
    /// The size of the file's image, before turning.
    fn file_size(&self) -> Vec2 {
        if self.turned() {
            vec2(self.shown.y, self.shown.x)
        } else {
            self.shown
        }
    }

    fn turned(&self) -> bool {
        matches!(self.orientation, 5..=8)
    }

    /// Where a pixel of the file is in the shown image.
    pub fn oriented(&self, p: Vec2) -> Vec2 {
        let Vec2 { x: w, y: h } = self.file_size();
        match self.orientation {
            2 => vec2(w - p.x, p.y),
            3 => vec2(w - p.x, h - p.y),
            4 => vec2(p.x, h - p.y),
            5 => vec2(p.y, p.x),
            6 => vec2(h - p.y, p.x),
            7 => vec2(h - p.y, w - p.x),
            8 => vec2(p.y, w - p.x),
            _ => p,
        }
    }

    /// Where a pixel of the file is on screen.
    pub fn screen(&self, x: f32, y: f32) -> Pos2 {
        self.origin + self.oriented(vec2(x, y)) * self.zoom
    }
}

/// Triangles of one mesh: points, lines and triangles in screen points.
#[derive(Default)]
pub struct Batch {
    pub mesh: Mesh,
}

impl Batch {
    /// A square of `size` points around `at`, as OpenGL draws a point.
    pub fn point(&mut self, at: Pos2, size: f32, color: Color32) {
        self.mesh
            .add_colored_rect(Rect::from_center_size(at, Vec2::splat(size)), color);
    }

    /// A segment `width` points wide.
    pub fn line(&mut self, a: Pos2, b: Pos2, width: f32, color: Color32) {
        let along = b - a;
        let length = along.length();
        if length == 0.0 || color.a() == 0 {
            return;
        }
        let across = vec2(-along.y, along.x) / length * (width / 2.0);
        self.quad([a + across, b + across, b - across, a - across], color);
    }

    pub fn triangle(&mut self, corners: [Pos2; 3], color: Color32) {
        let base = self.mesh.vertices.len() as u32;
        for p in corners {
            self.mesh.colored_vertex(p, color);
        }
        self.mesh.add_triangle(base, base + 1, base + 2);
    }

    fn quad(&mut self, corners: [Pos2; 4], color: Color32) {
        let base = self.mesh.vertices.len() as u32;
        for p in corners {
            self.mesh.colored_vertex(p, color);
        }
        self.mesh.add_triangle(base, base + 1, base + 2);
        self.mesh.add_triangle(base, base + 2, base + 3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_as_exif_says() {
        // A 4 x 2 file shown turned to 2 x 4.
        let place = |orientation| Placement {
            orientation,
            shown: if orientation >= 5 {
                vec2(2.0, 4.0)
            } else {
                vec2(4.0, 2.0)
            },
            origin: Pos2::ZERO,
            zoom: 1.0,
        };
        let corner = vec2(1.0, 0.0);
        assert_eq!(place(1).oriented(corner), vec2(1.0, 0.0));
        assert_eq!(place(3).oriented(corner), vec2(3.0, 2.0));
        // Turned clockwise: the top row becomes the right column.
        assert_eq!(place(6).oriented(corner), vec2(2.0, 1.0));
        assert_eq!(place(8).oriented(corner), vec2(0.0, 3.0));
    }
}
