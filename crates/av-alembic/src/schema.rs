//! The AbcGeom schemas AliceVision uses: transforms, cameras and point clouds.
//!
//! Matrices are Imath's: four rows of four, with points as row vectors, so a translation sits
//! in the last row and a product applies its left factor first.

use crate::model::*;

pub type Matrix44 = [[f64; 4]; 4];

pub const IDENTITY: Matrix44 = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

pub fn multiply(a: &Matrix44, b: &Matrix44) -> Matrix44 {
    let mut out = [[0.0; 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, value) in row.iter_mut().enumerate() {
            *value = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

pub const XFORM_SCHEMA: &str = "AbcGeom_Xform_v3";
pub const CAMERA_SCHEMA: &str = "AbcGeom_Camera_v1";
pub const POINTS_SCHEMA: &str = "AbcGeom_Points_v1";
const GEOM_BASE: &str = "AbcGeom_GeomBase_v1";

/// What `XformOp::kXFORM_DELTA_TOLERANCE` is: channels closer than this are the same.
const DELTA: f64 = 1.0e-12;

fn object_metadata(schema: &str, base: Option<&str>, compound: &str) -> MetaData {
    let mut metadata = MetaData::new().with("schema", schema);
    if let Some(base) = base {
        metadata.set("schemaBaseType", base);
    }
    metadata.set("schemaObjTitle", &format!("{schema}:{compound}"));
    metadata
}

fn schema_metadata(schema: &str, base: Option<&str>) -> MetaData {
    let mut metadata = MetaData::new().with("schema", schema);
    if let Some(base) = base {
        metadata.set("schemaBaseType", base);
    }
    metadata
}

/// An xform that only groups its children: its `.xform` compound is empty.
pub fn xform_container(name: &str) -> Object {
    let mut object = Object::new(name, object_metadata(XFORM_SCHEMA, None, ".xform"));
    object.properties.push(Property::compound(
        ".xform",
        schema_metadata(XFORM_SCHEMA, None),
        Vec::new(),
    ));
    object
}

/// An xform whose matrix does not change; `None` makes one that has no operations at all, as
/// upstream does for a camera without a pose.
pub fn xform_object(name: &str, matrix: Option<&Matrix44>) -> Object {
    xform_object_animated(name, &[matrix.copied()], 0)
}

/// An xform with a matrix for each sample, at time sampling `time_sampling`.
pub fn xform_object_animated(
    name: &str,
    matrices: &[Option<Matrix44>],
    time_sampling: u32,
) -> Object {
    let mut object = Object::new(name, object_metadata(XFORM_SCHEMA, None, ".xform"));
    let mut xform = Vec::new();
    xform.push(Property::scalar(
        ".inherits",
        DataType::new(Pod::Bool, 1),
        time_sampling,
        matrices
            .iter()
            .map(|_| Sample::from_bytes(vec![1]))
            .collect(),
    ));
    // Only the first sample says whether there are operations: the others must match.
    if matrices.first().is_some_and(Option::is_some) {
        xform.push(Property::scalar(
            ".ops",
            DataType::new(Pod::U8, 1),
            0,
            matrices
                .iter()
                .map(|_| Sample::from_bytes(vec![0x30]))
                .collect(),
        ));
        let channels = |m: &Option<Matrix44>| -> Vec<f64> {
            m.unwrap_or(IDENTITY).iter().flatten().copied().collect()
        };
        xform.push(Property::scalar(
            ".vals",
            DataType::new(Pod::F64, 16),
            time_sampling,
            matrices
                .iter()
                .map(|m| {
                    Sample::from_bytes(channels(m).iter().flat_map(|v| v.to_le_bytes()).collect())
                })
                .collect(),
        ));
        let first = channels(&matrices[0]);
        let is_identity = matrices.iter().all(|m| {
            channels(m)
                .iter()
                .zip(IDENTITY.iter().flatten())
                .all(|(a, b)| (a - b).abs() < DELTA)
        });
        if !is_identity {
            xform.push(Property::bool_scalar("isNotConstantIdentity", true));
        }
        let animated: Vec<u32> = (0..16)
            .filter(|&c| {
                matrices
                    .iter()
                    .any(|m| (channels(m)[c as usize] - first[c as usize]).abs() >= DELTA)
            })
            .collect();
        if !animated.is_empty() {
            xform.push(
                Property::u32_array(".animChans", &animated).with_time_sampling(time_sampling),
            );
        }
    }
    object.properties.push(Property::compound(
        ".xform",
        schema_metadata(XFORM_SCHEMA, None),
        xform,
    ));
    object
}

/// What a camera's `.core` property holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSample {
    /// In millimetres.
    pub focal_length: f64,
    /// In centimetres.
    pub horizontal_aperture: f64,
    pub horizontal_film_offset: f64,
    pub vertical_aperture: f64,
    pub vertical_film_offset: f64,
    pub lens_squeeze_ratio: f64,
    pub overscan_left: f64,
    pub overscan_right: f64,
    pub overscan_top: f64,
    pub overscan_bottom: f64,
    pub f_stop: f64,
    pub focus_distance: f64,
    pub shutter_open: f64,
    pub shutter_close: f64,
    pub near_clipping_plane: f64,
    pub far_clipping_plane: f64,
}

impl Default for CameraSample {
    fn default() -> Self {
        Self {
            focal_length: 35.0,
            horizontal_aperture: 3.6,
            horizontal_film_offset: 0.0,
            vertical_aperture: 2.4,
            vertical_film_offset: 0.0,
            lens_squeeze_ratio: 1.0,
            overscan_left: 0.0,
            overscan_right: 0.0,
            overscan_top: 0.0,
            overscan_bottom: 0.0,
            f_stop: 5.6,
            focus_distance: 5.0,
            shutter_open: 0.0,
            shutter_close: 0.020_833_333_333_333_332,
            near_clipping_plane: 0.1,
            far_clipping_plane: 100_000.0,
        }
    }
}

impl CameraSample {
    /// The values in the order of the `.core` property.
    pub fn core(&self) -> [f64; 16] {
        [
            self.focal_length,
            self.horizontal_aperture,
            self.horizontal_film_offset,
            self.vertical_aperture,
            self.vertical_film_offset,
            self.lens_squeeze_ratio,
            self.overscan_left,
            self.overscan_right,
            self.overscan_top,
            self.overscan_bottom,
            self.f_stop,
            self.focus_distance,
            self.shutter_open,
            self.shutter_close,
            self.near_clipping_plane,
            self.far_clipping_plane,
        ]
    }

    pub fn from_core(core: &[f64]) -> Option<Self> {
        let c: &[f64; 16] = core.try_into().ok()?;
        Some(Self {
            focal_length: c[0],
            horizontal_aperture: c[1],
            horizontal_film_offset: c[2],
            vertical_aperture: c[3],
            vertical_film_offset: c[4],
            lens_squeeze_ratio: c[5],
            overscan_left: c[6],
            overscan_right: c[7],
            overscan_top: c[8],
            overscan_bottom: c[9],
            f_stop: c[10],
            focus_distance: c[11],
            shutter_open: c[12],
            shutter_close: c[13],
            near_clipping_plane: c[14],
            far_clipping_plane: c[15],
        })
    }
}

/// A camera object; `user_properties` become its `.userProperties`.
pub fn camera_object(
    name: &str,
    samples: &[CameraSample],
    time_sampling: u32,
    user_properties: Vec<Property>,
) -> Object {
    let mut object = Object::new(name, object_metadata(CAMERA_SCHEMA, None, ".geom"));
    let mut geom = vec![Property::scalar(
        ".core",
        DataType::new(Pod::F64, 16),
        time_sampling,
        samples
            .iter()
            .map(|s| Sample::from_bytes(s.core().iter().flat_map(|v| v.to_le_bytes()).collect()))
            .collect(),
    )];
    if !user_properties.is_empty() {
        geom.push(Property::compound(
            ".userProperties",
            MetaData::new(),
            user_properties,
        ));
    }
    object.properties.push(Property::compound(
        ".geom",
        schema_metadata(CAMERA_SCHEMA, None),
        geom,
    ));
    object
}

/// A point cloud with one sample: positions, ids, optionally a colour for each point.
pub fn points_object(
    name: &str,
    positions: &[[f32; 3]],
    ids: &[u64],
    colors: Option<&[[f32; 3]]>,
    user_properties: Vec<Property>,
) -> Object {
    let mut object = Object::new(
        name,
        object_metadata(POINTS_SCHEMA, Some(GEOM_BASE), ".geom"),
    );
    // The bounds of an empty box are inverted, as Imath makes them.
    let (mut low, mut high) = ([f64::MAX; 3], [-f64::MAX; 3]);
    for p in positions {
        for k in 0..3 {
            low[k] = low[k].min(f64::from(p[k]));
            high[k] = high[k].max(f64::from(p[k]));
        }
    }
    let bounds: Vec<f64> = low.into_iter().chain(high).collect();
    let flat: Vec<f32> = positions.iter().flatten().copied().collect();
    let mut geom = vec![
        Property::scalar(
            ".selfBnds",
            DataType::new(Pod::F64, 6),
            0,
            vec![Sample::from_bytes(
                bounds.iter().flat_map(|v| v.to_le_bytes()).collect(),
            )],
        )
        .with_metadata(MetaData::new().with("interpretation", "box")),
        Property::array(
            "P",
            DataType::new(Pod::F32, 3),
            0,
            vec![Sample::from_bytes(
                flat.iter().flat_map(|v| v.to_le_bytes()).collect(),
            )],
        )
        .with_metadata(
            MetaData::new()
                .with("geoScope", "var")
                .with("interpretation", "point"),
        ),
        Property::u64_array(".pointIds", ids)
            .with_metadata(MetaData::new().with("geoScope", "var")),
    ];
    if let Some(colors) = colors {
        let flat: Vec<f32> = colors.iter().flatten().copied().collect();
        geom.push(Property::compound(
            ".arbGeomParams",
            MetaData::new(),
            vec![
                Property::array(
                    "color",
                    DataType::new(Pod::F32, 3),
                    0,
                    vec![Sample::from_bytes(
                        flat.iter().flat_map(|v| v.to_le_bytes()).collect(),
                    )],
                )
                .with_metadata(
                    MetaData::new()
                        .with("arrayExtent", "1")
                        .with("geoScope", "vtx")
                        .with("interpretation", "rgb")
                        .with("isGeomParam", "true")
                        .with("podExtent", "3")
                        .with("podName", "float32_t"),
                ),
            ],
        ));
    }
    if !user_properties.is_empty() {
        geom.push(Property::compound(
            ".userProperties",
            MetaData::new(),
            user_properties,
        ));
    }
    object.properties.push(Property::compound(
        ".geom",
        schema_metadata(POINTS_SCHEMA, Some(GEOM_BASE)),
        geom,
    ));
    object
}

/// Makes the object hidden (`false`) or visible (`true`).
pub fn set_visible(object: &mut Object, visible: bool) {
    object
        .properties
        .push(Property::i8_scalar("visible", i8::from(visible)));
}

/// What the object's `.xform`, `.geom` or other schema compound is.
pub fn schema_compound(object: &Object) -> Option<&Property> {
    let title = object.metadata.get("schemaObjTitle")?;
    let name = title.split_once(':')?.1;
    object.property(name)
}

/// The properties that hold AliceVision's data: `.userProperties`, or where Maya puts them,
/// `.arbGeomParams`.
pub fn user_properties(schema: &Property) -> Option<&Property> {
    match schema.find(".userProperties") {
        Some(p) if !p.children().is_empty() => Some(p),
        _ => schema.find(".arbGeomParams"),
    }
}

/// The matrices of an xform object, one for each sample.
pub fn xform_matrices(object: &Object) -> Option<Vec<Matrix44>> {
    let xform = schema_compound(object)?;
    let samples = xform
        .find(".inherits")
        .map(|p| p.samples().len())
        .unwrap_or(1)
        .max(1);
    let Some(ops) = xform.find(".ops") else {
        // No operations: the identity.
        return Some(vec![IDENTITY; samples]);
    };
    let vals = xform.find(".vals");
    let mut out = Vec::with_capacity(samples);
    for index in 0..samples {
        let codes: Vec<u8> = ops.sample(index)?.data.clone();
        let channels = vals.and_then(|v| v.f64s(index)).unwrap_or_default();
        let mut matrix = IDENTITY;
        let mut next = 0;
        for code in codes {
            let kind = code >> 4;
            let used = match kind {
                0..=1 => 3,
                2 => 4,
                3 => 16,
                4..=6 => 1,
                _ => return None,
            };
            let c = channels.get(next..next + used)?;
            next += used;
            let mut op = IDENTITY;
            match kind {
                0 => {
                    op[0][0] = c[0];
                    op[1][1] = c[1];
                    op[2][2] = c[2];
                }
                1 => {
                    op[3][0] = c[0];
                    op[3][1] = c[1];
                    op[3][2] = c[2];
                }
                2 => op = axis_angle([c[0], c[1], c[2]], c[3].to_radians()),
                3 => {
                    for i in 0..4 {
                        for j in 0..4 {
                            op[i][j] = c[4 * i + j];
                        }
                    }
                }
                4 => op = axis_angle([1.0, 0.0, 0.0], c[0].to_radians()),
                5 => op = axis_angle([0.0, 1.0, 0.0], c[0].to_radians()),
                _ => op = axis_angle([0.0, 0.0, 1.0], c[0].to_radians()),
            }
            matrix = multiply(&op, &matrix);
        }
        out.push(matrix);
    }
    Some(out)
}

/// Imath's `Matrix44::setAxisAngle`.
fn axis_angle(axis: [f64; 3], angle: f64) -> Matrix44 {
    let length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let u = if length == 0.0 {
        [0.0; 3]
    } else {
        axis.map(|v| v / length)
    };
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    [
        [
            u[0] * u[0] * t + c,
            u[0] * u[1] * t + u[2] * s,
            u[0] * u[2] * t - u[1] * s,
            0.0,
        ],
        [
            u[0] * u[1] * t - u[2] * s,
            u[1] * u[1] * t + c,
            u[1] * u[2] * t + u[0] * s,
            0.0,
        ],
        [
            u[0] * u[2] * t + u[1] * s,
            u[1] * u[2] * t - u[0] * s,
            u[2] * u[2] * t + c,
            0.0,
        ],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// The camera samples of a camera object.
pub fn camera_samples(object: &Object) -> Option<Vec<CameraSample>> {
    let core = schema_compound(object)?.find(".core")?;
    (0..core.samples().len())
        .map(|i| CameraSample::from_core(&core.f64s(i)?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matrix_xform_reads_back() {
        let mut m = IDENTITY;
        m[3] = [1.0, 2.0, 3.0, 1.0];
        let object = xform_object("x", Some(&m));
        assert_eq!(xform_matrices(&object).unwrap(), vec![m]);
        assert!(
            schema_compound(&object)
                .unwrap()
                .find("isNotConstantIdentity")
                .is_some()
        );
        let empty = xform_object("y", None);
        assert_eq!(xform_matrices(&empty).unwrap(), vec![IDENTITY]);
    }

    #[test]
    fn rotations_compose_like_imath() {
        // A 90 degree turn about z takes the x axis (a row vector) to the y axis.
        let m = axis_angle([0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2);
        let x = [1.0, 0.0, 0.0, 1.0];
        let y: Vec<f64> = (0..4)
            .map(|j| (0..4).map(|k| x[k] * m[k][j]).sum())
            .collect();
        assert!((y[0]).abs() < 1e-12 && (y[1] - 1.0).abs() < 1e-12);
    }
}
