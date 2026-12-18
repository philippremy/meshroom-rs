use nalgebra::Vector2;

use crate::{Distortion, DistortionKind, Undistortion, UndistortionKind};

av_core::named_enum! {
    CameraModel as "camera model" {
        Pinhole = "pinhole",
        Equidistant = "equidistant",
        Equirectangular = "equirectangular",
    }
}

av_core::named_enum! {
    /// Where a parameter's initial value came from.
    InitMode as "initialization mode" {
        None = "none",
        Calibrated = "calibrated",
        Estimated = "estimated",
        Unknown = "unknown",
    }
}

/// The image circle of a fisheye lens, in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct FisheyeCircle {
    pub center: Vector2<f64>,
    pub radius: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Projection {
    Pinhole,
    Equidistant(FisheyeCircle),
    Equirectangular,
}

/// Which image axis a focal length in millimetres refers to when the pixels are not square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocalAxis {
    /// Scene files older than version 1.2.11.
    X,
    Y,
}

/// The internal parameters of a camera.
#[derive(Clone, Debug, PartialEq)]
pub struct Intrinsic {
    pub projection: Projection,
    pub width: u32,
    pub height: u32,
    /// In millimetres.
    pub sensor_width: f64,
    /// In millimetres.
    pub sensor_height: f64,
    pub serial_number: String,
    pub initialization_mode: InitMode,
    pub locked: bool,
    /// Focal length in pixels, along x and y.
    pub scale: Vector2<f64>,
    /// The focal length before any refinement, negative if unknown.
    pub initial_scale: Vector2<f64>,
    /// Offset of the principal point from the image centre, in pixels.
    pub offset: Vector2<f64>,
    pub ratio_locked: bool,
    pub offset_locked: bool,
    pub scale_locked: bool,
    pub distortion: Option<Distortion>,
    pub distortion_initialization_mode: InitMode,
    pub undistortion: Option<Undistortion>,
}

impl Intrinsic {
    /// A camera with default parameters. Distortion models that the camera model does not
    /// support are dropped: equidistant cameras have no undistortion, equirectangular ones
    /// have neither.
    pub fn new(
        model: CameraModel,
        distortion: Option<DistortionKind>,
        undistortion: Option<UndistortionKind>,
        width: u32,
        height: u32,
    ) -> Self {
        let projection = match model {
            CameraModel::Pinhole => Projection::Pinhole,
            CameraModel::Equidistant => Projection::Equidistant(FisheyeCircle {
                center: Vector2::new(f64::from(width) / 2.0, f64::from(height) / 2.0),
                radius: f64::from(width.min(height)) * 0.5,
            }),
            CameraModel::Equirectangular => Projection::Equirectangular,
        };
        let distortion = distortion.filter(|_| model != CameraModel::Equirectangular);
        let undistortion = undistortion.filter(|_| model == CameraModel::Pinhole);
        Self {
            projection,
            width,
            height,
            sensor_width: 36.0,
            sensor_height: 24.0,
            serial_number: String::new(),
            initialization_mode: InitMode::None,
            locked: false,
            scale: Vector2::new(1.0, 1.0),
            initial_scale: Vector2::new(-1.0, -1.0),
            offset: Vector2::zeros(),
            ratio_locked: true,
            offset_locked: false,
            scale_locked: false,
            distortion: distortion.map(Distortion::new),
            distortion_initialization_mode: InitMode::None,
            undistortion: undistortion.map(|kind| Undistortion::new(kind, width, height)),
        }
    }

    pub fn model(&self) -> CameraModel {
        match self.projection {
            Projection::Pinhole => CameraModel::Pinhole,
            Projection::Equidistant(_) => CameraModel::Equidistant,
            Projection::Equirectangular => CameraModel::Equirectangular,
        }
    }

    pub fn pixel_aspect_ratio(&self) -> f64 {
        1.0 / (self.scale.x / self.scale.y)
    }

    /// Focal length in millimetres.
    pub fn focal_length(&self) -> f64 {
        self.to_millimetres(self.scale.x)
    }

    /// Initial focal length in millimetres, or -1 if unknown.
    pub fn initial_focal_length(&self) -> f64 {
        if self.initial_scale.x < 0.0 {
            -1.0
        } else {
            self.to_millimetres(self.initial_scale.x)
        }
    }

    /// Sets the focal length from millimetres. The sensor width must already be set.
    pub fn set_focal_length(&mut self, millimetres: f64, pixel_aspect_ratio: f64, axis: FocalAxis) {
        self.scale = self.to_pixels(millimetres, pixel_aspect_ratio, axis);
    }

    pub fn set_initial_focal_length(
        &mut self,
        millimetres: f64,
        pixel_aspect_ratio: f64,
        axis: FocalAxis,
    ) {
        self.initial_scale = if millimetres < 0.0 {
            Vector2::new(-1.0, -1.0)
        } else {
            self.to_pixels(millimetres, pixel_aspect_ratio, axis)
        };
    }

    // The order of the operations in these two is upstream's, to round the same way.

    fn largest_side(&self) -> f64 {
        f64::from(self.width.max(self.height))
    }

    fn to_millimetres(&self, pixels: f64) -> f64 {
        pixels * self.sensor_width / self.largest_side() * self.pixel_aspect_ratio()
    }

    fn to_pixels(&self, millimetres: f64, ratio: f64, axis: FocalAxis) -> Vector2<f64> {
        let (x, y) = match axis {
            FocalAxis::X => (millimetres, millimetres * ratio),
            FocalAxis::Y => (millimetres / ratio, millimetres),
        };
        let pixels_per_millimetre = self.largest_side() / self.sensor_width;
        Vector2::new(x * pixels_per_millimetre, y * pixels_per_millimetre)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focal_length_in_millimetres_round_trips() {
        let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 4032, 3024);
        camera.sensor_width = 4.89;
        camera.set_focal_length(4.1, 1.25, FocalAxis::Y);
        assert!((camera.focal_length() - 4.1).abs() < 1e-12);
        assert!((camera.pixel_aspect_ratio() - 1.25).abs() < 1e-12);
    }

    #[test]
    fn unsupported_distortion_is_dropped() {
        let camera = Intrinsic::new(
            CameraModel::Equirectangular,
            Some(DistortionKind::Brown),
            Some(UndistortionKind::Radial4),
            100,
            50,
        );
        assert_eq!(camera.distortion, None);
        assert_eq!(camera.undistortion, None);
    }
}
