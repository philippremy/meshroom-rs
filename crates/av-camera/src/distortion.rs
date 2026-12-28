use nalgebra::Vector2;

av_core::named_enum! {
    /// Models mapping undistorted to distorted coordinates.
    DistortionKind as "distortion type" {
        RadialK1 = "radialk1",
        RadialK3 = "radialk3",
        RadialK3Pt = "radialk3pt",
        Brown = "brown",
        Fisheye = "fisheye",
        Fisheye1 = "fisheye1",
    }
}

av_core::named_enum! {
    /// Models mapping distorted to undistorted coordinates. `Anamorphic4Fisheye`, for very wide
    /// lenses, is `Anamorphic4` and then a step from an equidistant to a rectilinear image, with
    /// the focal length of that in half diagonals as its last parameter.
    UndistortionKind as "undistortion type" {
        RadialK3 = "radialk3",
        Anamorphic4 = "3deanamorphic4",
        ClassicLd = "3declassicld",
        Radial4 = "3deradial4",
        Anamorphic4Fisheye = "3deanamorphic4fisheye",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Distortion {
    pub kind: DistortionKind,
    pub params: Vec<f64>,
    pub locked: bool,
}

impl Distortion {
    /// The model with no distortion at all.
    pub fn new(kind: DistortionKind) -> Self {
        let count = match kind {
            DistortionKind::RadialK1 | DistortionKind::Fisheye1 => 1,
            DistortionKind::RadialK3 | DistortionKind::RadialK3Pt => 3,
            DistortionKind::Fisheye => 4,
            DistortionKind::Brown => 5,
        };
        Self {
            kind,
            params: vec![0.0; count],
            locked: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Undistortion {
    pub kind: UndistortionKind,
    pub params: Vec<f64>,
    pub locked: bool,
    /// Offset of the distortion centre from the image centre, in pixels.
    pub offset: Vector2<f64>,
    /// Half the image diagonal, which normalises coordinates. The setters below recompute it,
    /// so assign it after calling them.
    pub diagonal: f64,
    pixel_aspect_ratio: f64,
    desqueezed: bool,
    width: u32,
    height: u32,
}

impl Undistortion {
    /// The model with no distortion at all, for an image of the given size.
    pub fn new(kind: UndistortionKind, width: u32, height: u32) -> Self {
        let params = match kind {
            UndistortionKind::RadialK3 => vec![0.0; 3],
            UndistortionKind::Anamorphic4 => {
                let mut params = vec![0.0; 13];
                params[11..].fill(1.0);
                params
            }
            UndistortionKind::Anamorphic4Fisheye => {
                let mut params = vec![0.0; 14];
                params[11..13].fill(1.0);
                // So long that the step does nothing.
                params[13] = 1e6;
                params
            }
            UndistortionKind::ClassicLd => vec![0.0, 1.0, 0.0, 0.0, 0.0],
            UndistortionKind::Radial4 => vec![0.0; 8],
        };
        let mut undistortion = Self {
            kind,
            params,
            locked: false,
            offset: Vector2::zeros(),
            diagonal: 0.0,
            pixel_aspect_ratio: 1.0,
            desqueezed: false,
            width,
            height,
        };
        undistortion.update_diagonal();
        undistortion
    }

    /// Width and height of the image the parameters belong to.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn set_size(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        self.update_diagonal();
    }

    pub fn pixel_aspect_ratio(&self) -> f64 {
        self.pixel_aspect_ratio
    }

    pub fn set_pixel_aspect_ratio(&mut self, ratio: f64) {
        self.pixel_aspect_ratio = ratio;
        self.update_diagonal();
    }

    pub fn is_desqueezed(&self) -> bool {
        self.desqueezed
    }

    pub fn set_desqueezed(&mut self, desqueezed: bool) {
        self.desqueezed = desqueezed;
        self.update_diagonal();
    }

    fn update_diagonal(&mut self) {
        let width = f64::from(self.width);
        let mut height = f64::from(self.height);
        if !self.desqueezed {
            height /= self.pixel_aspect_ratio;
        }
        self.diagonal = (width * width + height * height).sqrt() * 0.5;
    }
}
