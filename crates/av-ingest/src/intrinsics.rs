//! The initial camera of each view, from its image's metadata and the user's defaults.
//!
//! Each property is taken from the first source that has it, in upstream's order. Views whose
//! cameras come out the same share one intrinsic.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use av_camera::{CameraModel, DistortionKind, InitMode, Intrinsic};
use av_core::{IdHasher, IndexT};
use av_image::SensorDatabase;
use av_sfmdata::{ImageInfo, SfmData, View};
use nalgebra::Vector2;

/// The diagonal of a 36 x 24 mm sensor, to which "35mm equivalent" focal lengths refer.
fn diagonal_36x24() -> f64 {
    (36.0_f64 * 36.0 + 24.0 * 24.0).sqrt()
}

av_core::named_enum! {
    /// Which images to take for the same camera when they carry no serial number.
    GroupFallback as "camera grouping" {
        Global = "global",
        Folder = "folder",
        Image = "image",
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    /// In millimetres.
    pub focal_length: Option<f64>,
    /// In degrees, horizontal.
    pub field_of_view: Option<f64>,
    /// Width of a pixel over its height.
    pub focal_ratio: f64,
    /// Offset of the principal point from the image centre.
    pub offset: Vector2<f64>,
    /// The camera model to use regardless of the metadata, with its distortion.
    pub camera_model: Option<CameraModel>,
    pub distortion_model: Option<DistortionKind>,
    pub group_fallback: GroupFallback,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            focal_length: None,
            field_of_view: None,
            focal_ratio: 1.0,
            offset: Vector2::zeros(),
            camera_model: None,
            distortion_model: None,
            group_fallback: GroupFallback::Folder,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorOrigin {
    Database,
    /// From the database, under a model name that only resembles the image's.
    DatabaseApprox,
    SonyEffective,
    /// Worked out from the focal length and its 35mm equivalent.
    Exif35mm,
    /// The camera states a 35mm equivalent only, so the sensor is taken to be 36 x 24 mm.
    FullFrameGuess,
    /// Nothing is known.
    Default,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocalOrigin {
    Exif,
    Exif35mm,
    UserFieldOfView,
    UserFocalLength,
}

#[derive(Clone, Copy, Debug)]
struct Sensor {
    /// In millimetres.
    width: f64,
    height: f64,
    origin: SensorOrigin,
}

/// The longer side of an image over the shorter.
fn image_ratio(image: &ImageInfo) -> f64 {
    let (width, height) = (image.width as f64, image.height as f64);
    if width <= 0.0 || height <= 0.0 {
        1.5
    } else {
        width.max(height) / width.min(height)
    }
}

fn sensor(image: &ImageInfo, database: &SensorDatabase) -> Sensor {
    let ratio = image_ratio(image);
    let width_from_diagonal = |diagonal: f64| diagonal / (1.0 + 1.0 / (ratio * ratio)).sqrt();
    let of = |width: f64, height: Option<f64>, origin| Sensor {
        width,
        height: height.unwrap_or(width / ratio),
        origin,
    };

    let (make, model) = (image.make(), image.model());
    if let Some(found) = database.find(make, model)
        && found.width > 0.0
    {
        let exact = found.model == model || found.model == format!("{make} {model}");
        let origin = if exact {
            SensorOrigin::Database
        } else {
            SensorOrigin::DatabaseApprox
        };
        return of(found.width, None, origin);
    }
    if let (Some(width), height) = image.effective_sensor_size() {
        let height = height.map(|h| h / 1000.0);
        return of(width / 1000.0, height, SensorOrigin::SonyEffective);
    }
    match (image.focal_length(), image.focal_length_in_35mm()) {
        (Some(focal), Some(equivalent)) => {
            let diagonal = focal * diagonal_36x24() / equivalent;
            of(width_from_diagonal(diagonal), None, SensorOrigin::Exif35mm)
        }
        (None, Some(_)) => of(
            width_from_diagonal(diagonal_36x24()),
            None,
            SensorOrigin::FullFrameGuess,
        ),
        _ => of(36.0, None, SensorOrigin::Default),
    }
}

/// The focal length in millimetres.
fn focal(image: &ImageInfo, sensor: &Sensor, options: &Options) -> Option<(f64, FocalOrigin)> {
    if let Some(focal) = image.focal_length() {
        return Some((focal, FocalOrigin::Exif));
    }
    if let Some(equivalent) = image.focal_length_in_35mm() {
        let diagonal = (sensor.width * sensor.width + sensor.height * sensor.height).sqrt();
        let focal = diagonal * equivalent / diagonal_36x24();
        return Some((focal, FocalOrigin::Exif35mm));
    }
    if let Some(degrees) = options.field_of_view
        && degrees > 0.0
        && degrees < 180.0
    {
        let focal = 0.5 / (0.5 * degrees.to_radians()).tan() * sensor.width;
        return Some((focal, FocalOrigin::UserFieldOfView));
    }
    options
        .focal_length
        .map(|focal| (focal, FocalOrigin::UserFocalLength))
}

fn model(image: &ImageInfo, options: &Options) -> (CameraModel, Option<DistortionKind>) {
    if let Some(model) = options.camera_model {
        return (model, options.distortion_model);
    }
    // GoPro cameras and wide angle lenses are fisheyes.
    if image.make() == "GoPro" || options.field_of_view.is_some_and(|fov| fov > 100.0) {
        return (CameraModel::Pinhole, Some(DistortionKind::Fisheye));
    }
    (CameraModel::Pinhole, Some(DistortionKind::RadialK3))
}

/// Distortion parameters known in advance.
fn known_distortion(
    image: &ImageInfo,
    model: CameraModel,
    distortion: Option<DistortionKind>,
) -> Option<&'static [f64]> {
    if image.make() != "GoPro" || model != CameraModel::Pinhole {
        return None;
    }
    match distortion? {
        DistortionKind::Fisheye => Some(&[0.0524, 0.0094, -0.0037, -0.0004]),
        DistortionKind::Fisheye1 => Some(&[1.04]),
        _ => None,
    }
}

/// What tells one camera from another of the same kind: serial numbers, or failing those a
/// stand-in made of the folder or file, and the make and model.
fn serial_number(view: &View, fallback: GroupFallback) -> (String, bool) {
    let image = &view.image;
    let (body, lens) = (image.body_serial_number(), image.lens_serial_number());
    if !body.is_empty() || !lens.is_empty() {
        return (format!("{body}_{lens}"), false);
    }
    let mut serial = match fallback {
        GroupFallback::Global => String::new(),
        GroupFallback::Folder => Path::new(&image.path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        GroupFallback::Image => image.path.clone(),
    };
    let (make, model) = (image.make(), image.model());
    if !make.is_empty() || !model.is_empty() {
        serial = format!("{serial}_{make}_{model}");
    }
    if let Some(member) = view.rig {
        serial = format!("{serial}_rig_{}_{}", member.rig, member.sub_pose);
    }
    (serial, true)
}

/// Everything that must be equal for two views to share an intrinsic. Upstream shares by a 32
/// bit hash of these, which for common focal lengths comes out the same.
#[derive(Clone, PartialEq, Eq, Hash)]
struct GroupKey {
    model: CameraModel,
    distortion: Option<DistortionKind>,
    size: (u32, u32),
    serial: String,
    lens_model: String,
    lens_id: Option<i32>,
    init_mode: InitMode,
    /// Sensor size, focal length, pixel aspect ratio, offset and distortion, by their bits.
    numbers: Vec<u64>,
}

impl GroupKey {
    fn hasher(&self) -> IdHasher {
        let mut hasher = IdHasher::new();
        hasher.text(self.model.name());
        hasher.text(self.distortion.map_or("none", DistortionKind::name));
        hasher.integer(self.size.0.into());
        hasher.integer(self.size.1.into());
        hasher.text(&self.serial);
        hasher.text(&self.lens_model);
        hasher.integer(self.lens_id.unwrap_or(0) as u64);
        hasher.text(self.init_mode.name());
        for &bits in &self.numbers {
            hasher.integer(bits);
        }
        hasher
    }
}

/// The camera worked out for one view.
pub struct Initialization {
    pub intrinsic: Intrinsic,
    pub sensor_origin: SensorOrigin,
    pub focal_origin: Option<FocalOrigin>,
    /// The serial number is a stand-in: the images have none.
    pub serial_is_fallback: bool,
    key: GroupKey,
}

pub fn initialize(view: &View, options: &Options, database: &SensorDatabase) -> Initialization {
    let image = &view.image;
    let sensor = sensor(image, database);
    let focal = focal(image, &sensor, options);
    let (model, distortion) = model(image, options);
    let known = known_distortion(image, model, distortion);
    let (serial, serial_is_fallback) = serial_number(view, options.group_fallback);

    let init_mode = match focal {
        Some((_, FocalOrigin::Exif | FocalOrigin::Exif35mm))
            if sensor.origin != SensorOrigin::Default =>
        {
            InitMode::Estimated
        }
        _ => InitMode::Unknown,
    };
    let (width, height) = (image.width as u32, image.height as u32);
    let pixel_aspect_ratio = image
        .pixel_aspect_ratio()
        .unwrap_or(1.0 / options.focal_ratio);
    // In pixels. -1 stands for an unknown focal length.
    let scale = focal.map_or(Vector2::new(-1.0, -1.0), |(millimetres, _)| {
        let y = millimetres / sensor.width * f64::from(width.max(height));
        Vector2::new(y / pixel_aspect_ratio, y)
    });

    let mut intrinsic = Intrinsic::new(model, distortion, None, width, height);
    // An equidistant camera has a single focal length.
    intrinsic.scale = if model == CameraModel::Equidistant {
        Vector2::new(scale.x, scale.x)
    } else {
        scale
    };
    if init_mode == InitMode::Estimated {
        intrinsic.initial_scale = scale;
    }
    intrinsic.offset = options.offset;
    intrinsic.initialization_mode = init_mode;
    intrinsic.sensor_width = sensor.width;
    intrinsic.sensor_height = sensor.height;
    intrinsic.serial_number.clone_from(&serial);
    if let Some(distortion) = &mut intrinsic.distortion
        && let Some(params) = known
    {
        distortion.params = params.to_vec();
    }
    if known.is_some() {
        intrinsic.distortion_initialization_mode = InitMode::Estimated;
    }

    let numbers = [
        sensor.width,
        sensor.height,
        focal.map_or(-1.0, |(millimetres, _)| millimetres),
        pixel_aspect_ratio,
        options.offset.x,
        options.offset.y,
    ]
    .into_iter()
    .chain(known.into_iter().flatten().copied())
    // Both zeros compare equal.
    .map(|n| if n == 0.0 { 0 } else { n.to_bits() })
    .collect();
    let key = GroupKey {
        model,
        distortion,
        size: (width, height),
        serial,
        lens_model: image.lens_model().to_owned(),
        lens_id: image.lens_id(),
        init_mode,
        numbers,
    };

    Initialization {
        intrinsic,
        sensor_origin: sensor.origin,
        focal_origin: focal.map(|(_, origin)| origin),
        serial_is_fallback,
        key,
    }
}

fn has_focal_length(intrinsic: &Intrinsic) -> bool {
    intrinsic.scale.x > 0.0
}

/// Gives every view an intrinsic. A view that already has one with a focal length keeps it.
/// Returns what was worked out, by view; views that kept theirs are left out.
pub fn assign(
    data: &mut SfmData,
    options: &Options,
    database: &SensorDatabase,
) -> BTreeMap<IndexT, Initialization> {
    let mut identifiers: HashMap<GroupKey, IndexT> = HashMap::new();
    let mut used = HashSet::new();
    let mut results = BTreeMap::new();

    for (&view_id, view) in &mut data.views {
        let existing = view.intrinsic;
        if existing
            .and_then(|id| data.intrinsics.get(&id))
            .is_some_and(has_focal_length)
        {
            continue;
        }
        let result = initialize(view, options, database);

        if result.intrinsic.sensor_width > 0.0 {
            let name = match result.sensor_origin {
                SensorOrigin::Database | SensorOrigin::DatabaseApprox => {
                    Some("AliceVision:SensorWidth")
                }
                SensorOrigin::Exif35mm | SensorOrigin::SonyEffective => {
                    Some("AliceVision:SensorWidthEstimation")
                }
                _ => None,
            };
            if let Some(name) = name {
                let width = format!("{:.6}", result.intrinsic.sensor_width);
                view.image.metadata.insert(name.to_owned(), width);
            }
        }

        let id = existing.unwrap_or_else(|| {
            *identifiers.entry(result.key.clone()).or_insert_with(|| {
                let id = result.key.hasher().finish_unused(|id| used.contains(&id));
                used.insert(id);
                id
            })
        });
        view.intrinsic = Some(id);
        results.insert(view_id, result);
    }

    // The first view of each intrinsic provides it.
    let mut stored = HashSet::new();
    for (view_id, result) in &results {
        let Some(id) = data.views.get(view_id).and_then(|v| v.intrinsic) else {
            continue;
        };
        if stored.insert(id) && !data.intrinsics.get(&id).is_some_and(has_focal_length) {
            data.intrinsics.insert(id, result.intrinsic.clone());
        }
    }
    results
}
