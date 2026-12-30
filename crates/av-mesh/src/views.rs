//! Where mesh triangles appear in the images, as upstream's `MultiViewParams` and the
//! triangle projections of `Mesh` say.

use av_camera::Intrinsic;
use av_sfmdata::SfmData;
use nalgebra::{Vector2, Vector3};

use av_mvs::Cameras;

/// The cameras of a scene with the intrinsics of their views.
pub struct Views<'a> {
    pub cameras: &'a Cameras,
    intrinsics: Vec<&'a Intrinsic>,
}

/// A triangle in an image.
#[derive(Debug, Clone, Copy)]
pub struct Projection {
    pub points: [Vector2<f64>; 3],
    /// The pixels the corners are in.
    pub pixels: [(i32, i32); 3],
    /// The bounds of the corners, cut to whole pixels.
    pub lu: (i32, i32),
    pub rd: (i32, i32),
}

impl<'a> Views<'a> {
    /// `None` if some camera's view has no intrinsic.
    pub fn new(sfm: &'a SfmData, cameras: &'a Cameras) -> Option<Self> {
        let intrinsics = cameras
            .cameras
            .iter()
            .map(|c| {
                let view = sfm.views.get(&c.view)?;
                sfm.intrinsics.get(&view.intrinsic?)
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            cameras,
            intrinsics,
        })
    }

    pub fn len(&self) -> usize {
        self.cameras.cameras.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cameras.cameras.is_empty()
    }

    pub fn width(&self, camera: usize) -> i32 {
        self.cameras.cameras[camera].width as i32
    }

    pub fn height(&self, camera: usize) -> i32 {
        self.cameras.cameras[camera].height as i32
    }

    /// Where a point appears in a camera's image, `(-1, -1)` if it is behind it.
    pub fn pixel(&self, camera: usize, point: Vector3<f64>) -> Vector2<f64> {
        self.cameras.cameras[camera].project(point)
    }

    /// Whether a pixel is in the image, `margin` pixels from its sides.
    pub fn in_image(&self, camera: usize, (x, y): (i32, i32), margin: i32) -> bool {
        x >= margin
            && x < self.width(camera) - margin
            && y >= margin
            && y < self.height(camera) - margin
    }

    /// The nearest pixel to a point, as upstream's `Pixel(Point2d)`.
    pub fn nearest_pixel(pixel: Vector2<f64>) -> (i32, i32) {
        (
            (pixel.x + 0.5).floor() as i32,
            (pixel.y + 0.5).floor() as i32,
        )
    }

    /// Whether the pixel is in the image once the camera's distortion is put back, as the
    /// original photo has it.
    pub fn in_source_image(&self, camera: usize, (x, y): (i32, i32), margin: i32) -> bool {
        let intrinsic = self.intrinsics[camera];
        let scale = f64::from(self.cameras.cameras[camera].downscale);
        let pixel = Vector2::new(f64::from(x) * scale, f64::from(y) * scale);
        let distorted = intrinsic
            .camera_to_image(intrinsic.add_distortion(intrinsic.image_to_camera(pixel)))
            / scale;
        // Whole pixels by dropping the fraction.
        self.in_image(camera, (distorted.x as i32, distorted.y as i32), margin)
    }

    /// The triangle of three points in a camera's image.
    pub fn project(&self, camera: usize, corners: [Vector3<f64>; 3]) -> Projection {
        let (w, h) = (self.width(camera), self.height(camera));
        let points = corners.map(|p| {
            let pixel = self.pixel(camera, p);
            // As upstream: scaled to the size asked for, which is the image's own.
            Vector2::new(
                pixel.x / f64::from(w) * f64::from(w),
                pixel.y / f64::from(h) * f64::from(h),
            )
        });
        let pixels = points.map(|p| (p.x.floor() as i32, p.y.floor() as i32));
        let (mut lu, mut rd) = ((w, h), (0, 0));
        for p in &points {
            if f64::from(lu.0) > p.x {
                lu.0 = p.x as i32;
            }
            if f64::from(lu.1) > p.y {
                lu.1 = p.y as i32;
            }
            if f64::from(rd.0) < p.x {
                rd.0 = p.x as i32;
            }
            if f64::from(rd.1) < p.y {
                rd.1 = p.y as i32;
            }
        }
        Projection {
            points,
            pixels,
            lu,
            rd,
        }
    }

    /// How many corners of a projection are `margin` pixels inside the image and its source.
    pub fn corners_in_image(&self, camera: usize, projection: &Projection, margin: i32) -> usize {
        projection
            .pixels
            .iter()
            .filter(|&&pixel| {
                self.in_image(camera, pixel, margin) && self.in_source_image(camera, pixel, margin)
            })
            .count()
    }
}

impl Projection {
    /// The area of the triangle by Heron's formula; zero where rounding makes it undefined.
    pub fn area(&self) -> f64 {
        let [a, b, c] = self.points;
        let ab = (b - a).norm();
        let ac = (c - a).norm();
        let bc = (c - b).norm();
        let p = (ab + ac + bc) / 2.0;
        let area = (p * (p - ab) * (p - ac) * (p - bc)).sqrt();
        if area.is_nan() { 0.0 } else { area }
    }
}
